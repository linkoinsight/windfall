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

// Two windows cannot be built by two threads at the same time.
[Collection("RealWindow")]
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
        Assert.StartsWith($"Delete “{expectedLabel}”", en.Text, StringComparison.Ordinal);
        Assert.StartsWith($"Ta bort ”{expectedLabel}”", sv.Text, StringComparison.Ordinal);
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

        // A whole page or window is not what goes, though it is what has the keyboard.
        foreach (var whole in new[] { "Pane", "Window", "Document" })
        {
            Assert.Equal("Delete removes whatever is selected.", engine.Evaluate(step, null, ExplorerWindow, SafetyMode.TieredLive, new WindfallConfig(),
                new ActionContext(Focused: FocusedListItem with { ControlType = whole, AutomationId = "RootWebArea" })).Reason);
            Assert.Equal("Delete removes what is selected: “3 items”.", engine.Evaluate(step, null, ExplorerWindow, SafetyMode.TieredLive, new WindfallConfig(),
                new ActionContext(Focused: FocusedListItem with { ControlType = whole, AutomationId = "RootWebArea" }, SelectedCount: 3)).Reason);
        }
    }

    [Theory]
    [InlineData("mspaint", "Namnlös - Paint", true)]
    [InlineData("EXCEL", "Budget.xlsx  -  Excel", true)]
    [InlineData("soffice.bin", "Untitled 1 — LibreOffice Calc", true)]
    [InlineData("soffice.bin", "Customers — LibreOffice Base", false)]
    [InlineData("EXCEL", "Spara som", false)]
    [InlineData("chrome", "How to draw - Paint", false)]
    [InlineData("explorer", "Pictures - Paint", false)]
    public void DeleteKey_InADocument_IsNotAskedAbout_SinceUndoBringsItBack(string process, string title, bool goesOn)
    {
        var cell = FocusedListItem with { ControlType = "DataItem", Name = "B7" };
        var window = ExplorerWindow with { ProcessName = process, Title = title };
        var decision = new RiskPolicyEngine().Evaluate(new ActionStep(ActionKind.KeyCombo, Keys: "Delete"), null, window, SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(Focused: cell));
        Assert.Equal(goesOn, decision.AllowedWithoutConfirm);
        // A query in the pane beside a workbook does not come back.
        var beside = new RiskPolicyEngine().Evaluate(new ActionStep(ActionKind.KeyCombo, Keys: "Delete"), null, window, SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(Focused: FocusedListItem));
        Assert.True(beside.RequiresConfirmation);
    }

    [Fact]
    public void WhatAssistantsAreTold_HoldsNoRecipesForSingleTasks()
    {
        // 0.7.1 told them about the length of the Run box and how to count in a text, after two tasks of a test had gone wrong. What goes wrong is to be told by the outcome when it happens.
        var told = AssistantPrompt.Rules + AssistantPrompt.InDocuments + AssistantPrompt.WithServices + AssistantPrompt.WorkRulesForOneThatIsWoken + AssistantPrompt.NothingIsRunning + McpStdioServer.Instructions + McpStdioServer.BuildToolSchemas().ToJsonString();
        foreach (var recipe in new[] { "259", "eyeball", "Run box", "PowerShell" }) Assert.DoesNotContain(recipe, told, StringComparison.OrdinalIgnoreCase);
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
