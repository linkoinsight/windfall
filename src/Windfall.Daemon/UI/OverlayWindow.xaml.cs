using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Rectangle = System.Windows.Shapes.Rectangle;
using Size = System.Windows.Size;

namespace Windfall.Daemon.UI;

/// <summary>
/// Shows the user where to click, one step at a time, and goes on when they have. It covers the screen only while there is something
/// to show, and clicks go straight through it.
/// </summary>
public partial class OverlayWindow : Window
{
    // Somebody who learns something reads, tries and looks for it. What is only pointed out has been seen before that.
    private const int ForSeeingMs = 90_000, ForLearningMs = 10 * 60_000;

    private readonly DispatcherTimer _clear = new(), _watch = new() { Interval = TimeSpan.FromMilliseconds(350) };
    private OverlayGuideRequest? _guide;
    private OverlayAnnotation[] _steps = [];
    private ScreenRect _screen;
    // Of several things pointed out at once, none is more done than the others.
    private bool _goesOn, _endsWhenDone, _isReading, _isHidden;
    private int _current;
    private long _shownAt;
    private IReadOnlyList<GuidedControl?> _seen = [];
    private GuidedStep _step = new();
    private GuidedControl? _now;

    public OverlayWindow()
    {
        InitializeComponent();
        Look.Dress(this);
        Look.StayOutOfTheWay(this, clicksPassThrough: true);
        DpiChanged += (_, _) => { if (IsGuiding && IsVisible) { CoverTheScreen(); Draw(); } };
        _clear.Tick += (_, _) => Clear();
        _watch.Tick += async (_, _) => await FollowAsync();
    }

    public bool IsGuiding => _steps.Length > 0;

    /// <summary>How what is pointed out is just now. Not asked on the thread of the window, since a program can take its time to answer.</summary>
    public Func<OverlayAnnotation, GuidedControl>? Read { get; set; }

    /// <summary>When they last touched the mouse or the keyboard, in <see cref="Environment.TickCount64"/>.</summary>
    public Func<long>? UsedAt { get; set; }

    /// <summary>How far one has come, and what to do now. The last is what to do when they have done it in a way that cannot be seen, or null.</summary>
    public event Action<string, string, Action?>? StepChanged;

    /// <summary>True when the last step was done, false when the guide was taken away.</summary>
    public event Action<bool, OverlayGuideRequest>? Ended;

    /// <param name="seen">What is pointed out, as it was a moment ago. Somebody can be quicker than the first look at it.</param>
    public void Guide(OverlayGuideRequest request, IReadOnlyList<GuidedControl?>? seen = null)
    {
        if (request.Annotations.Count == 0)
        {
            if (request.ClearExisting) Clear();
            return;
        }

        _guide = request;
        _steps = [.. request.Annotations];
        _seen = seen ?? [];
        _current = 0;
        _goesOn = request.MoreToCome || (request.AutoAdvanceSteps && _steps.Length > 1);
        _endsWhenDone = _goesOn || _steps.Length == 1;
        if (!IsVisible) Show();
        CoverTheScreen();
        Begin();
        _clear.Interval = TimeSpan.FromMilliseconds(request.MoreToCome ? ForLearningMs : ForSeeingMs);
        Restart();
        _watch.Start();
    }

    public void NotifyPhysicalClick(int x, int y)
    {
        if (!_endsWhenDone || _current >= _steps.Length || _isHidden) return;
        var b = _steps[_current].Bounds;
        if (!new ScreenRect(b.X - 24, b.Y - 24, b.Width + 48, b.Height + 48).Contains(x, y)) return;
        // Of several steps the next one can be to press what is beside the field.
        if (GuidedStep.IsDoneByPress(_now) || _current + 1 < _steps.Length) GoOn();
    }

    /// <summary>Says once more what to do now, after something else has been said.</summary>
    public void TellAgain() { if (IsGuiding) Tell(); }

    public void Clear(bool done = false)
    {
        if (!IsGuiding) return;
        _clear.Stop();
        _watch.Stop();
        _steps = [];
        Sheet.Children.Clear();
        Hide();
        Ended?.Invoke(done, _guide!);
    }

    private void Begin()
    {
        (_step, _now, _isHidden, _shownAt) = (new GuidedStep(), _seen.ElementAtOrDefault(_current), false, Environment.TickCount64);
        // What stood in a field is known before they write there.
        if (_now is not null) _step.Look(_now, _shownAt, hasActed: false);
        Draw();
        Tell();
    }

    private void GoOn()
    {
        if (!IsGuiding) return;
        if (++_current >= _steps.Length) { Clear(done: true); return; }
        Begin();
        Restart();
    }

    /// <summary>The ring goes with the control, is away while that cannot be seen, and goes on when they have done the step without pressing.</summary>
    private async Task FollowAsync()
    {
        if (_isReading || Read is not { } read || _current >= _steps.Length || _steps[_current] is not ({ ElementId: not null } or { Window: not null }) || _steps[_current] is not { } shown) return;
        var (step, guide) = (_step, _guide);
        GuidedControl now;
        _isReading = true;
        try { now = await Task.Run(() => read(shown)); }
        catch (Exception) { return; /* A program that does not answer is asked again in a moment. */ }
        finally { _isReading = false; }
        if (!IsGuiding || step != _step || guide != _guide) return;

        _now = now;
        var what = step.Look(now, Environment.TickCount64, UsedAt is not { } used || used() > _shownAt);
        if (what == GuidedStep.Now.Done && _endsWhenDone) { GoOn(); return; }
        var isHidden = what != GuidedStep.Now.Shown;
        var hasMoved = !isHidden && now.Bounds != _steps[_current].Bounds;
        if (hasMoved) _steps[_current] = _steps[_current] with { Bounds = now.Bounds };
        if (isHidden == _isHidden && !hasMoved) return;
        _isHidden = isHidden;
        Draw();
    }

    private void Restart()
    {
        _clear.Stop();
        _clear.Start();
    }

    private void CoverTheScreen()
    {
        _screen = WindowEnumerator.GetVirtualScreenBounds();
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd != nint.Zero)
        {
            // Position directly in physical pixels so a virtual screen spanning negative coordinates and mixed DPI (e.g. 150% + 100%) covers every monitor accurately.
            NativeMethods.SetWindowPos(hwnd, -1, _screen.X, _screen.Y, Math.Max(100, _screen.Width), Math.Max(100, _screen.Height), NativeMethods.SWP_NOACTIVATE);
            if (NativeMethods.GetWindowRect(hwnd, out var actual))
                _screen = new ScreenRect(actual.Left, actual.Top, Math.Max(100, actual.Right - actual.Left), Math.Max(100, actual.Bottom - actual.Top));
            return;
        }
        var (dpiX, dpiY) = DpiScale();
        (Left, Top, Width, Height) = (_screen.X / dpiX, _screen.Y / dpiY, Math.Max(100, _screen.Width / dpiX), Math.Max(100, _screen.Height / dpiY));
    }

    /// <summary>Maps a physical-pixel control box into WPF DIP coordinates inside an overlay window spanning <paramref name="windowPhysical"/> at <paramref name="dpiScaleX"/>/<paramref name="dpiScaleY"/>.</summary>
    internal static Rect ToCanvasDip(ScreenRect target, ScreenRect windowPhysical, double dpiScaleX, double dpiScaleY)
    {
        var sx = dpiScaleX > 0 ? dpiScaleX : 1.0;
        var sy = dpiScaleY > 0 ? dpiScaleY : 1.0;
        return new Rect(
            (target.X - windowPhysical.X) / sx,
            (target.Y - windowPhysical.Y) / sy,
            target.Width / sx,
            target.Height / sy);
    }

    private void Draw()
    {
        Sheet.Children.Clear();
        if (_isHidden) return;
        var (dpiX, dpiY) = DpiScale();
        for (var i = _goesOn ? _current : 0; i < _steps.Length; i++)
        {
            var step = _steps[i];
            var now = !_goesOn || i == _current;
            var dip = ToCanvasDip(step.Bounds, _screen, dpiX, dpiY);
            var (x, y) = (dip.X - 5, dip.Y - 5);
            var (w, h) = (Math.Max(18, dip.Width) + 10, Math.Max(18, dip.Height) + 10);

            // A circle round something small. Round what is wide, tall or large it would go through the corners.
            var bend = step.Kind == OverlayAnnotationKind.Ring ? Math.Min(Math.Min(w, h) / 2, 16) : 8;
            Shape frame = step.Kind == OverlayAnnotationKind.Ring && Math.Max(w, h) <= 56 && Math.Abs(w - h) < 16 ? new Ellipse() : new Rectangle { RadiusX = bend, RadiusY = bend };
            (frame.Width, frame.Height, frame.StrokeThickness, frame.Opacity) = (w, h, now ? 2.5 : 1.5, now ? 1 : 0.35);
            frame.SetResourceReference(Shape.StrokeProperty, "Leaf");
            Put(frame, x, y);

            var number = step.StepNumber ?? (_steps.Length > 1 ? i + 1 : null);
            if (Words(number, step.Label) is not { } text) continue;
            var words = new TextBlock { Text = text, FontWeight = FontWeights.SemiBold, MaxWidth = 320, TextTrimming = TextTrimming.CharacterEllipsis };
            words.SetResourceReference(TextBlock.ForegroundProperty, "Ink");
            var label = new Border { Child = words, CornerRadius = new CornerRadius(13), Padding = new Thickness(11, 4, 11, 5), BorderThickness = new Thickness(1), Opacity = now ? 1 : 0.45 };
            label.SetResourceReference(Border.BackgroundProperty, "Surface");
            label.SetResourceReference(Border.BorderBrushProperty, "Line");
            // It gets its letters from the window, and is as wide as it will be only when it is in there.
            Put(label, 0, 0);
            label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var (left, top) = LabelAt(new Rect(x, y, w, h), label.DesiredSize, ToCanvasDip(ScreenWith(step.Bounds), _screen, dpiX, dpiY));
            Canvas.SetLeft(label, left);
            Canvas.SetTop(label, top);
        }
    }

    /// <summary>Above what it belongs to, or below when there is no room, and never over the edge of the screen: what is small and hard to find often lies in a corner.</summary>
    internal static (double Left, double Top) LabelAt(Rect mark, Size label, Rect screen) =>
        (Math.Max(screen.Left + 6, Math.Min(mark.Left, screen.Right - label.Width - 6)),
            mark.Top - screen.Top >= 36 ? mark.Top - 33 : Math.Min(mark.Bottom + 6, screen.Bottom - label.Height - 6));

    /// <summary>The screen that has most of it.</summary>
    private ScreenRect ScreenWith(ScreenRect bounds)
    {
        var rect = new NativeMethods.RECT { Left = bounds.X, Top = bounds.Y, Right = bounds.X + bounds.Width, Bottom = bounds.Y + bounds.Height };
        var info = new NativeMethods.MONITORINFO { cbSize = Marshal.SizeOf<NativeMethods.MONITORINFO>() };
        return NativeMethods.GetMonitorInfo(NativeMethods.MonitorFromRect(ref rect, NativeMethods.MONITOR_DEFAULTTONEAREST), ref info)
            ? new ScreenRect(info.rcMonitor.Left, info.rcMonitor.Top, info.rcMonitor.Right - info.rcMonitor.Left, info.rcMonitor.Bottom - info.rcMonitor.Top) : _screen;
    }

    /// <summary>What stands at a mark. An assistant that has numbered its marks by itself does not get them numbered twice.</summary>
    internal static string? Words(int? number, string? label)
    {
        label = label?.Trim() ?? "";
        if (number is { } n && label.StartsWith($"{n}") && label[$"{n}".Length..] is ['.' or ')' or ':', ' ', .. var rest]) label = rest.Trim();
        return number is null ? (label.Length > 0 ? label : null) : label.Length > 0 ? $"{number}. {label}" : $"{number}";
    }

    private void Tell()
    {
        var now = _steps[Math.Min(_current, _steps.Length - 1)];
        // With more to come nobody knows how many there will be.
        var lead = !_goesOn ? "" : now.StepNumber is { } number ? $"Step {number}" : $"{_current + 1} of {_steps.Length}";
        StepChanged?.Invoke(lead, _goesOn ? now.Label ?? "Click what is marked" : _guide?.BannerText ?? now.Label ?? "Here", _goesOn && _guide?.MoreToCome == true ? GoOn : null);
    }

    private void Put(UIElement element, double x, double y)
    {
        Canvas.SetLeft(element, x);
        Canvas.SetTop(element, y);
        Sheet.Children.Add(element);
    }

    private (double X, double Y) DpiScale()
    {
        var dpi = VisualTreeHelper.GetDpi(this);
        return (dpi.DpiScaleX > 0 ? dpi.DpiScaleX : 1.0, dpi.DpiScaleY > 0 ? dpi.DpiScaleY : 1.0);
    }
}
