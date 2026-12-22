using System.Text.Json.Nodes;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Mcp;
using Xunit;

namespace Windfall.Tests;

public sealed class V071ImprovementsTests
{
    private static readonly WindowInfo ExplorerWindow = new(
        Handle: 1001,
        Title: "Downloads – File Explorer",
        ProcessName: "explorer",
        ProcessId: 1234,
        Bounds: new ScreenRect(0, 0, 1200, 800),
        IsForeground: true,
        IsMinimized: false,
        IsElevated: false,
        IsPrivacyExcluded: false);

    private static readonly UiElementNode FocusedListItem = new(
        Id: 1,
        ControlType: "ListItem",
        Name: "Tom2",
        AutomationId: null,
        Value: null,
        Bounds: new ScreenRect(10, 10, 100, 24),
        IsEnabled: true,
        IsKeyboardFocusable: true,
        IsPassword: false,
        IsOffscreen: false,
        Depth: 1,
        ParentId: null);

    [Theory]
    [InlineData(new[] { "Tom1", "Tom2" }, 2, "Tom1, Tom2 (2)")]
    [InlineData(new[] { "Draft", "Draft" }, 2, "Draft, Draft (2)")]
    [InlineData(new[] { "A", "B", "C" }, 3, "A, B, C (3)")]
    [InlineData(new[] { "A", "B", "C" }, 5, "A, B, +3 (5)")]
    [InlineData(new[] { "Tom1" }, 4, "Tom1, +3 (4)")]
    [InlineData(new string[0], 3, "Tom2, +2 (3)")]
    [InlineData(new[] { "Only" }, 1, "Only")]
    public void DeleteKey_FormatsMultipleSelectedItems_InEnglishAndSwedish(string[] names, int count, string expectedLabel)
    {
        var engine = new RiskPolicyEngine();
        var step = new ActionStep(ActionKind.KeyCombo, Keys: "Delete");
        var ctx = new ActionContext(Focused: FocusedListItem, SelectedNames: names, SelectedCount: count);

        var decision = engine.Evaluate(step, null, ExplorerWindow, SafetyMode.TieredLive, new WindfallConfig(), ctx);

        Assert.Equal(RiskTier.Destructive, decision.Tier);
        Assert.Equal($"Delete removes what is selected: “{expectedLabel}”.", decision.Reason);

        var en = PlainWords.Ask(step, null, ExplorerWindow, decision, "en");
        var sv = PlainWords.Ask(step, null, ExplorerWindow, decision, "sv");
        Assert.Contains(expectedLabel, en.Why, StringComparison.Ordinal);
        Assert.Contains(expectedLabel, sv.Why, StringComparison.Ordinal);
        Assert.Equal(QuestionWords.Format(QuestionWords.For("sv").Why["deleteNamed"], expectedLabel), sv.Why);
    }

    [Fact]
    public void DeleteKey_FallsBackToFocusedNameOrGeneric_WhenNoSelectionList()
    {
        var engine = new RiskPolicyEngine();
        var step = new ActionStep(ActionKind.KeyCombo, Keys: "Delete");

        var withFocus = engine.Evaluate(step, null, ExplorerWindow, SafetyMode.TieredLive, new WindfallConfig(),
            new ActionContext(Focused: FocusedListItem));
        Assert.Equal("Delete removes what is selected: “Tom2”.", withFocus.Reason);

        var withoutFocus = engine.Evaluate(step, null, ExplorerWindow, SafetyMode.TieredLive, new WindfallConfig(),
            new ActionContext(Focused: null));
        Assert.Equal("Delete removes whatever is selected.", withoutFocus.Reason);
    }

    [Fact]
    public void AssistantPromptAndMcpSchema_IncludeRunBoxLimitAndCompletionCheck()
    {
        Assert.Contains("259", AssistantPrompt.Rules, StringComparison.Ordinal);
        Assert.Contains("Win+R", AssistantPrompt.Rules, StringComparison.Ordinal);
        Assert.Contains("every part", AssistantPrompt.Rules, StringComparison.OrdinalIgnoreCase);
        Assert.Contains("eyeball-count", AssistantPrompt.Rules, StringComparison.OrdinalIgnoreCase);

        var tools = McpStdioServer.BuildToolSchemas();
        var batch = tools.Select(n => n!.AsObject())
            .Single(o => o["name"]?.GetValue<string>() == "desktop_act_batch");
        var desc = batch["description"]!.GetValue<string>();
        Assert.Contains("259", desc, StringComparison.Ordinal);
        Assert.Contains("every part", desc, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public void CapsuleWindow_FullLive_SwitchesAccentAndBorderToRed_InLightAndDark()
    {
        Exception? failure = null;
        var thread = new Thread(() =>
        {
            var prevDark = Look.IsDark;
            try
            {
                foreach (var dark in new[] { false, true })
                {
                    Look.IsDark = dark;
                    var capsule = new CapsuleWindow();
                    var mark = (LeafMark)capsule.FindName("Mark")!;
                    var surface = (Border)capsule.FindName("Surface")!;

                    Assert.False(capsule.IsFullLive);
                    var leafBrush = (SolidColorBrush)capsule.Resources["Leaf"]!;
                    var fullLiveBrush = (SolidColorBrush)capsule.Resources["FullLive"]!;
                    var softBrush = (SolidColorBrush)capsule.Resources["Soft"]!;
                    var edgeBrush = capsule.Resources["Edge"];
                    var fullLiveEdgeBrush = capsule.Resources["FullLiveEdge"];

                    Assert.NotEqual(leafBrush.Color, fullLiveBrush.Color);
                    capsule.Say(Face.Listening);

                    var (blade, bars, ring, check) = FindMarkParts(mark);
                    Assert.All(bars, b => Assert.Equal(leafBrush.Color, ((SolidColorBrush)b.Fill).Color));
                    Assert.Equal(leafBrush.Color, ((SolidColorBrush)blade.Fill).Color);
                    Assert.Same(edgeBrush, surface.BorderBrush);

                    capsule.IsFullLive = true;
                    Assert.All(bars, b => Assert.Equal(fullLiveBrush.Color, ((SolidColorBrush)b.Fill).Color));
                    Assert.Equal(fullLiveBrush.Color, ((SolidColorBrush)blade.Fill).Color);
                    Assert.Same(fullLiveEdgeBrush, surface.BorderBrush);

                    capsule.Say(Face.Working, "Working");
                    Assert.Equal(fullLiveBrush.Color, ((SolidColorBrush)ring.Stroke).Color);

                    capsule.Say(Face.Notice, "Heads up");
                    Assert.Equal(softBrush.Color, ((SolidColorBrush)blade.Fill).Color);

                    capsule.Say(Face.Done, "Done");
                    Assert.Equal(leafBrush.Color, ((SolidColorBrush)check.Stroke).Color);

                    capsule.IsFullLive = false;
                    capsule.Say(Face.Listening);
                    Assert.All(bars, b => Assert.Equal(leafBrush.Color, ((SolidColorBrush)b.Fill).Color));
                    Assert.Equal(leafBrush.Color, ((SolidColorBrush)blade.Fill).Color);
                    Assert.Same(edgeBrush, surface.BorderBrush);
                }
            }
            catch (Exception ex)
            {
                failure = ex;
            }
            finally
            {
                Look.IsDark = prevDark;
            }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        thread.Join();

        Assert.Null(failure);
    }

    private static (System.Windows.Shapes.Path Blade, System.Windows.Shapes.Rectangle[] Bars, System.Windows.Shapes.Path Ring, System.Windows.Shapes.Path Check) FindMarkParts(LeafMark mark)
    {
        var grid = (Grid)mark.Child;
        var grids = grid.Children.OfType<Grid>().ToArray();
        var blade = grids[0].Children.OfType<System.Windows.Shapes.Path>().First();
        var bars = grids[1].Children.OfType<System.Windows.Shapes.Rectangle>().ToArray();
        var paths = grid.Children.OfType<System.Windows.Shapes.Path>().ToArray();
        return (blade, bars, paths[1], paths[2]);
    }
}
