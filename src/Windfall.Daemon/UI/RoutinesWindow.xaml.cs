using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Button = System.Windows.Controls.Button;

namespace Windfall.Daemon.UI;

/// <summary>What the user has saved, and what to say to have it done.</summary>
public partial class RoutinesWindow : Window
{
    private readonly MacroStore _store;

    public RoutinesWindow(MacroStore store)
    {
        _store = store;
        InitializeComponent();
        Look.Dress(this);
        MaxHeight = SystemParameters.WorkArea.Height;
        foreach (var routine in store.ListAll().Where(r => r.Scope == "global")) Add(routine);
        if (Lines.Children.Count == 0) Lines.Children.Add(new DockPanel { Style = (Style)FindResource("Row"), Children = { Text("None yet", null) } });
    }

    private StackPanel Text(string what, string? more)
    {
        var text = new StackPanel { Style = (Style)FindResource("Text"), Children = { new TextBlock { Text = what, TextWrapping = TextWrapping.Wrap } } };
        if (!string.IsNullOrWhiteSpace(more)) text.Children.Add(new TextBlock { Style = (Style)FindResource("Why"), Text = more });
        return text;
    }

    private void Add(MacroDefinition routine)
    {
        if (Lines.Children.Count > 0) Lines.Children.Add(new System.Windows.Shapes.Rectangle { Style = (Style)FindResource("Between") });
        var name = MacroStore.Phrases(routine)[0];
        var remove = new Button { Style = (Style)FindResource("Side"), Content = "Remove" };
        AutomationProperties.SetName(remove, $"Remove {name}");
        var text = Text($"“{name}”", routine.Description);
        Lines.Children.Add(new DockPanel { Style = (Style)FindResource("Row"), Children = { remove, text } });

        var gone = false;
        remove.Click += (_, _) =>
        {
            try { if (gone) _store.Restore(routine); else _store.Delete(routine.Name); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return; /* Still there, and so is the button. */ }
            gone = !gone;
            remove.Content = gone ? "Undo" : "Remove";
            text.Opacity = gone ? 0.45 : 1;
        };
    }
}
