using System.Diagnostics;
using System.Runtime.InteropServices;
using Windfall.Native.Win32;

namespace Windfall.Native.Hooks;

/// <summary>
/// Dedicated native Win32 hook thread providing sub-millisecond:
/// 1) Double-Escape hard kill switch (Esc x2 within 900ms, releases all modifier keys)
/// 2) The talk shortcut (Ctrl+Space unless the user chose another)
/// 3) Deterministic "Human Wins" physical mouse/keyboard override using LLMHF_INJECTED / LLKHF_INJECTED flags
/// </summary>
public sealed class GlobalInputGuard : IDisposable
{
    private readonly int _doubleEscWindowMs;
    private readonly int _mouseInterruptDeltaPx;
    private readonly ManualResetEventSlim _started = new(false);

    private Thread? _hookThread;
    private uint _hookThreadId;
    private nint _keyboardHook;
    private nint _mouseHook;
    private NativeMethods.LowLevelHookProc? _keyboardProc;
    private NativeMethods.LowLevelHookProc? _mouseProc;

    private long _lastEscTickMs;
    private volatile bool _talkHeld;
    private long _talkSeenMs;
    private volatile Shortcut? _talk = Shortcut.Default;
    private TaskCompletionSource<bool>? _letGo;
    private volatile bool _isAgentActing;
    private volatile bool _emergencyStopLatched;
    private volatile bool _humanInterrupted;
    private volatile bool _actsForWork;
    private int _anchorMouseX;
    private int _anchorMouseY;
    private bool _hasMouseAnchor;
    private bool _isPressTaken;
    private bool _isPressCounted;
    private long _takenMs = -1000;
    private int _takenX;
    private int _takenY;
    private bool _disposed;
    private long _touchedMs = Environment.TickCount64;
    private volatile bool _isTouched;
    private long _usedMs, _typedMs;
    private readonly Lock _placing = new();
    private (long Times, nint Window) _placed;

    public event Action<string>? EmergencyStopTriggered;
    /// <summary>The user took over. Told with why, and whether it was the work in the background that they took over from.</summary>
    public event Action<string, bool>? HumanInterruptTriggered;
    public event Action? SingleEscapePressed;
    /// <summary>The talk keys have been pressed. What comes with it is over when they are let go, and false when Escape was pressed before that.</summary>
    public event Action<Task<bool>>? TalkPressed;
    public event Action<int, int>? PhysicalLeftClickObserved;

    /// <summary>
    /// Whether a press of a real mouse is meant for Windfall alone. No other program hears of it then. Asked before the mouse moves on, so the answer has to be at hand.
    /// </summary>
    public Func<int, int, bool>? TakesPress { get; set; }

    /// <summary>Where such a press was let go.</summary>
    public event Action<int, int>? PressTaken;

    /// <summary>The keys to talk with, from anywhere. Null while others are being chosen.</summary>
    public Shortcut? Talk
    {
        get => _talk;
        set
        {
            // Those who have just chosen new keys are still holding them down, and do not mean to talk yet.
            _talkHeld = value is not null && IsKeyDown(value.Key);
            _talkSeenMs = Environment.TickCount64;
            _talk = value;
            LetGoOfTalk();
        }
    }

    public bool IsEmergencyStopped => _emergencyStopLatched;
    public bool IsHumanInterrupted => _humanInterrupted;
    public bool IsAgentActing => _isAgentActing;
    /// <summary>The talk keys are down.</summary>
    public bool IsTalkHeld => Volatile.Read(ref _letGo) is not null;

    /// <summary>How long nobody has touched the mouse or the keyboard. What Windfall does itself does not count.</summary>
    public TimeSpan Untouched => TimeSpan.FromMilliseconds(Environment.TickCount64 - Volatile.Read(ref _touchedMs));

    /// <summary>Waits until a hand that has just pressed something of Windfall's has left the mouse, for on its way it would stop what it has just asked for. Whoever goes on using it means to.</summary>
    public Task UntilStillAsync(CancellationToken ct = default) => UntilStillAsync(() => Untouched, TimeSpan.FromMilliseconds(500), TimeSpan.FromSeconds(3), ct);

    internal static async Task UntilStillAsync(Func<TimeSpan> untouched, TimeSpan still, TimeSpan atMost, CancellationToken ct = default)
    {
        for (var waited = Stopwatch.StartNew(); untouched() < still && waited.Elapsed < atMost;) await Task.Delay(25, ct);
    }

    /// <summary>False until somebody has touched them since Windfall started, which it can do by itself in the night when Windows does.</summary>
    public bool IsTouched => _isTouched;

    /// <summary>When somebody last typed, clicked or scrolled, in <see cref="Environment.TickCount64"/>. Answering Windfall, or talking to it, does not count.</summary>
    public long UsedAtMs => Volatile.Read(ref _usedMs);
    public long TypedAtMs => Volatile.Read(ref _typedMs);
    /// <summary>
    /// How many times somebody has typed or clicked in a program of theirs, and in which window last, or none when it was to go to another. To scroll puts the cursor nowhere, to ask or answer Windfall says nothing of where they are,
    /// and a key or a click that stops Windfall is meant for Windfall.
    /// </summary>
    public (long Times, nint Window) Placed { get { lock (_placing) return _placed; } }

    private void Place(nint window, bool isToGoElsewhere = false)
    {
        if (_isAgentActing || window == nint.Zero) return;
        _ = NativeMethods.GetWindowThreadProcessId(window, out var its);
        if (its == Environment.ProcessId) return;
        lock (_placing) _placed = (_placed.Times + 1, isToGoElsewhere ? nint.Zero : NativeMethods.GetAncestor(window, NativeMethods.GA_ROOT));
    }

    public GlobalInputGuard(int doubleEscWindowMs = 900, int mouseInterruptDeltaPx = 14)
    {
        _doubleEscWindowMs = Math.Clamp(doubleEscWindowMs, 300, 2000);
        _mouseInterruptDeltaPx = Math.Clamp(mouseInterruptDeltaPx, 6, 100);
    }

    public void Start()
    {
        if (_hookThread is not null)
            return;

        _hookThread = new Thread(RunMessageLoop)
        {
            Name = "Windfall.GlobalInputGuard",
            IsBackground = true,
            Priority = ThreadPriority.Highest
        };
        _hookThread.Start();
        _started.Wait(TimeSpan.FromSeconds(3));
    }

    /// <param name="forWork">True when it is the work in the background that acts.</param>
    public void BeginAgentActionWindow(bool forWork = false)
    {
        _humanInterrupted = false;
        _actsForWork = forWork;
        _hasMouseAnchor = false;
        if (NativeMethods.GetCursorPos(out var pt))
        {
            _anchorMouseX = pt.X;
            _anchorMouseY = pt.Y;
            _hasMouseAnchor = true;
        }
        _isAgentActing = true;
    }

    public void UpdateSyntheticMouseAnchor(int x, int y)
    {
        _anchorMouseX = x;
        _anchorMouseY = y;
        _hasMouseAnchor = true;
    }

    public void EndAgentActionWindow()
    {
        _isAgentActing = false;
        _hasMouseAnchor = false;
    }

    public void ResetSafetyLatches()
    {
        _emergencyStopLatched = false;
        _humanInterrupted = false;
    }

    public void TriggerEmergencyStop(string reason)
    {
        _emergencyStopLatched = true;
        _isAgentActing = false;
        ReleaseAllModifierKeys();
        ThreadPool.QueueUserWorkItem(_ => EmergencyStopTriggered?.Invoke(reason));
    }

    public static void ReleaseAllModifierKeys()
    {
        ushort[] modifiers =
        [
            NativeMethods.VK_LSHIFT, NativeMethods.VK_RSHIFT, NativeMethods.VK_SHIFT,
            NativeMethods.VK_LCONTROL, NativeMethods.VK_RCONTROL, NativeMethods.VK_CONTROL,
            NativeMethods.VK_LMENU, NativeMethods.VK_RMENU, NativeMethods.VK_MENU,
            NativeMethods.VK_LWIN, NativeMethods.VK_RWIN
        ];

        var inputs = new List<NativeMethods.INPUT>(modifiers.Length);
        foreach (var vk in modifiers)
        {
            if ((NativeMethods.GetAsyncKeyState(vk) & 0x8000) != 0)
            {
                inputs.Add(new NativeMethods.INPUT
                {
                    Type = NativeMethods.INPUT_KEYBOARD,
                    U = new NativeMethods.InputUnion
                    {
                        ki = new NativeMethods.KEYBDINPUT
                        {
                            wVk = vk,
                            dwFlags = NativeMethods.KEYEVENTF_KEYUP
                        }
                    }
                });
            }
        }

        if (inputs.Count > 0)
        {
            NativeMethods.SendInput((uint)inputs.Count, inputs.ToArray(), Marshal.SizeOf<NativeMethods.INPUT>());
        }
    }

    private void RunMessageLoop()
    {
        _hookThreadId = NativeMethods.GetCurrentThreadId();
        _keyboardProc = KeyboardHookCallback;
        _mouseProc = MouseHookCallback;

        var hMod = NativeMethods.GetModuleHandle(null);
        _keyboardHook = NativeMethods.SetWindowsHookEx(NativeMethods.WH_KEYBOARD_LL, _keyboardProc, hMod, 0);
        _mouseHook = NativeMethods.SetWindowsHookEx(NativeMethods.WH_MOUSE_LL, _mouseProc, hMod, 0);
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
            if (_keyboardHook != nint.Zero)
            {
                NativeMethods.UnhookWindowsHookEx(_keyboardHook);
                _keyboardHook = nint.Zero;
            }
            if (_mouseHook != nint.Zero)
            {
                NativeMethods.UnhookWindowsHookEx(_mouseHook);
                _mouseHook = nint.Zero;
            }
        }
    }

    private nint KeyboardHookCallback(int nCode, nint wParam, nint lParam)
    {
        if (nCode >= 0)
        {
            var msg = (int)wParam;
            var info = Marshal.PtrToStructure<NativeMethods.KBDLLHOOKSTRUCT>(lParam);
            var isInjected = (info.flags & NativeMethods.LLKHF_INJECTED) != 0;
            var talk = Talk;

            // Holding the keys down repeats them; only the first press counts.
            if (msg is NativeMethods.WM_KEYUP or NativeMethods.WM_SYSKEYUP)
            {
                if (info.vkCode == talk?.Key) _talkHeld = false;
                // One of them is enough: nobody lifts two fingers in the same moment.
                if (!isInjected && talk?.Has(info.vkCode) == true) LetGoOfTalk();
            }

            if (!isInjected && (msg == NativeMethods.WM_KEYDOWN || msg == NativeMethods.WM_SYSKEYDOWN))
            {
                var now = Environment.TickCount64;
                Volatile.Write(ref _touchedMs, now);
                _isTouched = true;

                // 1. One Escape closes an answer or says no to a question; two stop everything.
                if (info.vkCode == NativeMethods.VK_ESCAPE)
                {
                    // With Ctrl still down it would open the Start menu.
                    if (LetGoOfTalk(isMeant: false))
                    {
                        _lastEscTickMs = now;
                        return new nint(1);
                    }
                    ThreadPool.QueueUserWorkItem(_ => SingleEscapePressed?.Invoke());
                    if (now - _lastEscTickMs <= _doubleEscWindowMs)
                    {
                        _lastEscTickMs = 0;
                        TriggerEmergencyStop("Double-Escape emergency kill switch pressed.");
                    }
                    else
                    {
                        _lastEscTickMs = now;
                    }
                }
                else
                {
                    // 2. The talk shortcut. The program in front never sees it.
                    // Windows repeats a held key at least every two seconds, however slow it has been made. After a longer silence it was let go where Windfall could not see it.
                    var repeated = _talkHeld && info.vkCode == talk?.Key && (now - _talkSeenMs < UnseenMs || Volatile.Read(ref _letGo) is not null);
                    if (repeated || talk?.IsPressed(info.vkCode, IsKeyDown) == true)
                    {
                        _talkSeenMs = now;
                        if (!repeated)
                        {
                            _talkHeld = true;
                            LetGoOfTalk();
                            var letGo = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
                            Volatile.Write(ref _letGo, letGo);
                            var its = talk!;
                            ThreadPool.QueueUserWorkItem(_ =>
                            {
                                if (its.Alt || its.Win) PressNothing();
                                TalkPressed?.Invoke(letGo.Task);
                            });
                            _ = WatchAsync(letGo, its);
                        }
                        // Also when Ctrl came up first: the rest of Space is no space in what they are writing.
                        return new nint(1);
                    }

                    if (!IsModifierOnly(info.vkCode))
                    {
                        Volatile.Write(ref _usedMs, now);
                        Volatile.Write(ref _typedMs, now);
                        // Louder, quieter, play and the like write nothing.
                        if (info.vkCode is not (>= 0xA6 and <= 0xB7 or 0x14 or 0x2C or 0x90 or 0x91))
                            // Alt+Tab, and what Windows does with its own key, such as locking the computer.
                            Place(NativeMethods.GetForegroundWindow(), IsKeyDown(NativeMethods.VK_LWIN) || IsKeyDown(NativeMethods.VK_RWIN) || (info.vkCode == NativeMethods.VK_TAB && IsKeyDown(NativeMethods.VK_MENU)));
                    }

                    // 3. "Human Wins" physical keyboard override during agent execution.
                    if (_isAgentActing && !IsModifierOnly(info.vkCode))
                    {
                        Interrupt($"Physical keypress (VK 0x{info.vkCode:X2}) interrupted agent.");
                    }
                }
            }
        }

        return NativeMethods.CallNextHookEx(_keyboardHook, nCode, wParam, lParam);
    }

    private nint MouseHookCallback(int nCode, nint wParam, nint lParam)
    {
        if (nCode >= 0)
        {
            var info = Marshal.PtrToStructure<NativeMethods.MSLLHOOKSTRUCT>(lParam);
            var isInjected = (info.flags & NativeMethods.LLMHF_INJECTED) != 0;
            var msg = (int)wParam;
            if (!isInjected)
            {
                Volatile.Write(ref _touchedMs, Environment.TickCount64);
                _isTouched = true;
            }

            if (!isInjected && msg is NativeMethods.WM_LBUTTONDOWN or NativeMethods.WM_LBUTTONUP && IsForWindfall(msg == NativeMethods.WM_LBUTTONDOWN, info.pt.X, info.pt.Y)) return new nint(1);
            if (!isInjected && msg is NativeMethods.WM_LBUTTONDOWN or NativeMethods.WM_RBUTTONDOWN or NativeMethods.WM_MBUTTONDOWN or NativeMethods.WM_MOUSEWHEEL) Volatile.Write(ref _usedMs, Environment.TickCount64);

            if (!isInjected && msg == NativeMethods.WM_LBUTTONDOWN) Place(NativeMethods.WindowFromPoint(info.pt));
            if (!isInjected && msg == NativeMethods.WM_LBUTTONDOWN && !_isAgentActing)
            {
                var cx = info.pt.X;
                var cy = info.pt.Y;
                ThreadPool.QueueUserWorkItem(_ => PhysicalLeftClickObserved?.Invoke(cx, cy));
            }

            if (!isInjected && _isAgentActing)
            {
                if (msg is NativeMethods.WM_LBUTTONDOWN or NativeMethods.WM_RBUTTONDOWN or NativeMethods.WM_MBUTTONDOWN or NativeMethods.WM_MOUSEWHEEL)
                {
                    Interrupt("Physical mouse click/scroll interrupted agent.");
                }
                else if (msg == NativeMethods.WM_MOUSEMOVE)
                {
                    if (!_hasMouseAnchor)
                    {
                        _anchorMouseX = info.pt.X;
                        _anchorMouseY = info.pt.Y;
                        _hasMouseAnchor = true;
                    }
                    else
                    {
                        var dx = info.pt.X - _anchorMouseX;
                        var dy = info.pt.Y - _anchorMouseY;
                        if (dx * dx + dy * dy >= _mouseInterruptDeltaPx * _mouseInterruptDeltaPx)
                        {
                            Interrupt("Physical mouse movement interrupted agent (Human Wins).");
                        }
                    }
                }
            }
        }

        return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
    }

    private void Interrupt(string why)
    {
        // Whose turn it was is known now. By the time it is told, the turn can be over.
        var forWork = _actsForWork;
        (_humanInterrupted, _isAgentActing) = (true, false);
        ThreadPool.QueueUserWorkItem(_ => HumanInterruptTriggered?.Invoke(why, forWork));
    }

    private const int UnseenMs = 2500;

    private bool LetGoOfTalk(bool isMeant = true) => Interlocked.Exchange(ref _letGo, null)?.TrySetResult(isMeant) == true;

    /// <summary>A question from Windows, or a window that runs as administrator, takes the keyboard with it, and the keys come up unseen. The microphone would stay open.</summary>
    private async Task WatchAsync(TaskCompletionSource<bool> letGo, Shortcut talk)
    {
        while (await Task.WhenAny(letGo.Task, Task.Delay(200)) != letGo.Task)
            if (!(talk.IsHeldDown(IsKeyDown) ?? Environment.TickCount64 - _talkSeenMs < UnseenMs) && letGo.TrySetResult(true))
                Interlocked.CompareExchange(ref _letGo, null, letGo);
    }

    // Alt that comes up alone goes to the menu of the window in front, and the Windows key opens Start. This key is nobody's, and then they have not been alone.
    private static void PressNothing()
    {
        const ushort nobodys = 0xE8;
        var inputs = new[] { 0u, NativeMethods.KEYEVENTF_KEYUP }.Select(flags => new NativeMethods.INPUT
        {
            Type = NativeMethods.INPUT_KEYBOARD, U = new NativeMethods.InputUnion { ki = new NativeMethods.KEYBDINPUT { wVk = nobodys, dwFlags = flags } }
        }).ToArray();
        NativeMethods.SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<NativeMethods.INPUT>());
    }

    /// <summary>The user took over earlier, and wants something again.</summary>
    public void GoOn() => _humanInterrupted = false;

    /// <summary>Whether Ctrl, Shift, Alt or the Windows key is down. What is typed then is a command and no text.</summary>
    public static bool IsModifierDown => IsKeyDown(NativeMethods.VK_CONTROL) || IsKeyDown(NativeMethods.VK_SHIFT) || IsKeyDown(NativeMethods.VK_MENU) || IsKeyDown(NativeMethods.VK_LWIN) || IsKeyDown(NativeMethods.VK_RWIN);

    internal bool IsForWindfall(bool isDown, int x, int y)
    {
        var now = Environment.TickCount64;
        if (isDown)
        {
            // Many press twice out of habit. The question has gone by the second time, and that press would land on whatever lay below it.
            var isSecond = now - _takenMs < 500 && Math.Abs(x - _takenX) < 10 && Math.Abs(y - _takenY) < 10;
            _isPressCounted = TakesPress?.Invoke(x, y) == true;
            _isPressTaken = _isPressCounted || isSecond;
            if (_isPressCounted) (_takenMs, _takenX, _takenY) = (now, x, y);
            return _isPressTaken;
        }
        if (!_isPressTaken) return false;
        _isPressTaken = false;
        if (_isPressCounted) ThreadPool.QueueUserWorkItem(_ => PressTaken?.Invoke(x, y));
        return true;
    }

    private static bool IsKeyDown(ushort vk) => (NativeMethods.GetAsyncKeyState(vk) & 0x8000) != 0;

    private static bool IsModifierOnly(uint vk) =>
        vk is NativeMethods.VK_SHIFT or NativeMethods.VK_LSHIFT or NativeMethods.VK_RSHIFT
            or NativeMethods.VK_CONTROL or NativeMethods.VK_LCONTROL or NativeMethods.VK_RCONTROL
            or NativeMethods.VK_MENU or NativeMethods.VK_LMENU or NativeMethods.VK_RMENU
            or NativeMethods.VK_LWIN or NativeMethods.VK_RWIN;

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        if (_hookThreadId != 0)
            NativeMethods.PostThreadMessage(_hookThreadId, NativeMethods.WM_QUIT, 0, 0);
        _hookThread?.Join(TimeSpan.FromSeconds(1));
        _started.Dispose();
    }
}
