using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using HorizontalAlignment = System.Windows.HorizontalAlignment;
using Path = System.Windows.Shapes.Path;
using Rectangle = System.Windows.Shapes.Rectangle;

namespace Windfall.Daemon.UI;

public enum Sign { Leaf, QuietLeaf, BusyLeaf, Listening, Working, Check, Careful, Serious, Wrong, Paused, No }

/// <summary>
/// The sign that tells at a glance what is going on: three bars that follow the voice, a ring that goes round while there is work, a sign of its own for what
/// needs care, and otherwise Windfall's leaf, with the ring around it while something is made in the background.
/// </summary>
public sealed class LeafMark : Viewbox
{
    private const string Circle = "M12,2 A10,10 0 1 1 11.99,2 Z";
    private static readonly double[] Quiet = [7, 11, 8], Loud = [17, 21, 15];
    // The leaf inside the ring.
    private static readonly ScaleTransform Small = Frozen(new(0.56, 0.56, 12, 12));

    private readonly Grid _leaf = new(), _bars = new();
    private readonly Path _blade = new() { Data = Geometry.Parse("M5.2,18.8 C3.4,11.2 8.8,4.4 20,4 C20.6,15.2 13.2,20.6 5.2,18.8 Z") };
    private readonly Path _stem = Stroke("M2.9,21.1 L5.8,18.2", 1.9);
    private readonly Path _track = Stroke(Circle, 2.7), _ring = Stroke("M12,2 A10,10 0 0 1 22,12", 2.7);
    private readonly Path _check = Stroke("M4.5,12.8 L9.8,18 L19.8,6.6", 2.6);
    private readonly Path _cross = Stroke("M6,6 L18,18 M18,6 L6,18", 2.2);
    private readonly Path _plate = Stroke("", 2.6);
    private readonly Path _glyph = Stroke("", 2.2);
    private readonly Path _block = new() { Data = Geometry.Parse("M6.5,4.5 H9 A1,1 0 0 1 10,5.5 V18.5 A1,1 0 0 1 9,19.5 H6.5 A1,1 0 0 1 5.5,18.5 V5.5 A1,1 0 0 1 6.5,4.5 Z M15,4.5 H17.5 A1,1 0 0 1 18.5,5.5 V18.5 A1,1 0 0 1 17.5,19.5 H15 A1,1 0 0 1 14,18.5 V5.5 A1,1 0 0 1 15,4.5 Z") };
    private readonly RotateTransform _turn = new(0, 12, 12);
    private Sign? _sign;
    private long _heardAt;
    private bool _waits;
    private bool _fullLive;

    /// <summary>Switches active listening/working/leaf accents between green (Ask) and red (Full Live).</summary>
    public bool IsFullLive
    {
        get => _fullLive;
        set
        {
            if (_fullLive == value) return;
            _fullLive = value;
            ApplyAccent();
        }
    }

    public LeafMark()
    {
        var vein = Stroke("M6,18 L13.6,10.4", 1.5);
        vein.SetResourceReference(Shape.StrokeProperty, "Surface");
        foreach (var part in new[] { _blade, _stem, vein }) _leaf.Children.Add(part);
        for (var i = 0; i < 3; i++)
        {
            var bar = new Rectangle { Width = 4, Height = Quiet[i], RadiusX = 2, RadiusY = 2, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(3 + i * 7, 0, 0, 0) };
            bar.SetResourceReference(Shape.FillProperty, "Leaf");
            _bars.Children.Add(bar);
        }
        _ring.RenderTransform = _turn;
        _track.Opacity = 0.22;
        foreach (var (part, colour) in new[] { (_track, "Leaf"), (_ring, "Leaf"), (_check, "Leaf"), (_cross, "Soft"), (_block, "Soft") }) part.SetResourceReference(part == _block ? Shape.FillProperty : Shape.StrokeProperty, colour);

        var whole = new Grid { Width = 24, Height = 24 };
        foreach (var part in new UIElement[] { _track, _ring, _leaf, _bars, _check, _cross, _plate, _glyph, _block }) whole.Children.Add(part);
        Child = whole;
        Show(Sign.Leaf);
        IsVisibleChanged += (_, _) => Move();
    }

    private static ScaleTransform Frozen(ScaleTransform scale) { scale.Freeze(); return scale; }

    private static Path Stroke(string shape, double width) => new()
    {
        Data = Geometry.Parse(shape), StrokeThickness = width, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
    };

    public void Show(Sign sign)
    {
        if (sign == _sign) return;
        _sign = sign;
        static Visibility If(bool seen) => seen ? Visibility.Visible : Visibility.Collapsed;

        _leaf.Visibility = If(sign is Sign.Leaf or Sign.QuietLeaf or Sign.BusyLeaf);
        _leaf.RenderTransform = sign == Sign.BusyLeaf ? Small : Transform.Identity;
        _bars.Visibility = If(sign == Sign.Listening);
        _track.Visibility = _ring.Visibility = If(sign is Sign.Working or Sign.BusyLeaf);
        _check.Visibility = If(sign == Sign.Check);
        _cross.Visibility = If(sign == Sign.No);
        _plate.Visibility = _glyph.Visibility = If(sign is Sign.Careful or Sign.Serious or Sign.Wrong);
        _block.Visibility = If(sign == Sign.Paused);

        ApplyAccent();

        // A triangle for care, a shield for what cannot be taken back, a disc for what went wrong.
        (_plate.Data, _glyph.Data) = sign switch
        {
            Sign.Careful => (Geometry.Parse("M12,4 L21.3,20 H2.7 Z"), Geometry.Parse("M12,9.6 L12,14.2 M12,17.4 L12,17.45")),
            Sign.Serious => (Geometry.Parse("M12,2.6 L20.4,5.4 V11.4 C20.4,16.4 17,19.9 12,21.6 C7,19.9 3.6,16.4 3.6,11.4 V5.4 Z"), Geometry.Parse("M12,7.6 L12,12.8 M12,16.5 L12,16.55")),
            _ => (Geometry.Parse("M12,2.6 A9.4,9.4 0 1 1 11.99,2.6 Z"), Geometry.Parse("M12,7 L12,12.8 M12,16.8 L12,16.85"))
        };
        foreach (var part in new[] { Shape.FillProperty, Shape.StrokeProperty }) _plate.SetResourceReference(part, sign == Sign.Careful ? "Amber" : "Wrong");
        _glyph.SetResourceReference(Shape.StrokeProperty, sign == Sign.Careful ? "OnAmber" : "Surface");

        Move();
    }

    /// <summary>What goes on for ever goes on only as long as it is seen: everything would be drawn anew sixty times a second for it, also when the capsule has gone.</summary>
    private void Move()
    {
        // In the background it can go on for an hour. Then it goes round slowly, and is drawn no more often than that takes.
        var isBeside = _sign == Sign.BusyLeaf;
        _turn.BeginAnimation(RotateTransform.AngleProperty, (isBeside || _sign == Sign.Working) && IsVisible && Look.Moves
            ? Calmly(new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(isBeside ? 4000 : 900)), isBeside ? 12 : 30) : null);
        Wait(_sign == Sign.Listening);
    }

    /// <summary>True while something in it moves that does not end by itself.</summary>
    internal bool IsMoving => _turn.HasAnimatedProperties || ((Rectangle)_bars.Children[0]).HasAnimatedProperties;

    private static DoubleAnimation Calmly(DoubleAnimation moving, int aSecond = 30)
    {
        moving.RepeatBehavior = RepeatBehavior.Forever;
        Timeline.SetDesiredFrameRate(moving, aSecond);
        return moving;
    }

    private void ApplyAccent()
    {
        var accent = _fullLive ? "FullLive" : "Leaf";
        foreach (var child in _bars.Children)
            if (child is Rectangle bar) bar.SetResourceReference(Shape.FillProperty, accent);
        _track.SetResourceReference(Shape.StrokeProperty, accent);
        _ring.SetResourceReference(Shape.StrokeProperty, accent);
        var leaf = _sign == Sign.QuietLeaf ? "Soft" : accent;
        _blade.SetResourceReference(Shape.FillProperty, leaf);
        _stem.SetResourceReference(Shape.StrokeProperty, leaf);
    }

    /// <summary>How loud the voice is, from 0 to 1.</summary>
    public double Level
    {
        set
        {
            if (_sign != Sign.Listening || !Look.Moves) return;
            var level = Math.Clamp(value, 0, 1);
            if (level > 0.04) _heardAt = Environment.TickCount64;
            else if (_waits) return;
            else if (Environment.TickCount64 - _heardAt > 700) { Wait(true); return; }
            _waits = false;
            for (var i = 0; i < 3; i++) ((Rectangle)_bars.Children[i]).BeginAnimation(HeightProperty, Look.To(Quiet[i] + (Loud[i] - Quiet[i]) * level, 90));
        }
    }

    /// <summary>Moves a little while it waits for somebody to speak, so that it can be seen that it listens.</summary>
    private void Wait(bool waits)
    {
        _waits = waits;
        for (var i = 0; i < 3; i++)
            ((Rectangle)_bars.Children[i]).BeginAnimation(HeightProperty, !waits || !IsVisible || !Look.Moves ? null
                : Calmly(new DoubleAnimation(Quiet[i] - 2, Quiet[i] + 3, TimeSpan.FromMilliseconds(620 + i * 130)) { AutoReverse = true, EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut } }));
    }
}
