using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using Windfall.Core.Models;
using KeyEventArgs = System.Windows.Input.KeyEventArgs;
using Color = System.Windows.Media.Color;

namespace Windfall.Daemon.UI;

public partial class ConfirmDialogWindow : Window
{
    public bool Approved { get; private set; }

    public ConfirmDialogWindow(RiskDecision decision, string actionSummary)
    {
        InitializeComponent();

        TierText.Text = decision.Tier == RiskTier.Destructive ? "DESTRUCTIVE ACTION" : "ELEVATED ACTION";
        TierBadge.Background = new SolidColorBrush(
            decision.Tier == RiskTier.Destructive ? Color.FromRgb(127, 29, 29) : Color.FromRgb(120, 53, 15));
        ActionSummaryText.Text = actionSummary;
        ReasonText.Text = decision.Reason;

        Loaded += (_, _) =>
        {
            var area = SystemParameters.WorkArea;
            Left = area.Right - ActualWidth - 24;
            Top = area.Bottom - ActualHeight - 24;
            Activate();
        };
    }

    private void OnApproveClick(object sender, RoutedEventArgs e)
    {
        Approved = true;
        DialogResult = true;
        Close();
    }

    private void OnDenyClick(object sender, RoutedEventArgs e)
    {
        Approved = false;
        DialogResult = false;
        Close();
    }

    private void OnWindowKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter)
        {
            Approved = true;
            DialogResult = true;
            Close();
        }
        else if (e.Key == Key.Escape)
        {
            Approved = false;
            DialogResult = false;
            Close();
        }
    }
}
