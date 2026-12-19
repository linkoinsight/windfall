using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using Path = System.Windows.Shapes.Path;
using Point = System.Windows.Point;

namespace Windfall.Daemon.UI;

public enum Sign { Leaf, QuietLeaf, Listening, Working, Check, Ask, Wrong, Paused, Stopped }

/// <summary>Windfall's mark, which tells at a glance what is going on: a leaf that follows the voice, a ring around it while there is work, and a sign of its own for the rest.</summary>
public sealed class LeafMark : Viewbox
{
    private const string Circle = "M12,1.5 A10.5,10.5 0 1 1 11.99,1.5 Z";

    private readonly Grid _leaf = new();
    private readonly Path _blade = new() { Data = Geometry.Parse("M5.2,18.8 C3.4,11.2 8.8,4.4 20,4 C20.6,15.2 13.2,20.6 5.2,18.8 Z") };
    private readonly Path _stem = Stroke("M2.9,21.1 L5.8,18.2", 1.9);
    private readonly Path _track = Stroke(Circle, 2), _ring = Stroke("M12,1.5 A10.5,10.5 0 0 1 22.5,12", 2.2);
    private readonly Path _check = Stroke("M4.5,12.8 L9.8,18 L19.8,6.6", 2.6);
    private readonly Path _disc = new() { Data = Geometry.Parse("M12,1 A11,11 0 1 1 11.99,1 Z") };
    private readonly Path _glyph = Stroke("", 2.3);
    private readonly Path _block = new();
    private readonly ScaleTransform _voice = new(1, 1), _size = new(1, 1);
    private readonly RotateTransform _turn = new(0, 12, 12);
    private Sign _sign = Sign.Leaf;

    public LeafMark()
    {
        var vein = Stroke("M6,18 L13.6,10.4", 1.5);
        vein.SetResourceReference(Shape.StrokeProperty, "Surface");
        foreach (var part in new[] { _blade, _stem, vein }) _leaf.Children.Add(part);
        (_leaf.Width, _leaf.Height) = (24, 24);
        _leaf.RenderTransformOrigin = new Point(0.5, 0.5);
        _leaf.RenderTransform = new TransformGroup { Children = { _size, _voice } };
        _ring.RenderTransform = _turn;
        _track.Opacity = 0.2;
        foreach (var (part, colour) in new[] { (_track, "Leaf"), (_ring, "Leaf"), (_check, "Leaf"), (_glyph, "Surface") }) part.SetResourceReference(Shape.StrokeProperty, colour);

        var whole = new Grid { Width = 24, Height = 24 };
        foreach (var part in new UIElement[] { _track, _ring, _leaf, _check, _disc, _glyph, _block }) whole.Children.Add(part);
        Child = whole;
        Show(Sign.Leaf);
    }

    private static Path Stroke(string shape, double width) => new()
    {
        Data = Geometry.Parse(shape), StrokeThickness = width, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
    };

    public void Show(Sign sign)
    {
        static Visibility If(bool seen) => seen ? Visibility.Visible : Visibility.Collapsed;

        _leaf.Visibility = If(sign is Sign.Leaf or Sign.QuietLeaf or Sign.Listening or Sign.Working);
        _track.Visibility = _ring.Visibility = If(sign == Sign.Working);
        _check.Visibility = If(sign == Sign.Check);
        _disc.Visibility = _glyph.Visibility = If(sign is Sign.Ask or Sign.Wrong);
        _block.Visibility = If(sign is Sign.Paused or Sign.Stopped);

        var leaf = sign == Sign.QuietLeaf ? "Soft" : "Leaf";
        _blade.SetResourceReference(Shape.FillProperty, leaf);
        _stem.SetResourceReference(Shape.StrokeProperty, leaf);
        _disc.SetResourceReference(Shape.FillProperty, sign == Sign.Ask ? "Ask" : "Wrong");
        _block.SetResourceReference(Shape.FillProperty, "Soft");
        _glyph.Data = Geometry.Parse(sign == Sign.Ask ? "M8.9,9.2 C8.9,5.2 15.3,5.4 15.1,9.3 C15,11.6 12,11.8 12,14.2 M12,17.9 L12,17.95" : "M12,6.4 L12,13.2 M12,17.5 L12,17.55");
        _block.Data = Geometry.Parse(sign == Sign.Paused
            ? "M6.5,4.5 H9 A1,1 0 0 1 10,5.5 V18.5 A1,1 0 0 1 9,19.5 H6.5 A1,1 0 0 1 5.5,18.5 V5.5 A1,1 0 0 1 6.5,4.5 Z M15,4.5 H17.5 A1,1 0 0 1 18.5,5.5 V18.5 A1,1 0 0 1 17.5,19.5 H15 A1,1 0 0 1 14,18.5 V5.5 A1,1 0 0 1 15,4.5 Z"
            : "M7.5,5 H16.5 A2.5,2.5 0 0 1 19,7.5 V16.5 A2.5,2.5 0 0 1 16.5,19 H7.5 A2.5,2.5 0 0 1 5,16.5 V7.5 A2.5,2.5 0 0 1 7.5,5 Z");

        if (sign == _sign) return;
        _sign = sign;
        if (sign != Sign.Listening) Level = 0;
        var size = Look.To(sign == Sign.Working ? 0.56 : 1, Look.Moves ? 200 : 0);
        _size.BeginAnimation(ScaleTransform.ScaleXProperty, size);
        _size.BeginAnimation(ScaleTransform.ScaleYProperty, size);
        _turn.BeginAnimation(RotateTransform.AngleProperty, sign == Sign.Working && Look.Moves
            ? new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(1100)) { RepeatBehavior = RepeatBehavior.Forever } : null);
        // Breathes while it waits for somebody to speak.
        _leaf.BeginAnimation(OpacityProperty, sign == Sign.Listening && Look.Moves
            ? new DoubleAnimation(1, 0.55, TimeSpan.FromMilliseconds(1300)) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut } } : null);
    }

    /// <summary>How loud the voice is, from 0 to 1.</summary>
    public double Level
    {
        set
        {
            if (!Look.Moves) return;
            var to = Look.To(1 + Math.Clamp(value, 0, 1) * 0.32, 90);
            _voice.BeginAnimation(ScaleTransform.ScaleXProperty, to);
            _voice.BeginAnimation(ScaleTransform.ScaleYProperty, to);
        }
    }
}
