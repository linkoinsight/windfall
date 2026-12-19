using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using Path = System.Windows.Shapes.Path;
using Point = System.Windows.Point;

namespace Windfall.Daemon.UI;

/// <summary>Windfall's mark: a leaf. It follows the voice while somebody speaks, sways while there is work going on, and is still otherwise.</summary>
public sealed class LeafMark : Viewbox
{
    private readonly Path _leaf = new() { Data = Geometry.Parse("M5.2,18.8 C3.4,11.2 8.8,4.4 20,4 C20.6,15.2 13.2,20.6 5.2,18.8 Z") };
    private readonly Path _vein = Stroke("M6,18 L13.6,10.4", 1.5);
    private readonly Path _stem = Stroke("M2.9,21.1 L5.8,18.2", 1.9);
    private readonly Path _check = Stroke("M4.5,12.8 L9.8,18 L19.8,6.6", 2.6);
    private readonly ScaleTransform _size = new(1, 1);
    private readonly RotateTransform _sway = new();
    private bool _swaying;

    public LeafMark()
    {
        var whole = new Grid { Width = 24, Height = 24, RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = new TransformGroup { Children = { _size, _sway } } };
        foreach (var part in new[] { _leaf, _vein, _stem, _check }) whole.Children.Add(part);
        _vein.SetResourceReference(Shape.StrokeProperty, "Surface");
        _check.Visibility = Visibility.Collapsed;
        Child = whole;
        Color("Leaf");
    }

    private static Path Stroke(string shape, double width) => new()
    {
        Data = Geometry.Parse(shape), StrokeThickness = width, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
    };

    public void Color(string name)
    {
        _leaf.SetResourceReference(Shape.FillProperty, name);
        _stem.SetResourceReference(Shape.StrokeProperty, name);
        _check.SetResourceReference(Shape.StrokeProperty, name);
    }

    public bool IsCheck
    {
        set
        {
            _check.Visibility = value ? Visibility.Visible : Visibility.Collapsed;
            _leaf.Visibility = _vein.Visibility = _stem.Visibility = value ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    /// <summary>How loud the voice is, from 0 to 1.</summary>
    public double Level
    {
        set
        {
            if (!Look.Moves) return;
            var to = Look.To(1 + Math.Clamp(value, 0, 1) * 0.32, 90);
            _size.BeginAnimation(ScaleTransform.ScaleXProperty, to);
            _size.BeginAnimation(ScaleTransform.ScaleYProperty, to);
        }
    }

    public bool IsSwaying
    {
        set
        {
            if (value == _swaying) return;
            _swaying = value;
            _sway.BeginAnimation(RotateTransform.AngleProperty, !value || !Look.Moves ? Look.To(0, 200) : new DoubleAnimation(-16, 16, TimeSpan.FromMilliseconds(850))
            {
                AutoReverse = true,
                RepeatBehavior = RepeatBehavior.Forever,
                EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut }
            });
        }
    }
}
