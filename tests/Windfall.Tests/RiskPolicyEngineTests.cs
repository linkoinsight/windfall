using System.IO;
using Windfall.Core.Formatting;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Xunit;

namespace Windfall.Tests;

public sealed class RiskPolicyEngineTests
{
    private readonly RiskPolicyEngine _engine = new();
    private readonly WindfallConfig _config = new();

    private static WindowInfo NormalWindow(string title = "Notepad", string proc = "notepad", bool elevated = false, bool excluded = false) =>
        new(100, title, proc, 42, new ScreenRect(0, 0, 800, 600), true, false, elevated, excluded);

    private static UiElementNode Element(string type, string name, bool isPassword = false, string? aid = null, string? val = null) =>
        new(1, type, name, aid, val, new ScreenRect(10, 10, 120, 30), true, true, isPassword, false, 1, null);

    [Theory]
    [InlineData(SafetyMode.DryRun)]
    [InlineData(SafetyMode.TieredLive)]
    [InlineData(SafetyMode.FullLive)]
    public void PasswordField_IsAlwaysHardBlocked(SafetyMode mode)
    {
        var el = Element("Edit", "Password", isPassword: true);
        var decision = _engine.Evaluate(new ActionStep(ActionKind.TypeText, ElementId: 1, Text: "secret"), el, NormalWindow(), mode, _config);

        Assert.True(decision.HardBlocked);
        Assert.Equal(RiskTier.Forbidden, decision.Tier);
        Assert.False(decision.AllowedWithoutConfirm);
    }

    [Fact]
    public void ADocumentOfTheirOwn_IsOpenedWithoutAQuestion_AndAProgramIsNot()
    {
        var folder = Directory.CreateTempSubdirectory("windfall page ").FullName;
        try
        {
            RiskDecision For(string address, ActionKind kind = ActionKind.OpenUrl) =>
                _engine.Evaluate(kind == ActionKind.OpenUrl ? new ActionStep(kind, Url: address) : new ActionStep(kind, AppOrTitle: address), null, NormalWindow(), SafetyMode.TieredLive, _config);
            var (page, program) = (Path.Combine(folder, "Winter Birds.html"), Path.Combine(folder, "setup.bat"));
            File.WriteAllText(page, "");
            File.WriteAllText(program, "");
            Assert.True(For(new Uri(page).AbsoluteUri).AllowedWithoutConfirm);
            Assert.True(For(page).AllowedWithoutConfirm);
            Assert.False(For(new Uri(program).AbsoluteUri).AllowedWithoutConfirm);
            Assert.False(For(program).AllowedWithoutConfirm);
            Assert.False(For(page + ".not-there.html").AllowedWithoutConfirm);
            Assert.False(For(@"file://another-computer/share/page.html").AllowedWithoutConfirm);
            Assert.True(For(folder).AllowedWithoutConfirm);
            Assert.True(For(new Uri(folder).AbsoluteUri).AllowedWithoutConfirm);
            Assert.False(For(Path.Combine(folder, "not there")).AllowedWithoutConfirm);
            var disguised = Directory.CreateDirectory(Path.Combine(folder, "Pictures.{21EC2020-3AEA-1069-A2DD-08002B30309D}")).FullName;
            Assert.False(For(disguised).AllowedWithoutConfirm);
            Assert.True(For("shell:RecycleBinFolder").AllowedWithoutConfirm);
            Assert.True(For("shell:RecycleBinFolder", ActionKind.OpenOrFocusApp).AllowedWithoutConfirm);
            Assert.True(For("shell:Libraries").AllowedWithoutConfirm);
            Assert.True(For("shell:Profile", ActionKind.OpenOrFocusApp).AllowedWithoutConfirm);
            Assert.False(For("shell:::{ED7BA470-8E54-465E-825C-99712043E01C}").AllowedWithoutConfirm);
            Assert.False(For(@"shell:Downloads\setup.exe").AllowedWithoutConfirm);
            // What nobody knows is started by somebody who is there, and not by a voice in the room.
            Assert.True(PlainWords.Ask(new ActionStep(ActionKind.LaunchApp, AppOrTitle: program), null, null, For(program, ActionKind.LaunchApp)).IsSerious);
            Assert.False(For(@"C:\Windows\System32\cmd.exe").AllowedWithoutConfirm);
            var asked = PlainWords.Ask(new ActionStep(ActionKind.OpenUrl, Url: new Uri(program).AbsoluteUri), null, null, For(program));
            Assert.Contains("setup.bat", asked.Text);
            Assert.DoesNotContain("file:", asked.Text);
        }
        finally { Directory.Delete(folder, recursive: true); }
    }

    /// <summary>A yes can come from a television. For what runs something, costs money or lets somebody in, somebody has to be at the computer.</summary>
    [Fact]
    public void ToSendSomething_AWordIsEnough_AndForTheRestItTakesAClick()
    {
        var terminal = NormalWindow() with { ProcessName = "WindowsTerminal", Title = "PowerShell" };
        RiskDecision Press(string button, string? asked = null, bool unread = false) => _engine.Evaluate(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 1), Element("Button", button, isPassword: false), NormalWindow(),
            SafetyMode.TieredLive, _config, new ActionContext(NearbyText: asked, NearbyUnknown: unread));
        RiskDecision Do(ActionStep step, WindowInfo window) => _engine.Evaluate(step, null, window, SafetyMode.TieredLive, _config);

        foreach (var said in new[] { Press("Send"), Press("Skicka"), Press("Publish"), Press("Boka"), Press("Install"), Press("OK", "Do you want to publish the page?") })
            Assert.Equal((true, false), (said.RequiresConfirmation, said.TakesClick));
        foreach (var pressed in new[]
        {
            Press("Run anyway"), Press("Kör ändå"), Press("Delete"), Press("Pay now"), Press("OK", unread: true), Press("Grant access"),
            Press("Continue", "Notes wants access to your account. Click Continue to approve."),
            Do(new ActionStep(ActionKind.TypeText, Text: "git push\n"), terminal), Do(new ActionStep(ActionKind.LaunchApp, AppOrTitle: "powershell"), NormalWindow()),
            Do(new ActionStep(ActionKind.OpenUrl, Url: "ms-msdt:/id"), NormalWindow())
        })
            Assert.Equal((true, true), (pressed.RequiresConfirmation, pressed.TakesClick));
    }

    [Fact]
    public void ApiKeyEditControl_IsHardBlockedByHeuristic()
    {
        var el = Element("Edit", "OpenAI API Key", isPassword: false, aid: "txtApiKey");
        var decision = _engine.Evaluate(new ActionStep(ActionKind.TypeText, ElementId: 1, Text: "sk-123"), el, NormalWindow(), SafetyMode.TieredLive, _config);

        Assert.True(decision.HardBlocked);
        Assert.Equal(RiskTier.Forbidden, decision.Tier);
    }

    [Fact]
    public void PrivacyShieldWindow_IsAlwaysHardBlocked()
    {
        var win = NormalWindow(title: "1Password Vault", proc: "1Password", excluded: false);
        var decision = _engine.Evaluate(new ActionStep(ActionKind.ClickXy, X: 100, Y: 100), null, win, SafetyMode.FullLive, _config);

        Assert.True(decision.HardBlocked);
        Assert.Equal(RiskTier.Forbidden, decision.Tier);
    }

    [Theory]
    [InlineData("TV", false)]
    [InlineData("JennieNet", false)]
    [InlineData("Betala nu", true)]
    [InlineData("Skicka", true)]
    [InlineData("Ta bort", true)]
    public void WhereTheProgramDoesNotSayWhatIsThere_WhatThePictureShowsIsJudged(string seen, bool asks) =>
        Assert.Equal(asks, _engine.Evaluate(new ActionStep(ActionKind.ClickXy, TargetName: seen, X: 100, Y: 100), null, NormalWindow("Snabbinställningar", "ShellHost"), SafetyMode.TieredLive, _config).RequiresConfirmation);

    [Fact]
    public void WhatThePictureShows_CountsBesideWhatTheProgramCallsThePlace()
    {
        var click = new ActionStep(ActionKind.ClickXy, TargetName: "Betala nu", X: 100, Y: 100);
        Assert.True(_engine.Evaluate(click, Element("Custom", "Ritområde"), NormalWindow(), SafetyMode.TieredLive, _config).RequiresConfirmation);
        Assert.False(_engine.Evaluate(click with { TargetName = "Cirkeln" }, Element("Custom", "Ritområde"), NormalWindow(), SafetyMode.TieredLive, _config).RequiresConfirmation);
        // And the other way round.
        Assert.True(_engine.Evaluate(click with { TargetName = "Cirkeln" }, Element("Button", "Betala nu"), NormalWindow(), SafetyMode.TieredLive, _config).RequiresConfirmation);
        // Two that lie at the same place: the more careful answer counts, whichever of them is in front.
        RiskDecision Two(UiElementNode one, UiElementNode other, string? about = null) => _engine.Evaluate(click with { TargetName = "Cirkeln" }, one, NormalWindow(), SafetyMode.TieredLive, _config, new ActionContext(AlsoThere: new AlsoThere(other, about)));
        Assert.True(Two(Element("Button", "Betala nu"), Element("Text", "Om oss")).RequiresConfirmation);
        Assert.True(Two(Element("Button", "Cirkeln"), Element("Button", "Betala nu")).RequiresConfirmation);
        Assert.False(Two(Element("Button", "Cirkeln"), Element("Text", "Om oss")).RequiresConfirmation);
        Assert.True(Two(Element("Button", "Betala nu"), Element("Edit", "Lösenord") with { IsPassword = true }).HardBlocked);
        // The question is about the one it is asked for.
        Assert.Equal("Betala nu", Two(Element("Button", "Cirkeln"), Element("Button", "Betala nu")).About?.Name);
        Assert.Null(Two(Element("Button", "Betala nu"), Element("Text", "Om oss")).About);
        // Each with the question that stands next to it, and the graver of two questions is the one that is asked.
        Assert.True(Two(Element("Button", "Cirkeln"), Element("Button", "OK"), "Ta bort alla filer?").RequiresConfirmation);
        Assert.False(Two(Element("Button", "Cirkeln"), Element("Button", "OK"), "Klart.").RequiresConfirmation);
        Assert.Equal(Two(Element("Button", "Radera allt"), Element("Text", "Om oss")).Tier, Two(Element("Button", "Skicka"), Element("Button", "Radera allt")).Tier);
    }

    [Fact]
    public void TieredLive_AllowsBenignClick_ConfirmsElevatedAndDestructive()
    {
        var benign = _engine.Evaluate(new ActionStep(ActionKind.ClickId, ElementId: 1), Element("Button", "Save Draft"), NormalWindow(), SafetyMode.TieredLive, _config);
        Assert.True(benign.AllowedWithoutConfirm);
        Assert.False(benign.RequiresConfirmation);
        Assert.Equal(RiskTier.Benign, benign.Tier);

        var elevated = _engine.Evaluate(new ActionStep(ActionKind.ClickId, ElementId: 1), Element("Button", "Send Email"), NormalWindow("Outlook", "outlook"), SafetyMode.TieredLive, _config);
        Assert.False(elevated.AllowedWithoutConfirm);
        Assert.True(elevated.RequiresConfirmation);
        Assert.Equal(RiskTier.Elevated, elevated.Tier);

        var destructive = _engine.Evaluate(new ActionStep(ActionKind.ClickId, ElementId: 1), Element("Button", "Delete Permanently"), NormalWindow(), SafetyMode.TieredLive, _config);
        Assert.False(destructive.AllowedWithoutConfirm);
        Assert.True(destructive.RequiresConfirmation);
        Assert.Equal(RiskTier.Destructive, destructive.Tier);
    }

    [Fact]
    public void DangerousShortcut_RequiresConfirmationInTieredAndFullLive()
    {
        var step = new ActionStep(ActionKind.KeyCombo, Keys: "Shift+Delete");
        var d1 = _engine.Evaluate(step, null, NormalWindow(), SafetyMode.TieredLive, _config);
        var d2 = _engine.Evaluate(step, null, NormalWindow(), SafetyMode.FullLive, _config);

        Assert.True(d1.RequiresConfirmation);
        Assert.True(d2.RequiresConfirmation);
        Assert.Equal(RiskTier.Destructive, d1.Tier);
    }

    [Fact]
    public void ProjectProtectedControl_ForcesConfirmation()
    {
        var cfg = _config with { ProtectedControlPatterns = ["Deploy Production"] };
        var el = Element("Button", "Deploy Production");
        var decision = _engine.Evaluate(new ActionStep(ActionKind.ClickId, ElementId: 1), el, NormalWindow(), SafetyMode.TieredLive, cfg);

        Assert.True(decision.RequiresConfirmation);
        Assert.Equal(RiskTier.Destructive, decision.Tier);
    }

    [Fact]
    public void UiTreeFormatter_RedactsPasswordValue()
    {
        var snap = new UiTreeSnapshot(
            1,
            DateTimeOffset.UtcNow,
            NormalWindow("Login"),
            [Element("Edit", "Master Password", isPassword: true, val: "hunter2")],
            1,
            false);

        var text = UiTreeFormatter.ToCompactText(snap);
        Assert.DoesNotContain("hunter2", text);
        Assert.Contains("[REDACTED_PASSWORD]", text);
        Assert.Contains("[PASSWORD:BLOCKED]", text);
    }

    [Fact]
    public void MacroStore_BindsParametersAndDefaults()
    {
        var macro = new MacroDefinition(
            "open-doc",
            "Opens document",
            "global",
            ["open report"],
            [new MacroParameter("filename", "Name", "Q4.xlsx")],
            [new ActionStep(ActionKind.TypeText, Text: "Opening {{filename}}")],
            DateTimeOffset.UtcNow);

        var defaultBound = MacroStore.BindParameters(macro, null);
        Assert.Equal("Opening Q4.xlsx", defaultBound[0].Text);

        var customBound = MacroStore.BindParameters(macro, new Dictionary<string, string> { ["filename"] = "Budget.xlsx" });
        Assert.Equal("Opening Budget.xlsx", customBound[0].Text);
    }
}
