using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Brushes = System.Windows.Media.Brushes;
using Path = System.Windows.Shapes.Path;
using Point = System.Windows.Point;

namespace Windfall.Daemon.UI;

/// <summary>Windfall's own pointer: it shows where Windfall presses, while the user's stays where it is. A small window that moves, so nothing covers the screen.</summary>
public sealed class PointerWindow : Window
{
    private const double Side = 88;
    private static readonly TimeSpan Glide = TimeSpan.FromMilliseconds(130);

    private readonly Ellipse _ring = new() { Width = 34, Height = 34, StrokeThickness = 2, Opacity = 0, RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = new ScaleTransform(1, 1) };
    private readonly DispatcherTimer _gone = new() { Interval = TimeSpan.FromMilliseconds(1600) };
    private readonly Stopwatch _clock = new();
    private (double X, double Y) _at, _from, _to;
    private bool _moving;

    public PointerWindow()
    {
        (Title, Width, Height) = ("Windfall pointer", Side, Side);
        (WindowStyle, AllowsTransparency, Background, ResizeMode) = (WindowStyle.None, true, Brushes.Transparent, ResizeMode.NoResize);
        (Topmost, ShowInTaskbar, ShowActivated, IsHitTestVisible, Opacity) = (true, false, false, false, 0);

        var arrow = new Path
        {
            Data = Geometry.Parse("M0,0 L0,17 L4.6,12.9 L7.7,19.7 L10.9,18.3 L7.9,11.7 L13.8,11.4 Z"),
            StrokeThickness = 1.4,
            Stroke = Brushes.White,
            StrokeLineJoin = PenLineJoin.Round,
            Effect = new DropShadowEffect { BlurRadius = 6, ShadowDepth = 1.5, Direction = 270, Opacity = 0.4 }
        };
        arrow.SetResourceReference(Shape.FillProperty, "Leaf");
        _ring.SetResourceReference(Shape.StrokeProperty, "Leaf");
        Canvas.SetLeft(arrow, Side / 2);
        Canvas.SetTop(arrow, Side / 2);
        Canvas.SetLeft(_ring, (Side - _ring.Width) / 2);
        Canvas.SetTop(_ring, (Side - _ring.Height) / 2);
        Content = new Canvas { Children = { _ring, arrow } };

        Look.Dress(this);
        Look.StayOutOfTheWay(this, clicksPassThrough: true);
        _gone.Tick += (_, _) => Fade();
    }

    public void PointAt(ScreenRect target)
    {
        var appearing = !IsVisible || Opacity < 0.05;
        if (!IsVisible) Show();
        BeginAnimation(OpacityProperty, Look.To(1, 60));
        _to = (target.CenterX, target.CenterY);
        _from = appearing || !Look.Moves ? _to : _at;
        _clock.Restart();
        if (!_moving)
        {
            _moving = true;
            CompositionTarget.Rendering += Step;
        }
        _gone.Stop();
        _gone.Start();
    }

    private void Step(object? sender, EventArgs e)
    {
        const uint keepSize = 0x0001;
        var t = Math.Min(1, _clock.Elapsed / Glide);
        var eased = 1 - Math.Pow(1 - t, 3);
        _at = (_from.X + (_to.X - _from.X) * eased, _from.Y + (_to.Y - _from.Y) * eased);
        var hwnd = new WindowInteropHelper(this).Handle;
        // Its size in pixels changes with the screen it is on.
        if (NativeMethods.GetWindowRect(hwnd, out var size))
            NativeMethods.SetWindowPos(hwnd, -1, (int)(_at.X - (size.Right - size.Left) / 2.0), (int)(_at.Y - (size.Bottom - size.Top) / 2.0), 0, 0, NativeMethods.SWP_NOACTIVATE | keepSize);
        if (t < 1) return;
        _moving = false;
        CompositionTarget.Rendering -= Step;
        Pulse();
    }

    private void Pulse()
    {
        if (!Look.Moves) return;
        var span = TimeSpan.FromMilliseconds(320);
        var scale = (ScaleTransform)_ring.RenderTransform;
        foreach (var side in new[] { ScaleTransform.ScaleXProperty, ScaleTransform.ScaleYProperty })
            scale.BeginAnimation(side, new DoubleAnimation(0.4, 1.25, span) { EasingFunction = new CubicEase() });
        _ring.BeginAnimation(OpacityProperty, new DoubleAnimation(0.9, 0, span));
    }

    private void Fade()
    {
        _gone.Stop();
        var fade = Look.To(0, Look.Moves ? 200 : 0);
        fade.Completed += (_, _) => { if (!_gone.IsEnabled) Hide(); };
        BeginAnimation(OpacityProperty, fade);
    }
}
