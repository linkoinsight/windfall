using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Color = System.Windows.Media.Color;

namespace Windfall.Daemon.UI;

public partial class StatusPillWindow : Window
{
    public event Action? MicToggleRequested;
    public event Action? GearCycleRequested;
    public event Action? ModeCycleRequested;
    public event Action? StopOrResetRequested;
    public event Action? ClosePillRequested;

    private bool _emergencyLatched;

    public StatusPillWindow()
    {
        InitializeComponent();
        SourceInitialized += OnSourceInitialized;
        Loaded += OnLoaded;
    }

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        var hwnd = new WindowInteropHelper(this).Handle;
        var exStyle = NativeMethods.GetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE);
        NativeMethods.SetWindowLong(
            hwnd,
            NativeMethods.GWL_EXSTYLE,
            exStyle | NativeMethods.WS_EX_TOOLWINDOW | NativeMethods.WS_EX_NOACTIVATE);

        NativeMethods.SetWindowDisplayAffinity(hwnd, NativeMethods.WDA_EXCLUDEFROMCAPTURE);
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        var area = SystemParameters.WorkArea;
        Left = area.Left + (area.Width - ActualWidth) / 2;
        Top = area.Top + 12;
    }

    public void ShowStreamingPartialTranscript(string partialText)
    {
        if (string.IsNullOrWhiteSpace(partialText))
            return;

        StateLabel.Text = "SPEAKING";
        StateDot.Fill = new SolidColorBrush(Color.FromRgb(56, 189, 248));
        DetailText.Foreground = new SolidColorBrush(Color.FromRgb(186, 230, 253));
        DetailText.Text = $"▸ {partialText}";
        LatencyBadge.Visibility = Visibility.Collapsed;
    }

    public void UpdateState(
        AgentVisualState state,
        string detail,
        SafetyMode mode,
        bool voiceActive,
        long? latencyMs = null,
        BrainGear gear = BrainGear.Auto,
        bool wakeWordEnabled = true)
    {
        _emergencyLatched = state == AgentVisualState.EmergencyStopped;

        var (label, dotColor) = state switch
        {
            AgentVisualState.Listening => ("LISTENING", Color.FromRgb(56, 189, 248)),
            AgentVisualState.Thinking => ("ROUTING", Color.FromRgb(167, 139, 250)),
            AgentVisualState.Acting => ("ACTING", Color.FromRgb(16, 185, 129)),
            AgentVisualState.GuideMode => ("GUIDE", Color.FromRgb(245, 158, 11)),
            AgentVisualState.AwaitingConfirmation => ("CONFIRM", Color.FromRgb(251, 146, 60)),
            AgentVisualState.Paused => ("PAUSED", Color.FromRgb(234, 179, 8)),
            AgentVisualState.EmergencyStopped => ("STOPPED", Color.FromRgb(239, 68, 68)),
            _ => ("WINDFALL", wakeWordEnabled ? Color.FromRgb(14, 165, 233) : Color.FromRgb(100, 116, 139))
        };

        StateLabel.Text = label;
        StateDot.Fill = new SolidColorBrush(dotColor);
        DetailText.Foreground = new SolidColorBrush(Color.FromRgb(203, 213, 225));
        var fallbackIdle = wakeWordEnabled ? "Say 'Hey Windfall' or Ctrl+Space" : "Mic Off · Press Ctrl+Space";
        DetailText.Text = string.IsNullOrWhiteSpace(detail) ? fallbackIdle : detail;

        if (latencyMs is > 0)
        {
            LatencyText.Text = $"{latencyMs} ms";
            LatencyBadge.Visibility = Visibility.Visible;
        }
        else if (state is AgentVisualState.Listening or AgentVisualState.Thinking)
        {
            LatencyBadge.Visibility = Visibility.Collapsed;
        }

        if (voiceActive)
        {
            MicButton.Content = "Mic Live";
            MicButton.Foreground = new SolidColorBrush(Color.FromRgb(236, 254, 255));
            MicButton.Background = new SolidColorBrush(Color.FromRgb(14, 116, 144));
            MicButton.BorderBrush = new SolidColorBrush(Color.FromRgb(34, 211, 238));
        }
        else if (wakeWordEnabled)
        {
            MicButton.Content = "Wake On";
            MicButton.Foreground = new SolidColorBrush(Color.FromRgb(125, 211, 252));
            MicButton.Background = new SolidColorBrush(Color.FromRgb(12, 74, 110));
            MicButton.BorderBrush = new SolidColorBrush(Color.FromRgb(2, 132, 199));
        }
        else
        {
            MicButton.Content = "Mic Off";
            MicButton.Foreground = new SolidColorBrush(Color.FromRgb(148, 163, 184));
            MicButton.Background = new SolidColorBrush(Color.FromRgb(30, 41, 59));
            MicButton.BorderBrush = new SolidColorBrush(Color.FromRgb(51, 65, 85));
        }

        GearButton.Content = gear switch
        {
            BrainGear.Lite => "Lite",
            BrainGear.Pro => "Pro",
            _ => "Auto"
        };
        GearButton.Foreground = new SolidColorBrush(gear switch
        {
            BrainGear.Pro => Color.FromRgb(253, 224, 71),
            BrainGear.Lite => Color.FromRgb(125, 211, 252),
            _ => Color.FromRgb(196, 181, 253)
        });

        ModeButton.Content = mode switch
        {
            SafetyMode.DryRun => "Dry-Run",
            SafetyMode.TieredLive => "Tiered",
            SafetyMode.FullLive => "Live",
            _ => mode.ToString()
        };

        StopButton.Content = _emergencyLatched ? "Resume" : "Stop";
    }

    private void OnDragHandleDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed)
            DragMove();
    }

    private void OnMicClick(object sender, RoutedEventArgs e) => MicToggleRequested?.Invoke();
    private void OnGearClick(object sender, RoutedEventArgs e) => GearCycleRequested?.Invoke();
    private void OnModeClick(object sender, RoutedEventArgs e) => ModeCycleRequested?.Invoke();
    private void OnStopClick(object sender, RoutedEventArgs e) => StopOrResetRequested?.Invoke();
    private void OnCloseClick(object sender, RoutedEventArgs e) => ClosePillRequested?.Invoke();
}
