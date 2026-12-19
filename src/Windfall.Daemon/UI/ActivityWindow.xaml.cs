using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using Windfall.Core.Audit;

namespace Windfall.Daemon.UI;

/// <summary>What Windfall has done, the newest first, in words and not as a file of codes.</summary>
public partial class ActivityWindow : Window
{
    private readonly Action _forget;

    public ActivityWindow(IReadOnlyList<Activity> activities, Action forget)
    {
        _forget = forget;
        InitializeComponent();
        Look.Dress(this);
        Show(activities);
    }

    private void Show(IReadOnlyList<Activity> activities)
    {
        Lines.Children.Clear();
        Forget.IsEnabled = activities.Count > 0;
        if (activities.Count == 0)
        {
            Lines.Children.Add(Words("Nothing yet.", "Soft", new Thickness(2, 6, 0, 0)));
            return;
        }
        foreach (var day in activities.GroupBy(a => a.At.Date))
        {
            Lines.Children.Add(Words(NameOf(day.Key), "Soft", new Thickness(2, Lines.Children.Count == 0 ? 2 : 16, 0, 6), 12, FontWeights.SemiBold));
            var rows = new StackPanel();
            foreach (var activity in day)
            {
                if (rows.Children.Count > 0)
                {
                    var line = new Border { Height = 1 };
                    line.SetResourceReference(Border.BackgroundProperty, "Line");
                    rows.Children.Add(line);
                }
                rows.Children.Add(Row(activity));
            }
            var card = new Border { Child = rows, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1) };
            card.SetResourceReference(Border.BackgroundProperty, "Card");
            card.SetResourceReference(Border.BorderBrushProperty, "Line");
            Lines.Children.Add(card);
        }
    }

    private static DockPanel Row(Activity activity)
    {
        var row = new DockPanel { Margin = new Thickness(14, 10, 14, 10) };
        var mark = new LeafMark { Width = 15, Height = 15, Margin = new Thickness(0, 3, 12, 0), VerticalAlignment = VerticalAlignment.Top };
        mark.Show(activity.Kind switch { ActivityKind.Done => Sign.Check, ActivityKind.Failed => Sign.Wrong, ActivityKind.Stopped => Sign.Paused, ActivityKind.Declined => Sign.No, _ => Sign.Careful });
        var time = Words(activity.At.ToString("t", CultureInfo.CurrentCulture), "Soft", new Thickness(14, 1, 0, 0), 12);
        // Figures of the same width, so that the colons stand in line.
        System.Windows.Documents.Typography.SetNumeralAlignment(time, FontNumeralAlignment.Tabular);
        DockPanel.SetDock(time, Dock.Right);
        var words = new StackPanel();
        var what = Words(activity.What, "Ink", default, activity.IsCode ? 13 : 14);
        if (activity.IsCode) what.FontFamily = new System.Windows.Media.FontFamily("Cascadia Mono, Consolas");
        words.Children.Add(what);
        foreach (var more in new[] { activity.Said is { } said ? $"“{said}”" : null, activity.More })
            if (!string.IsNullOrWhiteSpace(more)) words.Children.Add(Words(more, "Soft", new Thickness(0, 1, 0, 0), 12));
        foreach (var part in new UIElement[] { mark, time, words }) row.Children.Add(part);
        return row;
    }

    private static TextBlock Words(string text, string colour, Thickness margin, double size = 14, FontWeight? weight = null)
    {
        var block = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, Margin = margin, FontSize = size, FontWeight = weight ?? FontWeights.Normal };
        block.SetResourceReference(TextElement.ForegroundProperty, colour);
        return block;
    }

    private static string NameOf(DateTime day) => (DateTime.Today - day).Days switch
    {
        0 => "Today", 1 => "Yesterday", _ => day.ToString("dddd d MMMM", CultureInfo.GetCultureInfo("en-GB"))
    };

    private void OnForget(object sender, RoutedEventArgs e)
    {
        _forget();
        Show([]);
    }
}
