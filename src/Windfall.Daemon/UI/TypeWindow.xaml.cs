using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Win32;
using KeyEventArgs = System.Windows.Input.KeyEventArgs;
using Point = System.Windows.Point;

namespace Windfall.Daemon.UI;

/// <summary>
/// A line to write in for those who cannot or would rather not speak. It is the only thing beside the settings that takes the keyboard, only when somebody has asked for it, and it gives it
/// back to the window they came from.
/// </summary>
public partial class TypeWindow : Window
{
    private const int MostRemembered = 20;
    private readonly List<string> _sent = [];
    // Those who go somewhere else to look something up, and come back, are writing about that window.
    private readonly DispatcherTimer _elsewhere = new() { Interval = TimeSpan.FromMilliseconds(200) };
    private readonly string _invitation;
    private int _recalled;
    private Point? _spot;
    private double _taken;
    private bool _isPutAway = true;
    private nint _own;
    private long _goneMs = -1000;

    public TypeWindow()
    {
        InitializeComponent();
        Look.Dress(this);
        Look.StayOutOfTheWay(this, takesKeyboard: true);
        _invitation = Hint.Text;
        Mark.Show(Sign.Leaf);
        Send.IsEnabled = false;
        _elsewhere.Tick += (_, _) => Over = WindowEnumerator.InFront() is var there && there != nint.Zero ? there : Over;
        Activated += (_, _) => { _elsewhere.Stop(); if (!_isPutAway) Came?.Invoke(); };
        Deactivated += (_, _) =>
        {
            if (_isPutAway) return;
            // They have gone to another window of their own accord, and are not to be fetched back.
            if (string.IsNullOrWhiteSpace(Words.Text)) { Over = nint.Zero; Leave(); return; }
            _elsewhere.Start();
            WentElsewhere?.Invoke();
        };
        DpiChanged += (_, _) => Dispatcher.BeginInvoke(PutInPlace);
        // It lasts as long as Windfall does.
        Closing += (_, e) => { if (Dispatcher.HasShutdownStarted) return; e.Cancel = true; Leave(); };
    }

    /// <summary>What was written, when it is sent.</summary>
    public event Action<string>? Sent;

    /// <summary>It is gone, and nothing was sent.</summary>
    public event Action? LeftEmpty;

    /// <summary>They are in another window for a while, and what they have written so far is still there.</summary>
    public event Action? WentElsewhere;

    /// <summary>They are back.</summary>
    public event Action? Came;

    public bool IsFullLive { set => Mark.IsFullLive = value; }

    /// <summary>What is pressed now goes into it.</summary>
    private bool IsInFront => !_isPutAway && _own != nint.Zero && NativeMethods.GetForegroundWindow() == _own;

    /// <summary>Whether an Escape just now is meant for it. It may have gone by it already.</summary>
    public bool HasEscape => IsInFront || Environment.TickCount64 - Volatile.Read(ref _goneMs) < 200;

    /// <summary>The window they came from, which is the one they write about.</summary>
    public nint Over { get; private set; }

    /// <summary>Shows it once where nobody sees it. The first time takes half a second, and the others next to nothing.</summary>
    public void GetReady()
    {
        (ShowActivated, Opacity) = (false, 0);
        (WindowStartupLocation, Left, Top) = (WindowStartupLocation.Manual, -20000, -20000);
        Show();
        Dispatcher.BeginInvoke(() =>
        {
            Opacity = 1;
            if (_isPutAway) Hide();
        }, DispatcherPriority.ContextIdle);
    }

    /// <param name="spot">Where the capsule is, as a share of the screen.</param>
    /// <param name="taken">How much of that place the capsule itself takes up just now.</param>
    /// <param name="why">Why it is here, when nobody has asked for it in so many words.</param>
    public void Open(Point? spot, double taken, string? why = null)
    {
        Over = WindowEnumerator.InFront() is var there && there != nint.Zero ? there : WindowEnumerator.Topmost();
        (_spot, _taken, _recalled) = (spot, taken, _sent.Count);
        Why.Text = why ?? "";
        Why.Visibility = why is null ? Visibility.Collapsed : Visibility.Visible;
        _isPutAway = false;
        Show();
        PutInPlace();
        TakeKeyboard();
    }

    public void TakeKeyboard()
    {
        // Windows does not let just any program come in front, and tells the window that it is active all the same.
        _own = new WindowInteropHelper(this).Handle;
        for (var i = 0; i < 3 && NativeMethods.GetForegroundWindow() != _own; i++) WindowEnumerator.FocusWindow(_own);
        Activate();
        Words.Focus();
        Keyboard.Focus(Words);
        // Over a program that runs as an administrator it may not have it before somebody clicks there.
        Hint.Text = IsInFront ? _invitation : "Click here, then type what you want done";
    }

    /// <summary>Hides it. What has been written and not sent is still there the next time.</summary>
    public void PutAway()
    {
        if (IsInFront) Volatile.Write(ref _goneMs, Environment.TickCount64);
        _isPutAway = true;
        _elsewhere.Stop();
        Hide();
    }

    /// <param name="taken">How much of the place the capsule takes up now.</param>
    public void MakeRoom(double taken)
    {
        if (_isPutAway || _taken == taken) return;
        _taken = taken;
        PutInPlace();
    }

    private void Leave()
    {
        PutAway();
        LeftEmpty?.Invoke();
    }

    private void OnTyped(object sender, TextChangedEventArgs e)
    {
        Hint.Visibility = Words.Text.Length == 0 ? Visibility.Visible : Visibility.Hidden;
        Send.IsEnabled = !string.IsNullOrWhiteSpace(Words.Text);
    }

    private void OnSend(object sender, RoutedEventArgs e) => SendIt();

    private void OnKey(object sender, KeyEventArgs e)
    {
        var isShift = Keyboard.Modifiers.HasFlag(ModifierKeys.Shift);
        switch (e.Key)
        {
            case Key.Enter when !isShift:
                SendIt();
                break;
            case Key.Escape:
                Words.Clear();
                Leave();
                break;
            // What was sent before, as in a command line, as long as nothing else has been written.
            case Key.Up or Key.Down when IsUntouched && _sent.Count > 0:
                _recalled = Math.Clamp(_recalled + (e.Key == Key.Up ? -1 : 1), 0, _sent.Count);
                Words.Text = _recalled < _sent.Count ? _sent[_recalled] : "";
                Words.CaretIndex = Words.Text.Length;
                break;
            default:
                return;
        }
        e.Handled = true;
    }

    private bool IsUntouched => Words.Text.Length == 0 || (_recalled < _sent.Count && Words.Text == _sent[_recalled]);

    private void SendIt()
    {
        var words = Words.Text.Trim();
        if (words.Length == 0) return;
        _sent.Remove(words);
        // Whoever sits down here next can press the Up arrow too.
        if (!SecretFields.MayHold(words)) _sent.Add(words);
        if (_sent.Count > MostRemembered) _sent.RemoveAt(0);
        Words.Clear();
        PutAway();
        Sent?.Invoke(words);
    }

    /// <summary>Where the capsule is, or next to it when it has something to say.</summary>
    private void PutInPlace()
    {
        var hwnd = new WindowInteropHelper(this).Handle;
        var info = new NativeMethods.MONITORINFO { cbSize = Marshal.SizeOf<NativeMethods.MONITORINFO>() };
        if (hwnd == nint.Zero || !NativeMethods.GetMonitorInfo(NativeMethods.MonitorFromWindow(Over == nint.Zero ? hwnd : Over, NativeMethods.MONITOR_DEFAULTTONEAREST), ref info)) return;
        var spot = _spot ?? new Point(0.5, 0);
        var low = spot.Y > 0.5;
        Whole.VerticalAlignment = low ? VerticalAlignment.Bottom : VerticalAlignment.Top;
        Whole.Margin = low ? new Thickness(38, 30, 38, 14) : new Thickness(38, 10, 38, 44);
        var work = new ScreenRect(info.rcWork.Left, info.rcWork.Top, info.rcWork.Right - info.rcWork.Left, info.rcWork.Bottom - info.rcWork.Top);
        // The second time with the size the window has on the screen it was moved to.
        for (var i = 0; i < 2; i++)
        {
            var scale = VisualTreeHelper.GetDpi(this).PixelsPerDip;
            var placed = CapsuleWindow.PlaceBounds(work, spot, Width, Height, scale);
            NativeMethods.SetWindowPos(hwnd, -1, placed.X, placed.Y + (int)((low ? -_taken : _taken) * scale), placed.Width, placed.Height, NativeMethods.SWP_NOACTIVATE);
        }
    }
}
