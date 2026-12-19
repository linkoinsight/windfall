using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Shapes;
using Windfall.Core.Assistants;
using CheckBox = System.Windows.Controls.CheckBox;

namespace Windfall.Daemon.UI;

/// <summary>The other apps on the computer that can use Windfall, with a switch for each. None is switched on by anybody but the user.</summary>
public partial class AppsWindow : Window
{
    private readonly AppLinks _links;

    public AppsWindow(AppLinks links)
    {
        _links = links;
        InitializeComponent();
        Look.Dress(this);
        foreach (var app in links.Here) Add(app);
        if (Apps.Children.Count == 0) Found.Visibility = Visibility.Collapsed;
    }

    private void Add(AppLink app)
    {
        if (Apps.Children.Count > 0) Apps.Children.Add(new System.Windows.Shapes.Rectangle { Style = (Style)FindResource("Between") });
        var isOn = new CheckBox { Style = (Style)FindResource("OnOff"), IsChecked = app.Target is not null };
        AutomationProperties.SetName(isOn, app.Name);
        var note = new TextBlock { Style = (Style)FindResource("Why"), Visibility = Visibility.Collapsed };
        AutomationProperties.SetLiveSetting(note, AutomationLiveSetting.Polite);
        var text = new StackPanel { Style = (Style)FindResource("Text"), Children = { new TextBlock { Text = app.Name }, note } };
        Apps.Children.Add(new DockPanel { Style = (Style)FindResource("Row"), Children = { isOn, text } });

        isOn.Click += async (_, _) =>
        {
            var on = isOn.IsChecked == true;
            isOn.IsEnabled = false;
            Say("One moment…");
            try
            {
                await app.SetAsync(on);
                Say(on ? app.Then : null);
            }
            catch (AppLinkProblem ex) { Say(ex.Message); }
            // Shown as it became.
            isOn.IsChecked = app.Target is not null;
            isOn.IsEnabled = true;
        };

        void Say(string? what)
        {
            note.Text = what ?? "";
            note.Visibility = what is null ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    private void OnCopy(object sender, RoutedEventArgs e)
    {
        try { System.Windows.Clipboard.SetText(_links.ForOthers); Copy.Content = "Copied"; }
        catch (ExternalException) { /* Another program has the clipboard open. The button is still there. */ }
    }
}
