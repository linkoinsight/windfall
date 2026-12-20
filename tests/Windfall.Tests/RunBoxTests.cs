using Windfall.Core.Formatting;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Input;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>The box that Win+R opens. Opening it is nothing to ask about; what starts from it is, with the words of the command.</summary>
public class RunBoxTests
{
    private static readonly RiskPolicyEngine Engine = new();
    private static readonly WindowInfo Box = new(7, "Kör", "explorer", 1, new ScreenRect(0, 0, 500, 300), true, false, false, false);
    private static readonly UiElementNode Field = Node("Edit", "Öppna:", "1001"), Ok = Node("Button", "OK", "1"), Cancel = Node("Button", "Avbryt", "2"), Browse = Node("Button", "Bläddra...", "12288");

    private static UiElementNode Node(string type, string name, string id) => new(1, type, name, id, null, new ScreenRect(10, 10, 80, 30), true, true, false, false, 0, null);

    private static RiskDecision Judge(ActionStep step, UiElementNode? target, string? written, UiElementNode? focused = null) =>
        Engine.Evaluate(step, target, Box, SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(Focused: focused ?? Field, RunBox: new RunBoxText(written)));

    private static RiskDecision Enter(string? written, UiElementNode? focused = null) => Judge(new ActionStep(ActionKind.KeyCombo, Keys: "Enter"), null, written, focused: focused);

    [Fact]
    public void OpeningTheBox_IsNotAskedAbout() =>
        Assert.False(Engine.Evaluate(new ActionStep(ActionKind.KeyCombo, Keys: "Win+R"), null, Box, SafetyMode.TieredLive, new WindfallConfig()).RequiresConfirmation);

    [Theory]
    [InlineData("notepad", false)]
    [InlineData("calc.exe", false)]
    [InlineData("shell:desktop", false)]
    [InlineData("shell:startup", false)]
    [InlineData("explorer shell:My Pictures", false)]
    [InlineData("ms-settings:dateandtime", false)]
    [InlineData(@"C:\Windows", false)]
    [InlineData("%WINDIR%", false)]
    [InlineData(@"""%ProgramFiles%""", false)]
    [InlineData("https://example.com", false)]
    [InlineData(@"explorer C:\Windows", false)]
    [InlineData(@"explorer.exe ""%WINDIR%\System32""", false)]
    [InlineData(@"notepad ""%WINDIR%\win.ini""", false)]
    [InlineData(@"notepad \\server\share\a.txt", true)]
    [InlineData(@"explorer C:\Windows\regedit.exe", true)]
    [InlineData("//server/share/a.txt", true)]
    [InlineData(@"/\server\share", true)]
    [InlineData("ms-settings:windowsupdate-action", true)]
    [InlineData("ms-settings:wifi?x=1", true)]
    [InlineData("setup.exe", true)]
    [InlineData("systemreset", true)]
    [InlineData("a-name-nobody-has", true)]
    [InlineData("powershell", true)]
    [InlineData("cmd", true)]
    [InlineData("regedit", true)]
    [InlineData("logoff", true)]
    [InlineData("shutdown", true)]
    [InlineData("cmd /c del a.txt", true)]
    [InlineData("powershell -NoExit -Command \"ls\"", true)]
    [InlineData("notepad & calc", true)]
    [InlineData(@"\\server\share", true)]
    [InlineData(@"C:\Users\x\Downloads\setup.exe", true)]
    [InlineData(@"C:\finns inte alls", true)]
    [InlineData("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", true)]
    [InlineData("shell:::{ED7BA470-8E54-465E-825C-99712043E01C}", true)]
    [InlineData("vscode://file/C:/x", true)]
    public void WhatStarts_IsAskedAboutUnlessItOnlyShowsSomething(string command, bool asks)
    {
        Assert.Equal(asks, Enter(command).RequiresConfirmation);
        Assert.Equal(asks, Judge(new ActionStep(ActionKind.ClickId, TargetName: "OK"), Ok, command).RequiresConfirmation);
        Assert.Equal(asks, Judge(new ActionStep(ActionKind.TypeText, Text: command + "\n"), null, "").RequiresConfirmation);
    }

    [Fact]
    public void TheQuestion_HoldsTheCommandItself()
    {
        var step = new ActionStep(ActionKind.KeyCombo, Keys: "Enter");
        var decision = Enter("powershell -Command \"Move-Item a b\"");
        var question = PlainWords.Ask(step, null, Box, decision);
        Assert.Equal(("Run this command?", "Run it", "powershell -Command \"Move-Item a b\""), (question.Text, question.Yes, question.Code));
        Assert.Equal(RiskTier.Destructive, Enter("powershell rm -r -fo C:\\x; Remove-Item C:\\x -Recurse").Tier);
    }

    [Fact]
    public void WhatCannotBeRead_IsAskedAbout()
    {
        Assert.True(Enter(null).RequiresConfirmation);
        Assert.Contains("could not be read", Enter(null).Reason);
    }

    [Fact]
    public void WhatIsWritten_TakesThePlaceOfWhatWasThere()
    {
        var typing = new ActionStep(ActionKind.TypeText, Text: "notepad\n");
        Assert.False(Judge(typing, null, "cmd /c del a.txt").RequiresConfirmation);
        Assert.False(Judge(typing with { Kind = ActionKind.SetValueOrType }, Field, null).RequiresConfirmation);
        Assert.True(Judge(typing with { Text = "cmd /c del a.txt\n" }, null, "notepad").RequiresConfirmation);
    }

    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("\nfoo")]
    public void ALineBreakAlone_StartsWhatIsThere(string text) =>
        Assert.True(Judge(new ActionStep(ActionKind.TypeText, Text: text), null, "cmd /c del a.txt").RequiresConfirmation);

    [Theory]
    [InlineData(true, "Example – Edge")]
    [InlineData(false, "Translate this page?")]
    public void AProgramIsTheWindowBehindItsBubble_ButNotBehindAQuestion(bool isEnabled, string meant)
    {
        WindowInfo[] windows = [Box with { Handle = 7, Title = "Translate this page?", ProcessName = "msedge" }, Box with { Handle = 5, Title = "Example – Edge", ProcessName = "msedge" }, Box with { Handle = 9, Title = "Letter", ProcessName = "notepad" }];
        Assert.Equal(meant, WindowEnumerator.OfProgram(windows, w => w.ProcessName == "msedge", w => w == 7 ? 5 : 0, _ => isEnabled)?.Title);
        Assert.Null(WindowEnumerator.OfProgram(windows, w => w.ProcessName == "winword", _ => 0, _ => true));
        // Owned by the window of another program, it is still the one that was asked for.
        Assert.Equal("Translate this page?", WindowEnumerator.OfProgram(windows, w => w.ProcessName == "msedge", w => w == 7 ? 9 : 0, _ => true)?.Title);
    }

    [Fact]
    public void AWindowThatIsNotShownYet_IsWaitedFor()
    {
        var looks = 0;
        Assert.Equal(Box, InputExecutor.WaitForFront(() => ++looks < 4 ? null : Box, 5000));
        Assert.Null(InputExecutor.WaitForFront(() => null, 60));
    }

    [Theory]
    [InlineData("Win+R", true)]
    [InlineData("Windows", true)]
    [InlineData("Alt+Tab", true)]
    [InlineData("Enter", false)]
    [InlineData("Ctrl+V", false)]
    [InlineData("Alt+F4", false)]
    [InlineData("Win+Enter", false)]
    [InlineData("Win+V", false)]
    [InlineData("Win+H", false)]
    [InlineData("Win+.", false)]
    [InlineData("Shift+Win+Delete", false)]
    public void WithoutAWindowInFront_OnlyTheKeysOfWindowsItselfArePressed(string keys, bool isForWindows) => Assert.Equal(isForWindows, RiskPolicyEngine.IsForWindows(keys));

    [Theory]
    [InlineData("Enter+A", false)]
    [InlineData("Space+Right", false)]
    [InlineData("Ctrl+V+A", false)]
    [InlineData("Ctrl+Shift+Enter", true)]
    [InlineData("Ctrl++", true)]
    [InlineData("Win", true)]
    [InlineData("Ctrl+Alt", true)]
    public void OneKeyIsPressedAtATime(string keys, bool isOne) => Assert.Equal(isOne, RiskPolicyEngine.IsOneKey(keys));

    [Theory]
    [InlineData("Shift+Enter")]
    [InlineData("Alt+Enter")]
    [InlineData("Ctrl+Shift+Return")]
    [InlineData("Spacebar")]
    [InlineData("Shift+Space")]
    public void EnterWithAnotherKey_StartsItToo(string keys) =>
        Assert.True(Judge(new ActionStep(ActionKind.KeyCombo, Keys: keys), null, "cmd /c del a.txt", focused: Ok).RequiresConfirmation);

    [Fact]
    public void WritingWithoutEnter_OrLeaving_StartsNothing()
    {
        Assert.False(Judge(new ActionStep(ActionKind.TypeText, Text: "powershell -Command \"Remove-Item x -Recurse\""), null, "").RequiresConfirmation);
        Assert.False(Judge(new ActionStep(ActionKind.ClickId, TargetName: "Avbryt"), Cancel, "cmd").RequiresConfirmation);
        Assert.False(Judge(new ActionStep(ActionKind.ClickId, TargetName: "Bläddra..."), Browse, "cmd").RequiresConfirmation);
        Assert.False(Enter("cmd", focused: Cancel).RequiresConfirmation);
        Assert.False(Judge(new ActionStep(ActionKind.KeyCombo, Keys: "Escape"), null, "cmd").RequiresConfirmation);
        Assert.False(Judge(new ActionStep(ActionKind.ClickId, TargetName: "Öppna:"), Field, "cmd").RequiresConfirmation);
        Assert.True(Judge(new ActionStep(ActionKind.KeyCombo, Keys: "Space"), null, "cmd", focused: Ok).RequiresConfirmation);
    }

    [Theory]
    [InlineData("hej\n", true)]
    [InlineData("hej\r\n", true)]
    [InlineData("hej\n  ", true)]
    [InlineData("hej\ndå", false)]
    [InlineData("\n", false)]
    [InlineData("hej", false)]
    public void ABreakAtTheEnd_IsTheEnterKey(string text, bool enter) => Assert.Equal(enter, RiskPolicyEngine.EndsWithEnter(text));

    [Fact]
    public void ABreakAtTheEnd_IsJudgedAsEnter()
    {
        var chat = new WindowInfo(8, "Anna", "slack", 2, new ScreenRect(0, 0, 900, 700), true, false, false, false);
        RiskDecision Type(string text, WindowInfo window, string field = "Meddelande till Anna") => Engine.Evaluate(new ActionStep(ActionKind.TypeText, Text: text), null, window, SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(Focused: Node("Edit", field, "m")));
        Assert.True(Type("Hej Anna!\n", chat).RequiresConfirmation);
        Assert.False(Type("Hej Anna!", chat).RequiresConfirmation);
        Assert.False(Type("Hej\nAnna", chat).RequiresConfirmation);
        Assert.False(Type("Rad ett\n", chat with { ProcessName = "notepad", Title = "Anteckningar" }, "Textredigerare").RequiresConfirmation);
    }

    [Theory]
    [InlineData("brev.txt", "explorer", true)]
    [InlineData("brev.txt\n", "Explorer", true)]
    [InlineData("brev", "explorer", false)]
    [InlineData(@"C:\x\brev.txt", "explorer", false)]
    [InlineData("*.png", "explorer", false)]
    [InlineData("brev.txt", "notepad", false)]
    public void ANewNameWithAnEnding_MayGiveTheFileTwo(string name, string program, bool says) => Assert.Equal(says, InputExecutor.TwiceEnded(name, program) is not null);

    [Theory]
    [InlineData("note.txt", "letter", "letter.txt", "note")]
    [InlineData("note.TXT", "letter", "letter.txt", "note")]
    [InlineData("2026.12.txt", "letter", "letter.txt", "2026.12")]
    // It has two endings since before, and is to have one.
    [InlineData("letter.txt", "letter.txt", "letter.txt.txt", "letter")]
    // The whole name is shown.
    [InlineData("note.txt", "letter.txt", "letter.txt", null)]
    [InlineData("2027", "Budget.2026", "Budget.2026", null)]
    // Another ending than the file has. Windows keeps the one it has, and that is told.
    [InlineData("photo.jpg", "photo", "photo.png", "photo.jpg")]
    [InlineData("note", "letter", "letter.txt", "note")]
    [InlineData(".txt", "letter", "letter.txt", ".txt")]
    public void ANewName_IsWrittenWithoutTheEndingThatIsHidden(string meant, string shown, string file, string? written) =>
        Assert.Equal(written, Windfall.Native.Uia.NameBox.HiddenEnding(shown, @"C:\Documents\" + file) is { } ending ? Windfall.Native.Uia.NameBox.Without(meant, ending) : null);

    [Theory]
    [InlineData("letter", "letter.txt", true)]
    [InlineData("letter.txt", "letter.txt", true)]
    [InlineData("letter.txt", "letter.txt.txt", true)]
    [InlineData("lett", "letter.txt", false)]
    public void AFileOnTheDesktop_IsKnownWithItsEndingOrWithout(string shown, string file, bool known) =>
        Assert.Equal(known, Windfall.Native.Uia.NameBox.IsShownAs(shown, @"C:\Desktop\" + file));

    [Fact]
    public void ClosingAWindow_IsAsTheCrossInItsCorner()
    {
        RiskDecision Close(string process, string title) => Engine.Evaluate(new ActionStep(ActionKind.KeyCombo, Keys: "F4 + Alt"), null, Box with { ProcessName = process, Title = title }, SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(Focused: Node("List", "x", "x")));
        Assert.False(Close("explorer", "Dokument – Utforskaren").RequiresConfirmation);
        Assert.False(Close("notepad", "Anteckningar").RequiresConfirmation);
        Assert.Contains("turns the computer off", Close("explorer", "Program Manager").Reason);
        Assert.True(Close("windowsterminal", "npm run build").RequiresConfirmation);
    }

    [Fact]
    public void ASwitchCalledSend_SendsNothing()
    {
        RiskDecision Press(string name, UiaCapabilities can) => Engine.Evaluate(new ActionStep(ActionKind.ClickId, TargetName: name), Node("Button", name, "") with { Capabilities = can }, Box with { ProcessName = "msedge", Title = "Inställningar" }, SafetyMode.TieredLive, new WindfallConfig());
        Assert.False(Press("Skicka Do Not Track-begäran", UiaCapabilities.Toggle).RequiresConfirmation);
        Assert.True(Press("Skicka Do Not Track-begäran", UiaCapabilities.Invoke).RequiresConfirmation);
        Assert.True(Press("Publicera", UiaCapabilities.Toggle).RequiresConfirmation);
        Assert.True(Press("Radera konto", UiaCapabilities.Toggle).RequiresConfirmation);
        // The item in a menu that only opens the next menu.
        Assert.False(Engine.Evaluate(new ActionStep(ActionKind.ClickXy, X: 5, Y: 5, TargetName: "Skicka till"), Node("MenuItem", "Skicka till", "") with { Capabilities = UiaCapabilities.ExpandCollapse }, Box, SafetyMode.TieredLive, new WindfallConfig()).RequiresConfirmation);
    }
}
