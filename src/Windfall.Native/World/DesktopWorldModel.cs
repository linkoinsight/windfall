using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Native.World;

/// <summary>
/// Continuous, zero-token, event-driven Windows World Model.
/// Uses Win32 SetWinEventHook (foreground & focus changes) + debounced background UIA inspection
/// so active window state, UIA interactive controls, selected text, and dynamic ASR hotwords
/// are ALREADY warm in RAM (0.0ms perception latency) the instant you finish speaking.
/// </summary>
public sealed class DesktopWorldModel : IDisposable
{
    private readonly UiTreeInspector _inspector;
    private readonly Func<WindfallConfig> _configProvider;
    private readonly ManualResetEventSlim _started = new(false);

    private Thread? _hookThread;
    private uint _hookThreadId;
    private NativeMethods.WinEventDelegate? _winEventProc;
    private nint _fgHook;
    private nint _focusHook;

    private Timer? _debounceTimer;
    private int _refreshRunning;
    private volatile WorldSnapshot _current;
    private bool _disposed;

    public WorldSnapshot Current => _current;
    public event Action<WorldSnapshot>? WorldUpdated;

    public DesktopWorldModel(UiTreeInspector inspector, Func<WindfallConfig> configProvider)
    {
        _inspector = inspector;
        _configProvider = configProvider;
        _current = new WorldSnapshot(DateTimeOffset.UtcNow, null, [], null, null, ["Windfall", "Notepad", "Antigravity"]);
    }

    public void Start()
    {
        if (_hookThread is not null)
            return;

        _debounceTimer = new Timer(_ => RefreshSnapshotSafe(), null, Timeout.Infinite, Timeout.Infinite);

        _hookThread = new Thread(RunEventHookPump)
        {
            Name = "Windfall.DesktopWorldModel",
            IsBackground = true
        };
        _hookThread.SetApartmentState(ApartmentState.STA);
        _hookThread.Start();
        _started.Wait(TimeSpan.FromSeconds(2));

        // Initial warm-up refresh.
        ThreadPool.QueueUserWorkItem(_ => RefreshSnapshotSafe());
    }

    public WorldSnapshot ForceRefreshNow()
    {
        RefreshSnapshotSafe();
        return _current;
    }

    private void ScheduleDebouncedRefresh(int delayMs = 85)
    {
        if (_disposed) return;
        try
        {
            _debounceTimer?.Change(delayMs, Timeout.Infinite);
        }
        catch { }
    }

    private void RefreshSnapshotSafe()
    {
        if (_disposed || Interlocked.Exchange(ref _refreshRunning, 1) == 1)
            return;

        try
        {
            var cfg = _configProvider();
            var visible = WindowEnumerator.ListVisibleWindows(cfg);
            var active = WindowEnumerator.GetForegroundWindowInfo(cfg)
                         ?? visible.FirstOrDefault(w => w.IsForeground);

            UiTreeSnapshot? tree = null;
            if (active is { IsPrivacyExcluded: false })
            {
                tree = _inspector.InspectWindow(active.Handle, cfg, maxDepth: 20, maxElements: 220);
            }

            var selected = UiTreeInspector.TryReadSelectedTextSafe(cfg);
            var focusedInput = UiTreeInspector.TryReadFocusedInputSafe(cfg);
            var hotwords = BuildDynamicHotwords(visible, tree);

            var snap = new WorldSnapshot(
                CapturedAtUtc: DateTimeOffset.UtcNow,
                ActiveWindow: active,
                VisibleWindows: visible,
                ActiveUiTree: tree,
                SelectedText: selected,
                DynamicHotwords: hotwords,
                FocusedInput: focusedInput);

            _current = snap;
            WorldUpdated?.Invoke(snap);
        }
        catch
        {
            // Keep last valid world snapshot on transient COM hiccups.
        }
        finally
        {
            Interlocked.Exchange(ref _refreshRunning, 0);
        }
    }

    private static IReadOnlyList<string> BuildDynamicHotwords(
        IReadOnlyList<WindowInfo> windows,
        UiTreeSnapshot? tree)
    {
        var set = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "Windfall", "Notepad", "Antigravity", "Chrome", "Edge", "VS Code", "Explorer", "Settings"
        };

        foreach (var w in windows.Take(8))
        {
            if (!w.IsPrivacyExcluded && !string.IsNullOrWhiteSpace(w.ProcessName))
                set.Add(w.ProcessName);
        }

        if (tree is not null)
        {
            foreach (var el in tree.Elements)
            {
                if (el.IsPassword || string.IsNullOrWhiteSpace(el.Name)) continue;
                var clean = el.Name.Trim();
                if (clean.Length is >= 3 and <= 24 && clean.All(c => char.IsLetterOrDigit(c) || char.IsWhiteSpace(c)))
                {
                    set.Add(clean);
                    if (set.Count >= 40) break;
                }
            }
        }

        return set.ToArray();
    }

    private void RunEventHookPump()
    {
        _hookThreadId = NativeMethods.GetCurrentThreadId();
        _winEventProc = OnWinEvent;
        var flags = NativeMethods.WINEVENT_OUTOFCONTEXT | NativeMethods.WINEVENT_SKIPOWNPROCESS;

        _fgHook = NativeMethods.SetWinEventHook(
            NativeMethods.EVENT_SYSTEM_FOREGROUND,
            NativeMethods.EVENT_SYSTEM_FOREGROUND,
            nint.Zero,
            _winEventProc,
            0,
            0,
            flags);

        _focusHook = NativeMethods.SetWinEventHook(
            NativeMethods.EVENT_OBJECT_FOCUS,
            NativeMethods.EVENT_OBJECT_FOCUS,
            nint.Zero,
            _winEventProc,
            0,
            0,
            flags);

        _started.Set();

        try
        {
            while (NativeMethods.GetMessage(out var msg, nint.Zero, 0, 0) > 0)
            {
                NativeMethods.TranslateMessage(ref msg);
                NativeMethods.DispatchMessage(ref msg);
            }
        }
        finally
        {
            if (_fgHook != nint.Zero) NativeMethods.UnhookWinEvent(_fgHook);
            if (_focusHook != nint.Zero) NativeMethods.UnhookWinEvent(_focusHook);
        }
    }

    private void OnWinEvent(nint hWinEventHook, uint eventType, nint hwnd, int idObject, int idChild, uint dwEventThread, uint dwmsEventTime)
    {
        ScheduleDebouncedRefresh(eventType == NativeMethods.EVENT_SYSTEM_FOREGROUND ? 45 : 110);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _debounceTimer?.Dispose();
        if (_hookThreadId != 0)
            NativeMethods.PostThreadMessage(_hookThreadId, NativeMethods.WM_QUIT, 0, 0);
        _hookThread?.Join(TimeSpan.FromMilliseconds(800));
        _started.Dispose();
    }
}
