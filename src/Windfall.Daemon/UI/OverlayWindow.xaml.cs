using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Brushes = System.Windows.Media.Brushes;
using Color = System.Windows.Media.Color;
using ColorConverter = System.Windows.Media.ColorConverter;
using FontFamily = System.Windows.Media.FontFamily;
using Point = System.Windows.Point;
using Rectangle = System.Windows.Shapes.Rectangle;

namespace Windfall.Daemon.UI;

public partial class OverlayWindow : Window
{
    private readonly DispatcherTimer _clearGuideTimer;
    private readonly DispatcherTimer _fadeCursorTimer;
    private readonly DispatcherTimer _hideHudCardTimer;
    private readonly List<UIElement> _guideElements = [];
    private readonly List<UIElement> _rippleElements = [];

    private IReadOnlyList<OverlayAnnotation> _guideQueue = [];
    private int _activeGuideStepIndex;
    private bool _guideAutoAdvance;
    private string? _guideBannerPrefix;

    private ScreenRect _virtualBounds;
    private double _lastCursorDipX = -1;
    private double _lastCursorDipY = -1;

    public OverlayWindow()
    {
        InitializeComponent();

        _clearGuideTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(15) };
        _clearGuideTimer.Tick += (_, _) =>
        {
            _clearGuideTimer.Stop();
            ClearGuideAnnotations();
        };

        _fadeCursorTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1600) };
        _fadeCursorTimer.Tick += (_, _) =>
        {
            _fadeCursorTimer.Stop();
            FadeOutAiCursor();
        };

        _hideHudCardTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(10) };
        _hideHudCardTimer.Tick += (_, _) =>
        {
            _hideHudCardTimer.Stop();
            HudCardBorder.Visibility = Visibility.Collapsed;
        };

        SourceInitialized += OnSourceInitialized;
        Loaded += (_, _) => SyncBoundsToVirtualDesktop();
    }

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        var hwnd = new WindowInteropHelper(this).Handle;
        var exStyle = NativeMethods.GetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE);
        NativeMethods.SetWindowLong(
            hwnd,
            NativeMethods.GWL_EXSTYLE,
            exStyle | NativeMethods.WS_EX_LAYERED | NativeMethods.WS_EX_TRANSPARENT | NativeMethods.WS_EX_TOOLWINDOW | NativeMethods.WS_EX_NOACTIVATE);

        // Exclude Windfall's overlay from all desktop screenshots.
        NativeMethods.SetWindowDisplayAffinity(hwnd, NativeMethods.WDA_EXCLUDEFROMCAPTURE);
    }

    public void SyncBoundsToVirtualDesktop()
    {
        _virtualBounds = WindowEnumerator.GetVirtualScreenBounds();
        var (scaleX, scaleY) = GetDeviceToDipScale();
        Left = _virtualBounds.X * scaleX;
        Top = _virtualBounds.Y * scaleY;
        Width = Math.Max(100, _virtualBounds.Width * scaleX);
        Height = Math.Max(100, _virtualBounds.Height * scaleY);
    }

    public void SetVisualState(AgentVisualState state)
    {
        var color = state switch
        {
            AgentVisualState.Listening => Color.FromArgb(170, 56, 189, 248),     // Cyan
            AgentVisualState.Thinking => Color.FromArgb(175, 167, 139, 250),     // Violet
            AgentVisualState.Acting => Color.FromArgb(185, 16, 185, 129),        // Emerald
            AgentVisualState.GuideMode => Color.FromArgb(195, 245, 158, 11),     // Amber
            AgentVisualState.AwaitingConfirmation => Color.FromArgb(215, 251, 146, 60),
            AgentVisualState.Paused => Color.FromArgb(175, 234, 179, 8),
            AgentVisualState.EmergencyStopped => Color.FromArgb(225, 239, 68, 68),
            _ => Color.FromArgb(0, 56, 189, 248)
        };

        EdgeAura.BorderBrush = new SolidColorBrush(color);
        EdgeAura.BorderThickness = state == AgentVisualState.Idle ? new Thickness(0) : new Thickness(2.5);
    }

    /// <summary>
    /// Smooth 60fps AI Virtual Cursor glide + target ripple + silent intent micro-chip.
    /// Non-blocking: executes on WPF composition layer at 60fps while Direct UIA finishes in 2ms!
    /// </summary>
    public void AnimateVirtualCursor(ScreenRect physicalBounds, string? label, bool isDirectUia)
    {
        SyncBoundsToVirtualDesktop();
        var (sx, sy) = GetDeviceToDipScale();
        var targetX = (physicalBounds.CenterX - _virtualBounds.X) * sx;
        var targetY = (physicalBounds.CenterY - _virtualBounds.Y) * sy;

        AiCursorContainer.Visibility = Visibility.Visible;
        AiCursorContainer.BeginAnimation(OpacityProperty, null);
        AiCursorContainer.Opacity = 1.0;

        if (!string.IsNullOrWhiteSpace(label))
        {
            AiCursorLabel.Text = label;
            AiCursorChip.Visibility = Visibility.Visible;
        }
        else
        {
            AiCursorChip.Visibility = Visibility.Collapsed;
        }

        if (_lastCursorDipX < 0 || _lastCursorDipY < 0)
        {
            Canvas.SetLeft(AiCursorContainer, targetX);
            Canvas.SetTop(AiCursorContainer, targetY);
        }
        else
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            var dur = TimeSpan.FromMilliseconds(115);
            AiCursorContainer.BeginAnimation(Canvas.LeftProperty, new DoubleAnimation(_lastCursorDipX, targetX, dur) { EasingFunction = ease });
            AiCursorContainer.BeginAnimation(Canvas.TopProperty, new DoubleAnimation(_lastCursorDipY, targetY, dur) { EasingFunction = ease });
        }

        _lastCursorDipX = targetX;
        _lastCursorDipY = targetY;

        SpawnTargetRipple(targetX, targetY, isDirectUia ? Color.FromRgb(16, 185, 129) : Color.FromRgb(56, 189, 248));

        _fadeCursorTimer.Stop();
        _fadeCursorTimer.Start();
    }

    private void SpawnTargetRipple(double cx, double cy, Color accent)
    {
        // Keep ripple count bounded during 500+ actions/min bursts.
        while (_rippleElements.Count > 6)
        {
            var old = _rippleElements[0];
            _rippleElements.RemoveAt(0);
            OverlayCanvas.Children.Remove(old);
        }

        var ripple = new Ellipse
        {
            Width = 36,
            Height = 36,
            Stroke = new SolidColorBrush(accent),
            StrokeThickness = 2.4,
            Fill = new SolidColorBrush(Color.FromArgb(40, accent.R, accent.G, accent.B)),
            RenderTransformOrigin = new Point(0.5, 0.5),
            RenderTransform = new ScaleTransform(0.55, 0.55)
        };

        Canvas.SetLeft(ripple, cx - 18);
        Canvas.SetTop(ripple, cy - 18);
        Canvas.SetZIndex(ripple, -1);
        OverlayCanvas.Children.Add(ripple);
        _rippleElements.Add(ripple);

        var dur = TimeSpan.FromMilliseconds(280);
        var scaleAnim = new DoubleAnimation(0.55, 1.55, dur) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } };
        var fadeAnim = new DoubleAnimation(0.95, 0.0, dur);
        fadeAnim.Completed += (_, _) =>
        {
            OverlayCanvas.Children.Remove(ripple);
            _rippleElements.Remove(ripple);
        };

        ripple.RenderTransform.BeginAnimation(ScaleTransform.ScaleXProperty, scaleAnim);
        ripple.RenderTransform.BeginAnimation(ScaleTransform.ScaleYProperty, scaleAnim);
        ripple.BeginAnimation(OpacityProperty, fadeAnim);
    }

    private void FadeOutAiCursor()
    {
        var fade = new DoubleAnimation(1.0, 0.0, TimeSpan.FromMilliseconds(260));
        fade.Completed += (_, _) => AiCursorContainer.Visibility = Visibility.Collapsed;
        AiCursorContainer.BeginAnimation(OpacityProperty, fade);
    }

    public void ShowHudCard(HudCardRequest card)
    {
        HudCardTitle.Text = string.IsNullOrWhiteSpace(card.Title) ? "WINDFALL" : card.Title.ToUpperInvariant();
        HudCardBody.Text = card.Body;
        HudCardBorder.Visibility = Visibility.Visible;

        var words = card.Body.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length;
        var scaledMs = Math.Max(card.DurationMs, 4500 + words * 280);
        _hideHudCardTimer.Interval = TimeSpan.FromMilliseconds(Math.Clamp(scaledMs, 4500, 45000));
        _hideHudCardTimer.Stop();
        _hideHudCardTimer.Start();
    }

    public void HideHudCard()
    {
        _hideHudCardTimer.Stop();
        HudCardBorder.Visibility = Visibility.Collapsed;
    }

    /// <summary>
    /// Auto-Advancing Interactive Guide Mode v2:
    /// Highlights Step 1 actively (with upcoming steps shown dimly) and advances automatically
    /// as soon as the user physically clicks inside the active step's bounds!
    /// </summary>
    public void ShowGuideAnnotations(OverlayGuideRequest request)
    {
        SyncBoundsToVirtualDesktop();
        if (request.ClearExisting)
            ClearGuideAnnotations();

        if (request.Annotations.Count == 0)
            return;

        _guideQueue = request.Annotations;
        _activeGuideStepIndex = 0;
        _guideAutoAdvance = request.AutoAdvanceSteps && request.Annotations.Count > 1;
        _guideBannerPrefix = request.BannerText;

        RenderCurrentGuideState();

        var maxDurationMs = request.Annotations.Max(a => Math.Clamp(a.DurationMs, 4000, 90000));
        _clearGuideTimer.Interval = TimeSpan.FromMilliseconds(maxDurationMs);
        _clearGuideTimer.Stop();
        _clearGuideTimer.Start();
    }

    public void NotifyPhysicalClick(int physicalX, int physicalY)
    {
        if (!_guideAutoAdvance || _guideQueue.Count == 0 || _activeGuideStepIndex >= _guideQueue.Count)
            return;

        var active = _guideQueue[_activeGuideStepIndex];
        var padded = new ScreenRect(
            active.Bounds.X - 24,
            active.Bounds.Y - 24,
            active.Bounds.Width + 48,
            active.Bounds.Height + 48);

        if (!padded.Contains(physicalX, physicalY))
            return;

        _activeGuideStepIndex++;
        if (_activeGuideStepIndex >= _guideQueue.Count)
        {
            ClearGuideAnnotations();
            SetVisualState(AgentVisualState.Idle);
        }
        else
        {
            RenderCurrentGuideState();
            _clearGuideTimer.Stop();
            _clearGuideTimer.Start();
        }
    }

    private void RenderCurrentGuideState()
    {
        foreach (var el in _guideElements)
            OverlayCanvas.Children.Remove(el);
        _guideElements.Clear();

        var (sx, sy) = GetDeviceToDipScale();

        for (var i = 0; i < _guideQueue.Count; i++)
        {
            if (_guideAutoAdvance && i < _activeGuideStepIndex)
                continue; // Already completed step.

            var ann = _guideQueue[i];
            var isCurrent = !_guideAutoAdvance || i == _activeGuideStepIndex;
            var color = ParseColor(ann.ColorHex);
            var opacity = isCurrent ? 1.0 : 0.30;
            var brush = new SolidColorBrush(color) { Opacity = opacity };

            var x = (ann.Bounds.X - _virtualBounds.X) * sx;
            var y = (ann.Bounds.Y - _virtualBounds.Y) * sy;
            var w = Math.Max(18, ann.Bounds.Width * sx);
            var h = Math.Max(18, ann.Bounds.Height * sy);

            if (ann.Kind == OverlayAnnotationKind.Ring)
            {
                var pad = 6.0;
                var ring = new Ellipse
                {
                    Width = w + pad * 2,
                    Height = h + pad * 2,
                    Stroke = brush,
                    StrokeThickness = isCurrent ? 3.2 : 1.8,
                    Fill = new SolidColorBrush(Color.FromArgb((byte)(isCurrent ? 38 : 12), color.R, color.G, color.B))
                };
                Canvas.SetLeft(ring, x - pad);
                Canvas.SetTop(ring, y - pad);
                OverlayCanvas.Children.Add(ring);
                _guideElements.Add(ring);
            }
            else
            {
                var rect = new Rectangle
                {
                    Width = w + 8,
                    Height = h + 8,
                    RadiusX = 6,
                    RadiusY = 6,
                    Stroke = brush,
                    StrokeThickness = isCurrent ? 3.0 : 1.6,
                    Fill = new SolidColorBrush(Color.FromArgb((byte)(isCurrent ? 34 : 10), color.R, color.G, color.B))
                };
                Canvas.SetLeft(rect, x - 4);
                Canvas.SetTop(rect, y - 4);
                OverlayCanvas.Children.Add(rect);
                _guideElements.Add(rect);
            }

            var stepNum = ann.StepNumber ?? (_guideQueue.Count > 1 ? i + 1 : null);
            var labelText = stepNum is not null
                ? (string.IsNullOrWhiteSpace(ann.Label) ? $"Step {stepNum}" : $"{stepNum}. {ann.Label}")
                : ann.Label;

            if (!string.IsNullOrWhiteSpace(labelText))
            {
                var badge = CreateBadge(labelText, color);
                badge.Opacity = opacity;
                Canvas.SetLeft(badge, Math.Max(8, x));
                Canvas.SetTop(badge, Math.Max(8, y - 32));
                OverlayCanvas.Children.Add(badge);
                _guideElements.Add(badge);
            }
        }

        if (_guideAutoAdvance)
        {
            var cur = _guideQueue[_activeGuideStepIndex];
            BannerText.Text = $"{_guideBannerPrefix ?? "Guide"} — Step {_activeGuideStepIndex + 1}/{_guideQueue.Count}: {cur.Label ?? "Click highlighted target"}";
            BannerBorder.Visibility = Visibility.Visible;
        }
        else if (!string.IsNullOrWhiteSpace(_guideBannerPrefix))
        {
            BannerText.Text = _guideBannerPrefix;
            BannerBorder.Visibility = Visibility.Visible;
        }
        else
        {
            BannerBorder.Visibility = Visibility.Collapsed;
        }

        SetVisualState(AgentVisualState.GuideMode);
    }

    public void ClearGuideAnnotations()
    {
        foreach (var el in _guideElements)
            OverlayCanvas.Children.Remove(el);
        _guideElements.Clear();
        _guideQueue = [];
        _activeGuideStepIndex = 0;
        _guideAutoAdvance = false;
        BannerBorder.Visibility = Visibility.Collapsed;
    }

    private static Border CreateBadge(string text, Color accent) => new()
    {
        Background = new SolidColorBrush(Color.FromArgb(238, 15, 23, 42)),
        BorderBrush = new SolidColorBrush(accent),
        BorderThickness = new Thickness(1.3),
        CornerRadius = new CornerRadius(7),
        Padding = new Thickness(9, 3, 9, 3),
        Child = new TextBlock
        {
            Text = text,
            Foreground = Brushes.White,
            FontFamily = new FontFamily("Segoe UI"),
            FontSize = 12,
            FontWeight = FontWeights.SemiBold
        }
    };

    private (double ScaleX, double ScaleY) GetDeviceToDipScale()
    {
        var source = PresentationSource.FromVisual(this);
        if (source?.CompositionTarget is not null)
        {
            var m = source.CompositionTarget.TransformFromDevice;
            return (m.M11, m.M22);
        }
        return (1.0, 1.0);
    }

    private static Color ParseColor(string hex)
    {
        try
        {
            return (Color)ColorConverter.ConvertFromString(hex);
        }
        catch
        {
            return Color.FromRgb(56, 189, 248);
        }
    }
}
