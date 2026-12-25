using System.IO;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Models;
using Xunit;

namespace Windfall.Tests;

/// <summary>What the user is told about what has been done.</summary>
public sealed class ActivityTests
{
    private static Activity? Tell(string kind, string summary, bool well = true, string? detail = null, string program = "", SafetyMode mode = SafetyMode.TieredLive) =>
        Activity.Tell(new AuditEntry(DateTimeOffset.UtcNow, kind, mode.ToString(), "", program, summary, well, detail));

    [Theory]
    [InlineData("voice_tier1_fastpath", "öppna Spotify -> Open Spotify", true, "23ms: ok", ActivityKind.Done, "Opened Spotify", "öppna Spotify", null)]
    [InlineData("voice_tier1_fastpath", "open it -> Open it", false, "23ms: Nothing is called that.", ActivityKind.Failed, "Open it", "open it", "Nothing is called that")]
    [InlineData("assistant_answered", "find a train", true, "2100ms: Antigravity, Quick, acted", ActivityKind.Done, "find a train", null, "Antigravity took care of it")]
    [InlineData("assistant_failed", "find a train", false, "9ms: Sign in first.", ActivityKind.Failed, "find a train", null, "Sign in first")]
    [InlineData("assistant_step_allowed", "execute: echo a: b", true, "the user said yes", ActivityKind.Done, "echo a: b", null, "Claude asked, and you said yes")]
    [InlineData("assistant_step_allowed", "read: a.txt", true, "not asked about in this mode", ActivityKind.Done, "a.txt", null, "Claude did this without asking")]
    [InlineData("assistant_step_denied", "execute: rm x", false, "no yes", ActivityKind.Declined, "rm x", null, "Claude asked, and it was cancelled")]
    [InlineData("action_executed", "Press “Send” in Outlook", true, "Invoked", ActivityKind.Done, "Pressed “Send” in Outlook", null, null)]
    [InlineData("confirmation_denied", "Press “Send” in Outlook", false, null, ActivityKind.Declined, "Press “Send” in Outlook", null, "Cancelled")]
    [InlineData("action_failed", "Press “Save” in Excel", false, "'Save' isn't there. It's gone.", ActivityKind.Failed, "Press “Save” in Excel", null, "“Save” isn't there. It's gone.")]
    public void WhatWasDone_IsToldInWords(string kind, string summary, bool well, string? detail, ActivityKind becomes, string what, string? said, string? more)
    {
        var told = Tell(kind, summary, well, detail, "Claude")!;
        Assert.Equal((becomes, what, said, more), (told.Kind, told.What, told.Said, told.More));
    }

    [Theory]
    [InlineData("voice_tier1_fastpath", "öppna Spotify -> Open Spotify", true, "23ms: x", ActivityKind.Declined, "Would open Spotify", "Nothing was done")]
    [InlineData("voice_tier1_fastpath", "open it -> Open it", false, "23ms: Nothing is called that.", ActivityKind.Failed, "Open it", "Nothing is called that")]
    [InlineData("routine_run", "morning", true, "9ms: x", ActivityKind.Declined, "morning", "Your routine. Nothing was done")]
    [InlineData("assistant_answered", "book a table", true, "2100ms: Claude Code, Quick" + Activity.OnlyTold, ActivityKind.Declined, "book a table", "Claude Code told what it would do. Nothing was done")]
    [InlineData("assistant_answered", "what is 2 + 2", true, "900ms: Claude Code, Quick", ActivityKind.Done, "what is 2 + 2", "Claude Code took care of it")]
    [InlineData("assistant_answered", "show me where to press", true, "900ms: Claude Code, Quick, acted", ActivityKind.Done, "show me where to press", "Claude Code took care of it")]
    public void WhatWasOnlyTold_IsNotToldAsDone(string kind, string summary, bool well, string detail, ActivityKind becomes, string what, string more)
    {
        var told = Tell(kind, summary, well, detail, mode: SafetyMode.DryRun)!;
        Assert.Equal((becomes, what, more), (told.Kind, told.What, told.More));
    }

    [Fact]
    public void WhatIsOfNoInterest_OrCannotBeRead_IsPassedOver()
    {
        Assert.Null(Tell("daemon_started", "Windfall is ready"));
        Assert.Null(Tell("wake_word_triggered", "Hey Windfall"));
        Assert.Empty(Activity.From(["", "not json", "{}", "[1]", "null"]));
    }

    [Fact]
    public void TheNewestIsFirst_AndForgottenIsForgotten()
    {
        var path = Path.Combine(Directory.CreateTempSubdirectory("windfall-activity").FullName, "log.jsonl");
        var log = new AuditLogger(path);
        for (var i = 1; i <= 3; i++) log.Log(new AuditEntry(DateTimeOffset.UtcNow.AddMinutes(i), "assistant_stopped", "", "", "", $"number {i}", true));
        Assert.Equal(["number 3", "number 2"], Activity.From(log.ReadLines(), most: 2).Select(a => a.What));
        log.Forget();
        Assert.Empty(log.ReadLines());
        Directory.Delete(Path.GetDirectoryName(path)!, recursive: true);
    }

    [Fact]
    public void WhatWasTyped_IsNotInTheList()
    {
        var field = new UiElementNode(3, "Edit", "Message", "", null, new ScreenRect(0, 0, 10, 10), true, true, true, false, 1, null);
        Assert.Equal("Type in “Message”", PlainWords.Step(new ActionStep(ActionKind.SetValueOrType, ElementId: 3, Text: "a secret"), field, null));
        Assert.Equal("Open example.com", PlainWords.Step(new ActionStep(ActionKind.OpenUrl, Text: "https://example.com"), null, null));

        var open = new ActionStep(ActionKind.OpenUrl, Text: "https://example.com");
        var press = new ActionStep(ActionKind.ClickSemantic, TargetName: "Sign in");
        Assert.Equal("Open example.com, press “Sign in”, type in “Message”", PlainWords.Steps([open, new(ActionKind.WaitMs), press, new(ActionKind.TypeText, TargetName: "Message", Text: "a secret")]));
        Assert.Equal("Open example.com, press “Sign in”, press “Sign in”, and 2 more", PlainWords.Steps([open, press, press, press, press]));
        Assert.Equal("One step", PlainWords.Steps([new(ActionKind.Scroll)]));
    }

    [Fact]
    public void OnlyAClick_IsCalledAClick()
    {
        var chrome = new WindowInfo(5, "Plan - Google Chrome", "chrome", 42, new ScreenRect(0, 0, 800, 600), true, false, false, false);
        string Told(ActionStep step) => PlainWords.Done(PlainWords.Step(step, null, chrome));
        Assert.Equal("Waited", Told(new(ActionKind.WaitMs, TimeoutMs: 1500)));
        Assert.Equal("Switched to another window", Told(new(ActionKind.FocusWindow, WindowHandle: 5)));
        Assert.Equal("Moved a window", Told(new(ActionKind.SnapWindow, Snap: WindowSnapPosition.Left)));
        Assert.Equal("Minimized a window", Told(new(ActionKind.SnapWindow, Snap: WindowSnapPosition.Minimize)));
        Assert.Equal("Go ahead", PlainWords.Ask(new ActionStep(ActionKind.FocusWindow, TargetName: "Cancel it"), null, chrome, new RiskDecision(RiskTier.Destructive, false, false, true, "")).Yes);
        Assert.Equal("Scrolled in Google Chrome", Told(new(ActionKind.Scroll, ScrollDelta: -360)));
        Assert.Equal("Pointed at “Menu” in Google Chrome", Told(new(ActionKind.HoverId, TargetName: "Menu")));

        var clicks = new[] { ActionKind.ClickId, ActionKind.InvokeOrClickId, ActionKind.ClickSemantic, ActionKind.ClickXy };
        Assert.All(Enum.GetValues<ActionKind>(), kind => Assert.Equal(clicks.Contains(kind), PlainWords.Step(new ActionStep(kind), null, chrome).StartsWith("Click here", StringComparison.Ordinal)));
    }
}
