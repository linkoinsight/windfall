using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Windfall.Core.Memory;
using Button = System.Windows.Controls.Button;

namespace Windfall.Daemon.UI;

/// <summary>What the user has told Windfall, and a button that takes each of it away.</summary>
public partial class MemoryWindow : Window
{
    private readonly WindfallMemoryStore _store;
    // Those that were taken away here stay until the window is closed, so that a slip can be undone.
    private readonly List<MemoryFact> _gone = [];

    public MemoryWindow(WindfallMemoryStore store)
    {
        _store = store;
        InitializeComponent();
        Look.Dress(this);
        MaxHeight = SystemParameters.WorkArea.Height;
        Refresh();
    }

    /// <summary>Shows what is kept now.</summary>
    public void Refresh()
    {
        Lines.Children.Clear();
        var kept = _store.ListFacts();
        _gone.RemoveAll(g => kept.Any(k => k.Key.Equals(g.Key, StringComparison.OrdinalIgnoreCase)));
        foreach (var fact in kept.Concat(_gone).OrderByDescending(f => f.UpdatedAtUtc)) Add(fact);
        if (Lines.Children.Count == 0) Lines.Children.Add(new DockPanel { Style = (Style)FindResource("Row"), Children = { new TextBlock { Style = (Style)FindResource("Why"), FontSize = 14, VerticalAlignment = VerticalAlignment.Center, Text = "Nothing yet" } } });
    }

    private void Add(MemoryFact fact)
    {
        if (Lines.Children.Count > 0) Lines.Children.Add(new System.Windows.Shapes.Rectangle { Style = (Style)FindResource("Between") });
        var button = new Button { Style = (Style)FindResource("Side") };
        var text = new StackPanel
        {
            Style = (Style)FindResource("Text"),
            Children = { new TextBlock { Text = fact.InWords, TextWrapping = TextWrapping.Wrap }, new TextBlock { Style = (Style)FindResource("Why"), Text = $"{fact.UpdatedAtUtc.ToLocalTime():d MMMM yyyy}" } }
        };
        Lines.Children.Add(new DockPanel { Style = (Style)FindResource("Row"), Children = { button, text } });
        Set(_gone.Contains(fact));
        button.Click += (_, _) =>
        {
            var goes = !_gone.Remove(fact);
            if (goes)
            {
                _gone.Add(fact);
                _store.ForgetFact(fact.Key);
            }
            else _store.Restore(fact);
            // The button stays where it is, and so does who came to it with the keyboard.
            Set(goes);
        };

        void Set(bool isGone)
        {
            button.Content = isGone ? "Undo" : "Forget";
            AutomationProperties.SetName(button, $"{button.Content} {fact.InWords}");
            text.Opacity = isGone ? 0.45 : 1;
        }
    }
}
