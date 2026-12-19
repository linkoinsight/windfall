using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Rectangle = System.Windows.Shapes.Rectangle;

namespace Windfall.Daemon.UI;

/// <summary>
/// Shows the user where to click, one step at a time, and goes on when they have. It covers the screen only while there is something
/// to show, and clicks go straight through it.
/// </summary>
public partial class OverlayWindow : Window
{
    private readonly DispatcherTimer _clear = new();
    private IReadOnlyList<OverlayAnnotation> _steps = [];
    private ScreenRect _screen;
    private string? _banner;
    private bool _goesOn;
    private int _current;

    public OverlayWindow()
    {
        InitializeComponent();
        Look.Dress(this);
        Look.StayOutOfTheWay(this, clicksPassThrough: true);
        _clear.Tick += (_, _) => Clear();
    }

    public bool IsGuiding => _steps.Count > 0;

    /// <summary>How far one has come, and what to do now.</summary>
    public event Action<string, string>? StepChanged;

    /// <summary>True when the last step was done, false when the guide was taken away.</summary>
    public event Action<bool>? Ended;

    public void Guide(OverlayGuideRequest request)
    {
        if (request.Annotations.Count == 0)
        {
            if (request.ClearExisting) Clear();
            return;
        }

        _steps = request.Annotations;
        _current = 0;
        _goesOn = request.AutoAdvanceSteps && _steps.Count > 1;
        _banner = request.BannerText;
        if (!IsVisible) Show();
        CoverTheScreen();
        Draw();
        _clear.Interval = TimeSpan.FromMilliseconds(_steps.Max(a => Math.Clamp(a.DurationMs, 4000, 90000)));
        Restart();
    }

    public void NotifyPhysicalClick(int x, int y)
    {
        if (!_goesOn || _current >= _steps.Count) return;
        var b = _steps[_current].Bounds;
        if (!new ScreenRect(b.X - 24, b.Y - 24, b.Width + 48, b.Height + 48).Contains(x, y)) return;

        if (++_current >= _steps.Count) { Clear(done: true); return; }
        Draw();
        Restart();
    }

    public void Clear(bool done = false)
    {
        if (!IsGuiding) return;
        _clear.Stop();
        _steps = [];
        Sheet.Children.Clear();
        Hide();
        Ended?.Invoke(done);
    }

    private void Restart()
    {
        _clear.Stop();
        _clear.Start();
    }

    private void CoverTheScreen()
    {
        _screen = WindowEnumerator.GetVirtualScreenBounds();
        var (x, y) = Scale();
        (Left, Top, Width, Height) = (_screen.X * x, _screen.Y * y, Math.Max(100, _screen.Width * x), Math.Max(100, _screen.Height * y));
    }

    private void Draw()
    {
        Sheet.Children.Clear();
        var (sx, sy) = Scale();
        for (var i = _goesOn ? _current : 0; i < _steps.Count; i++)
        {
            var step = _steps[i];
            var now = !_goesOn || i == _current;
            var (x, y) = ((step.Bounds.X - _screen.X) * sx - 5, (step.Bounds.Y - _screen.Y) * sy - 5);
            var (w, h) = (Math.Max(18, step.Bounds.Width * sx) + 10, Math.Max(18, step.Bounds.Height * sy) + 10);

            Shape frame = step.Kind == OverlayAnnotationKind.Ring ? new Ellipse() : new Rectangle { RadiusX = 8, RadiusY = 8 };
            (frame.Width, frame.Height, frame.StrokeThickness, frame.Opacity) = (w, h, now ? 2.5 : 1.5, now ? 1 : 0.35);
            frame.SetResourceReference(Shape.StrokeProperty, "Leaf");
            Put(frame, x, y);

            var number = step.StepNumber ?? (_steps.Count > 1 ? i + 1 : null);
            var text = number is null ? step.Label : string.IsNullOrWhiteSpace(step.Label) ? $"{number}" : $"{number}. {step.Label}";
            if (string.IsNullOrWhiteSpace(text)) continue;
            var words = new TextBlock { Text = text, FontWeight = FontWeights.SemiBold, MaxWidth = 320, TextTrimming = TextTrimming.CharacterEllipsis };
            words.SetResourceReference(TextBlock.ForegroundProperty, "Ink");
            var label = new Border { Child = words, CornerRadius = new CornerRadius(13), Padding = new Thickness(11, 4, 11, 5), BorderThickness = new Thickness(1), Opacity = now ? 1 : 0.45 };
            label.SetResourceReference(Border.BackgroundProperty, "Surface");
            label.SetResourceReference(Border.BorderBrushProperty, "Line");
            // Above what it belongs to, or below when there is no room.
            Put(label, Math.Max(6, x), y >= 36 ? y - 33 : y + h + 6);
        }

        var what = _steps[Math.Min(_current, _steps.Count - 1)].Label;
        StepChanged?.Invoke(_goesOn ? $"{_current + 1} of {_steps.Count}" : "", _goesOn ? what ?? "Click what is marked" : _banner ?? what ?? "Here");
    }

    private void Put(UIElement element, double x, double y)
    {
        Canvas.SetLeft(element, x);
        Canvas.SetTop(element, y);
        Sheet.Children.Add(element);
    }

    private (double X, double Y) Scale() =>
        PresentationSource.FromVisual(this)?.CompositionTarget is { } target ? (target.TransformFromDevice.M11, target.TransformFromDevice.M22) : (1, 1);
}
