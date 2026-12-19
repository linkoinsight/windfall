using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Native.Win32;
using Color = System.Windows.Media.Color;

namespace Windfall.Daemon.UI;

/// <summary>
/// Asks before something risky. Only a click on the button is a yes. The window never takes the keyboard, so an Enter the user
/// was typing, or one Windfall sends itself, cannot answer it, and the program being worked in keeps its place.
/// </summary>
public partial class ConfirmDialogWindow : Window
{
    private const int AnswerWithinSeconds = 60;

    // Long enough to see the question before the button under the pointer starts to work.
    private static readonly TimeSpan ReadFirst = TimeSpan.FromMilliseconds(600);

    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(200) };
    private DateTime _openedAt;
    private bool _seen;

    public bool Approved { get; private set; }

    public ConfirmDialogWindow(RiskDecision decision, string actionSummary)
    {
        InitializeComponent();

        TierText.Text = decision.Tier == RiskTier.Destructive ? "DESTRUCTIVE ACTION" : "ELEVATED ACTION";
        TierBadge.Background = new SolidColorBrush(
            decision.Tier == RiskTier.Destructive ? Color.FromRgb(127, 29, 29) : Color.FromRgb(120, 53, 15));
        ActionSummaryText.Text = actionSummary;
        ReasonText.Text = decision.Reason;

        SourceInitialized += (_, _) =>
        {
            var hwnd = new WindowInteropHelper(this).Handle;
            NativeMethods.SetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE,
                NativeMethods.GetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE) | NativeMethods.WS_EX_NOACTIVATE | NativeMethods.WS_EX_TOOLWINDOW);
        };

        Loaded += (_, _) =>
        {
            var area = SystemParameters.WorkArea;
            Left = area.Right - ActualWidth - 24;
            Top = area.Bottom - ActualHeight - 24;
            _openedAt = DateTime.UtcNow;
            _timer.Tick += (_, _) => OnTick();
            OnTick();
            _timer.Start();
        };
        // The pause is for reading, so it starts when the question can be seen and not while the window is being built.
        ContentRendered += (_, _) =>
        {
            _seen = true;
            _openedAt = DateTime.UtcNow;
            OnTick();
        };
        Closed += (_, _) => _timer.Stop();
    }

    /// <summary>Closes the question with a no. Safe to call more than once.</summary>
    public void Deny()
    {
        if (!IsLoaded) return;
        Approved = false;
        Close();
    }

    private void OnTick()
    {
        var open = DateTime.UtcNow - _openedAt;
        ApproveButton.IsEnabled = _seen && open >= ReadFirst;
        var left = AnswerWithinSeconds - (int)open.TotalSeconds;
        CountdownText.Text = $"Click to answer. Nothing happens without a yes; closes in {Math.Max(0, left)} s.";
        if (left <= 0) Deny();
    }

    private void OnApproveClick(object sender, RoutedEventArgs e)
    {
        Approved = true;
        Close();
    }

    private void OnDenyClick(object sender, RoutedEventArgs e) => Deny();
}
