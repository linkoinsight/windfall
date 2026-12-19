using System.Diagnostics;
using System.Runtime.InteropServices;
using Windfall.Native.Win32;

namespace Windfall.Native.Hooks;

/// <summary>
/// Dedicated native Win32 hook thread providing sub-millisecond:
/// 1) Double-Escape hard kill switch (Esc x2 within 900ms, releases all modifier keys)
/// 2) Global Ctrl+Space hands-free voice session toggle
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
    private long _lastHotkeyTickMs;
    private volatile bool _isAgentActing;
    private volatile bool _emergencyStopLatched;
    private volatile bool _humanInterrupted;
    private int _anchorMouseX;
    private int _anchorMouseY;
    private bool _hasMouseAnchor;
    private bool _disposed;

    public event Action<string>? EmergencyStopTriggered;
    public event Action<string>? HumanInterruptTriggered;
    public event Action? SingleEscapePressed;
    public event Action? VoiceHotkeyTriggered;
    public event Action? HideToggleHotkeyTriggered;
    public event Action<int, int>? PhysicalLeftClickObserved;

    public bool IsEmergencyStopped => _emergencyStopLatched;
    public bool IsHumanInterrupted => _humanInterrupted;
    public bool IsAgentActing => _isAgentActing;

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

    public void BeginAgentActionWindow()
    {
        _humanInterrupted = false;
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

            if (!isInjected && (msg == NativeMethods.WM_KEYDOWN || msg == NativeMethods.WM_SYSKEYDOWN))
            {
                var now = Environment.TickCount64;

                // 1. Single Escape dismisses transient HUD cards; Double-Escape latches emergency kill switch.
                if (info.vkCode == NativeMethods.VK_ESCAPE)
                {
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
                    // 2A. Global Ctrl+Shift+Space: Toggle hiding/showing the Windfall bar & muting mic completely.
                    if (info.vkCode == NativeMethods.VK_SPACE &&
                        IsKeyDown(NativeMethods.VK_CONTROL) &&
                        IsKeyDown(NativeMethods.VK_SHIFT) &&
                        !IsKeyDown(NativeMethods.VK_MENU) &&
                        !IsKeyDown(NativeMethods.VK_LWIN) &&
                        !IsKeyDown(NativeMethods.VK_RWIN))
                    {
                        if (now - _lastHotkeyTickMs > 300)
                        {
                            _lastHotkeyTickMs = now;
                            ThreadPool.QueueUserWorkItem(_ => HideToggleHotkeyTriggered?.Invoke());
                        }
                        return new nint(1);
                    }

                    // 2B. Global Ctrl+Space hands-free voice session toggle (also unhides Windfall if hidden!).
                    if (info.vkCode == NativeMethods.VK_SPACE &&
                        IsKeyDown(NativeMethods.VK_CONTROL) &&
                        !IsKeyDown(NativeMethods.VK_MENU) &&
                        !IsKeyDown(NativeMethods.VK_SHIFT) &&
                        !IsKeyDown(NativeMethods.VK_LWIN) &&
                        !IsKeyDown(NativeMethods.VK_RWIN))
                    {
                        if (now - _lastHotkeyTickMs > 300)
                        {
                            _lastHotkeyTickMs = now;
                            ThreadPool.QueueUserWorkItem(_ => VoiceHotkeyTriggered?.Invoke());
                        }
                        return new nint(1); // Swallow Ctrl+Space so it doesn't type a space in active app.
                    }

                    // 3. "Human Wins" physical keyboard override during agent execution.
                    if (_isAgentActing && !IsModifierOnly(info.vkCode))
                    {
                        _humanInterrupted = true;
                        _isAgentActing = false;
                        ThreadPool.QueueUserWorkItem(_ =>
                            HumanInterruptTriggered?.Invoke($"Physical keypress (VK 0x{info.vkCode:X2}) interrupted agent."));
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
                    _humanInterrupted = true;
                    _isAgentActing = false;
                    ThreadPool.QueueUserWorkItem(_ =>
                        HumanInterruptTriggered?.Invoke("Physical mouse click/scroll interrupted agent."));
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
                            _humanInterrupted = true;
                            _isAgentActing = false;
                            ThreadPool.QueueUserWorkItem(_ =>
                                HumanInterruptTriggered?.Invoke("Physical mouse movement interrupted agent (Human Wins)."));
                        }
                    }
                }
            }
        }

        return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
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
