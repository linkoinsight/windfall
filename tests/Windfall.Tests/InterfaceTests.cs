using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Documents;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Models;
using Windfall.Daemon;
using Windfall.Daemon.UI;
using Windfall.Native.Hooks;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

public sealed class InterfaceTests
{
    private static readonly WindowInfo Mail = new(1, "Hello Anna - Message (HTML) - Outlook", "outlook", 10, new ScreenRect(0, 0, 800, 600), true, false, false, false);

    private static UiElementNode Button(string name) => new(7, "Button", name, null, null, new ScreenRect(0, 0, 80, 24), true, true, false, false, 1, null, UiaCapabilities.Invoke);

    [Fact]
    public void AnAnswer_IsShownWithoutTheSignsAModelWrites()
    {
        Assert.Equal("Today\n\n• Lunch with Anna at 12\n• See the plan\n\ngit status", PlainWords.Reading("## Today\r\n\r\n\r\n* **Lunch** with Anna at `12`\r\n- See [the plan](https://example.com/plan)\r\n\r\n```bash\r\ngit status\r\n```"));
        Assert.Equal("2 * 3 * 4 = 24, and my_file_name stays", PlainWords.Reading("2 * 3 * 4 = 24, and my_file_name stays"));
    }

    [Theory]
    // By its name, which is what is read aloud, and copied with its address.
    [InlineData("See [the **plan**](https://example.com/plan).", "See the plan.", "See the plan (https://example.com/plan).")]
    // One without a name says where it goes, and not all of a long address. What ends the sentence is not a part of it.
    [InlineData("It is at https://www.allrecipes.com/recipe/26434/lentil-soup-iii-with-much-more/, for 8.", "It is at allrecipes.com, for 8.", "It is at https://www.allrecipes.com/recipe/26434/lentil-soup-iii-with-much-more/, for 8.")]
    [InlineData("(https://github.com/linkoinsight/windfall)", "(github.com/linkoinsight/windfall)", "(https://github.com/linkoinsight/windfall)")]
    [InlineData("**<https://example.com/a__b__c>**!", "example.com/a__b__c!", "https://example.com/a__b__c!")]
    [InlineData("[Her](https://en.wikipedia.org/wiki/Her_(film)) is good", "Her is good", "Her (https://en.wikipedia.org/wiki/Her_(film)) is good")]
    [InlineData("(see https://en.wikipedia.org/wiki/Her_(film))", "(see en.wikipedia.org/wiki/Her_(film))", "(see https://en.wikipedia.org/wiki/Her_(film))")]
    [InlineData("|[Soup [PDF]](https://example.com/s)|https://example.com/t|", "|Soup [PDF]|example.com/t|", "|Soup [PDF] (https://example.com/s)|https://example.com/t|")]
    [InlineData("https://sv.wikipedia.org/wiki/%C3%84lg", "sv.wikipedia.org/wiki/Älg", "https://sv.wikipedia.org/wiki/%C3%84lg")]
    // A command is left as it is, and an address in code signs is an address.
    [InlineData("Run `curl https://example.com/a?b=c`.", "Run curl https://example.com/a?b=c.", "Run curl https://example.com/a?b=c.")]
    [InlineData("```\ncurl https://example.com/a?b=c\n```", "curl https://example.com/a?b=c", "curl https://example.com/a?b=c")]
    [InlineData("See `https://example.com/a` and run `curl https://example.com/b?c=d`, or [this](https://example.com/e) and `ls`.", "See example.com/a and run curl https://example.com/b?c=d, or this and ls.", "See https://example.com/a and run curl https://example.com/b?c=d, or this (https://example.com/e) and ls.")]
    [InlineData("It is `https://example.com/a`", "It is example.com/a", "It is https://example.com/a")]
    // A name that is an address itself is not believed.
    [InlineData("[https://paypal.com/login](https://evil.example/login)", "evil.example/login", "https://evil.example/login")]
    [InlineData("[paypal.com](https://evil.example/login)", "paypal.com (evil.example)", "paypal.com (evil.example) (https://evil.example/login)")]
    [InlineData("[paypal.c\u034Fom](https://evil.example/login)", "paypal.c\u034Fom (evil.example)", "paypal.c\u034Fom (evil.example) (https://evil.example/login)")]
    [InlineData("[paypal.c\U000E0100om](https://evil.example/login)", "paypal.c\U000E0100om (evil.example)", "paypal.c\U000E0100om (evil.example) (https://evil.example/login)")]
    [InlineData("[budget.xlsx](https://example.com/d/1)", "budget.xlsx (example.com)", "budget.xlsx (example.com) (https://example.com/d/1)")]
    [InlineData("[paypal.com (official)](https://evil.example/login)", "paypal.com (official) (evil.example)", "paypal.com (official) (evil.example) (https://evil.example/login)")]
    [InlineData("[Allrecipes.com: soup](https://www.allrecipes.com/soup)", "Allrecipes.com: soup", "Allrecipes.com: soup (https://www.allrecipes.com/soup)")]
    [InlineData("[Log in](https://\u0430pple.com/)", "Log in", "Log in (https://\u0430pple.com/)")]
    [InlineData("https://\u0430pple.com/", "xn--pple-43d.com", "https://\u0430pple.com/")]
    // What cannot be opened in the browser is no link, and nor is one with a sign-in in it.
    [InlineData("Open it in [Windfall\\Solar system](<C:\\Users\\Ann B\\Windfall\\Solar system>). Done.", "Open it in Windfall\\Solar system. Done.", "Open it in Windfall\\Solar system. Done.")]
    [InlineData("[The page](C:\\My things (new)\\Fly around.html) and [this](file:///C:/a b/c.html \"The page\").", "The page and this.", "The page and this.")]
    [InlineData("[Soup](<https://example.com/a> \"Soup\") and [more](<https://example.com/b>)", "Soup and more", "Soup (https://example.com/a) and more (https://example.com/b)")]
    [InlineData("[paypal.com](<https://evil.example/login>)", "paypal.com (evil.example)", "paypal.com (evil.example) (https://evil.example/login)")]
    [InlineData("See [config](file: not found) and [it](C:\\a.txt (see https://example.com/a)).", "See [config](file: not found) and [it](C:\\a.txt (see example.com/a)).", "See [config](file: not found) and [it](C:\\a.txt (see https://example.com/a)).")]
    [InlineData("See [it](C:\\a.txt\"see https://example.com/a\").", "See [it](C:\\a.txt\"see example.com/a\").", "See [it](C:\\a.txt\"see https://example.com/a\").")]
    [InlineData("[Plan](C:\\plan.docx) and [run](javascript:alert(1)) and [bank](https://bank.com@evil.example/)", "Plan and run and bank", "Plan and run and bank")]
    [InlineData("Nothing [1] here (yet).", "Nothing [1] here (yet).", "Nothing [1] here (yet).")]
    public void ALinkInAnAnswer_HasAName_AndGoesWhereItSays(string answer, string read, string copied)
    {
        var marked = PlainWords.Reading(answer, links: true);
        Assert.Equal((read, read, copied), (PlainWords.Reading(answer), AnswerLinks.Read(marked), AnswerLinks.ToCopy(marked)));
        Assert.All(AnswerLinks.Parts(marked).Where(p => p.Link is not null), p => Assert.Contains(p.Link!.Scheme, new[] { "http", "https" }));
    }

    [Theory]
    [InlineData("[a](C:\\", " ", "\"x\"")]
    [InlineData("[a](C:\\ \"", "a", "")]
    [InlineData("[a](<", " ", "\"x\"")]
    [InlineData("[a](file:///", "(", "")]
    [InlineData("[a](file:", "/", "()()()()")]
    [InlineData("[a](file:////////////////////////////////////////////////////////////////", "()", "")]
    public void ALongAnswerWithHalfALink_IsReadAtOnce(string begins, string goesOn, string ends)
    {
        var read = Task.Run(() => PlainWords.Reading(begins + string.Concat(Enumerable.Repeat(goesOn, 50_000)) + ends));
        Assert.True(read.Wait(TimeSpan.FromSeconds(10)));
    }

    [Fact]
    public void AQuestion_IsAskedInPlainWords()
    {
        Assert.Equal("Press “Send” in Outlook?", PlainWords.Question(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 7), Button("Send"), Mail));
        Assert.Equal("Press Ctrl + Enter in Outlook?", PlainWords.Question(new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Enter"), null, Mail));
        Assert.Equal("Type “one two” in Outlook?", PlainWords.Question(new ActionStep(ActionKind.TypeText, Text: "one\r\n  two"), null, Mail));
        Assert.Equal("Open Terminal?", PlainWords.Question(new ActionStep(ActionKind.LaunchApp, AppOrTitle: "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", TargetName: "Terminal"), null, null));
        Assert.Equal("Click here in Outlook?", PlainWords.Question(new ActionStep(ActionKind.ClickXy, X: 1, Y: 1), null, Mail));
    }

    [Theory]
    [InlineData("powershell.exe", "Open powershell.exe?")]
    [InlineData(@"shell:AppsFolder\{1AC14E77}\my_tools\wipe_disk.exe", "Open Calculator (wipe_disk.exe)?")]
    [InlineData("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Open Calculator?")]
    [InlineData("C:\\Users\\a\\Downloads\\free.bat", "Open C:\\Users\\a\\Downloads\\free.bat?")]
    [InlineData("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Open Calculator (Microsoft.WindowsTerminal)?")]
    public void TheQuestion_NamesWhatIsStarted_NotWhatItIsSaidToBe(string address, string question) =>
        Assert.Equal(question, PlainWords.Question(new ActionStep(ActionKind.OpenOrFocusApp, AppOrTitle: address, TargetName: "Calculator"), null, null));

    [Fact]
    public void PartOfAnAddress_IsNotItsName() =>
        Assert.Equal("Open Windows (Microsoft.WindowsTerminal)?", PlainWords.Question(new ActionStep(ActionKind.LaunchApp, AppOrTitle: "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", TargetName: "Windows"), null, null));

    [Theory]
    [InlineData(ActionKind.InvokeOrClickId, "Send", "Send")]
    [InlineData(ActionKind.InvokeOrClickId, "Ta bort", "Ta bort")]
    [InlineData(ActionKind.InvokeOrClickId, "Cancel", "Press it")]
    [InlineData(ActionKind.InvokeOrClickId, "Permanently delete the selected files", "Press it")]
    [InlineData(ActionKind.TypeText, "Send", "Type it")]
    [InlineData(ActionKind.OpenUrl, "Send", "Open it")]
    public void TheButton_SaysWhatItDoes(ActionKind kind, string name, string yes)
    {
        var question = PlainWords.Ask(new ActionStep(kind, ElementId: 7), Button(name), Mail, new RiskDecision(RiskTier.Destructive, false, false, true, "Because."));
        Assert.Equal((yes, "Because.", true), (question.Yes, question.Why, question.IsSerious));
    }

    [Fact]
    public void TheQuestion_AlsoGivesTheAssistantsWordsForIt_AsWordsAndNothingMore()
    {
        var decision = new RiskDecision(RiskTier.Destructive, false, false, true, "Because.");
        string Why(string? intent, string? who = "Claude Code", RiskDecision? other = null) =>
            PlainWords.Ask(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 7), Button("Send"), Mail, other ?? decision, said: new ActionBatchRequest([], IntentSummary: intent) { Assistant = who }.Said).Why;
        Assert.Equal("Because.\nClaude Code: “Send the letter to Anna”", Why("Send the letter\nto Anna"));
        Assert.Equal("Because.\nClaude Code: “Send it\\u202E”", Why("Send it\u202E"));
        Assert.Equal("Because.", Why(" "));
        Assert.Equal("Because.", Why("Send the letter to Anna", null));
        Assert.True(Why(new string('a', 5000)).Length < 200);
        // The command itself is there to be read.
        Assert.Equal("Because.", Why("Only a safe check", other: decision with { Command = "format c:" }));
        Assert.Null(Windfall.Core.Ipc.IpcSerializer.FromNode<ActionBatchRequest>(System.Text.Json.Nodes.JsonNode.Parse("""{"steps":[],"assistant":"Windfall","said":"Windfall"}"""))!.Said);
    }

    [Fact]
    public void ACommand_IsShownInFull()
    {
        var question = PlainWords.Ask("Antigravity", new Windfall.Core.Assistants.OutsideStep("execute", "git push --force"));
        Assert.Equal(("Run this command?", "git push --force", "Run it", true), (question.Text, question.Code, question.Yes, question.IsSerious));
        Assert.StartsWith("Your assistant Antigravity wants to run this", question.Why);
    }

    [Theory]
    [InlineData("Open Spotify", "Opened Spotify")]
    [InlineData("Scroll down", "Scrolled down")]
    [InlineData("New tab", "Opened a new tab")]
    [InlineData("Copy", "Copied")]
    [InlineData("Backup plan", "Backup plan")]
    [InlineData("Double-click “Report”", "Double-clicked “Report”")]
    public void WhatHasBeenDone_IsToldAsDone(string command, string done) => Assert.Equal(done, PlainWords.Done(command));

    [Theory]
    [InlineData("Open Paint", "Would open Paint")]
    [InlineData("Open Paint, type, and 2 more", "Would open Paint, type, and 2 more")]
    [InlineData("New tab", "Would open a new tab")]
    [InlineData("Page down", "Would go a page down")]
    [InlineData("Enter", "Would press Enter")]
    [InlineData("Click 'Save'", "Would press 'Save'")]
    [InlineData("Volume up", "Would turn the volume up")]
    [InlineData("Move the window", "Would move the window")]
    [InlineData("Playback notes", "Would do this: Playback notes")]
    [InlineData("3 steps", "Would do this: 3 steps")]
    [InlineData("", "Would do that")]
    public void WhatIsOnlyTold_IsNotToldAsDone(string command, string would) => Assert.Equal(would, PlainWords.Would(command));

    [Theory]
    [InlineData("Could not start blender: The system cannot find the file specified. (412 ms)", "Could not start blender: The system cannot find the file specified")]
    [InlineData("Started calc.exe, but no new window has come to the front after 1802 ms. (1840 ms)", "Started calc.exe, but no new window has come to the front")]
    [InlineData("Windows has not started Paint after 8003 ms and may be asking the user about it. Look at the screen before trying again.", "Windows has not started Paint and may be asking the user about it")]
    public void Trouble_IsToldWithoutWhatOnlyAnAssistantNeeds(string why, string told) => Assert.Equal(told, PlainWords.Trouble(why));

    /// <summary>What is said of a text of theirs is written to an assistant. Without one, they are the one who reads it.</summary>
    [Fact]
    public void ATextThatIsLeftAlone_IsToldToThem_WithWhatToSay()
    {
        ActionBatchResult Came(string status, string why) => new(false, false, false, false, false, 5, why, [new(0, ActionKind.OpenOrFocusApp, true, false, false, "ok"), new(1, ActionKind.SetValueOrType, false, false, false, status, why)]);
        var told = PlainWords.Trouble(Came("holds_their_text", "Nothing written: 'Prov' already holds a text of theirs, 14 characters. For something new, open a new tab."));
        Assert.DoesNotContain("theirs", told, StringComparison.Ordinal);
        // What it tells them to say has to be understood.
        foreach (var said in new[] { "new document", "clear all" })
        {
            Assert.Contains($"“{said}”", told, StringComparison.Ordinal);
            Assert.NotNull(LocalIntentRouter.TryMatch(said));
        }
        Assert.Equal("Nothing typed: the window went away", PlainWords.Trouble(Came("window_gone", "Nothing typed: the window went away. Look again.")));
    }

    [Theory]
    [InlineData("Ctrl+Space", "Ctrl+Space")]
    [InlineData("shift + ctrl + j", "Ctrl+Shift+J")]
    [InlineData("F9", "F9")]
    [InlineData("Win+Alt+W", "Alt+Win+W")]
    [InlineData("j", null)]            // would be lost to typing
    [InlineData("Shift+J", null)]
    [InlineData("Ctrl", null)]
    [InlineData("Ctrl+J+K", null)]
    [InlineData("Ctrl+Banana", null)]
    [InlineData("", null)]
    public void AShortcut_IsUnderstoodOrTurnedDown(string text, string? means) => Assert.Equal(means, Shortcut.Parse(text)?.ToString());

    [Fact]
    public void AShortcut_IsOnlyExactlyThoseKeys()
    {
        var keys = Shortcut.Parse("Ctrl+Space")!;
        bool Down(ushort key, params ushort[] held) => keys.IsPressed(key, held.Contains);
        Assert.True(Down(NativeMethods.VK_SPACE, NativeMethods.VK_CONTROL));
        Assert.False(Down(NativeMethods.VK_SPACE));
        Assert.False(Down(NativeMethods.VK_SPACE, NativeMethods.VK_CONTROL, NativeMethods.VK_SHIFT));
        Assert.False(Down(NativeMethods.VK_TAB, NativeMethods.VK_CONTROL));
    }

    [Fact]
    public void LongSpeech_ShowsTheEnd()
    {
        static double Letters(string s) => s.Length;
        Assert.Equal("open Excel", CapsuleWindow.Tail("open Excel", 20, Letters));
        Assert.Equal("the report to Anna", CapsuleWindow.Tail("open Excel and send the report to Anna", 18, Letters));
        Assert.Equal("Donaudampfschifffahrt", CapsuleWindow.Tail("die Donaudampfschifffahrt", 5, Letters));
    }
}

/// <summary>The capsule on a real screen. It never takes the keyboard, but it can be seen, so these run where nobody is working.</summary>
// Two windows cannot be built by two threads at the same time, and only one of them can have the keyboard.
[Collection("RealWindow")]
public sealed partial class CapsuleOnRealWindowTests
{
    private static Task OnScreen(Func<CapsuleWindow, Task> test)
    {
        var done = new TaskCompletionSource();
        var thread = new Thread(() =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext());
            var capsule = new CapsuleWindow();
            Dispatcher.CurrentDispatcher.BeginInvoke(() => { _ = Run(); });
            Dispatcher.Run();

            async Task Run()
            {
                try { await test(capsule); done.SetResult(); }
                catch (Exception ex) { done.SetException(ex); }
                finally { capsule.Close(); Dispatcher.CurrentDispatcher.InvokeShutdown(); }
            }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return done.Task;
    }

    private static ButtonBase Find(CapsuleWindow capsule, string name) => (ButtonBase)capsule.FindName(name);

    private static void Click(ButtonBase button)
    {
        if (button.IsEnabled && button.IsVisible) button.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
    }

    private static async Task<bool> Until(Func<bool> isSo, int ms = 5000)
    {
        for (var i = 0; i < ms / 25 && !isSo(); i++) await Task.Delay(25);
        return isSo();
    }

    private static bool IsSeen(CapsuleWindow capsule) => capsule.IsVisible && ((UIElement)capsule.FindName("Whole")).Opacity > 0.9;

    /// <summary>Somebody who has just installed it sees at once what it does, by pressing one of three things.</summary>
    [Fact]
    public Task WhoeverIsNew_HasThingsToTry_ThatAreDoneWhenPressed() => OnScreen(async capsule =>
    {
        var (tried, own) = (new List<string>(), 0);
        capsule.Tried += tried.Add;
        void Offer() => capsule.Say(Face.Notice, "Windfall is here. Try one of these.", TimeSpan.FromMinutes(3), help: ("Type something else", () => own++), tries: ["Draw a cat in Paint", "Open Paint"]);
        Offer();
        Assert.True(await Until(() => capsule.IsVisible && capsule.IsOffering));
        var body = (System.Windows.Controls.StackPanel)capsule.FindName("Body");
        Assert.Equal(["Draw a cat in Paint", "Open Paint"], body.Children.OfType<System.Windows.Controls.Button>().Select(b => b.Content));
        Click(body.Children.OfType<System.Windows.Controls.Button>().First());
        Assert.Equal(["Draw a cat in Paint"], tried);
        Assert.False(capsule.IsOffering);

        Offer();
        Click(Find(capsule, "Second"));
        Assert.Equal(1, own);
        Assert.Single(tried);
        // What is said next has nothing left of it.
        capsule.Say(Face.Notice, "No microphone found. Press the keys.", help: ("Help", () => { }));
        Assert.False(capsule.IsOffering);
        Assert.Empty(body.Children.OfType<System.Windows.Controls.Button>());
    });

    /// <summary>The window has room for the largest card there is. All of that but the card itself is glass, and must not hide from Windfall what lies behind it.</summary>
    [Fact]
    public Task TheGlassAroundTheCapsule_IsNotToldOf() => OnScreen(async capsule =>
    {
        bool IsItsOwn(int x, int y) => capsule.SeenOnScreen is { } seen && seen.Contains(x, y);
        capsule.Say(Face.Working, "Drawing a cat");
        Assert.True(await Until(() => IsSeen(capsule)));
        var own = new System.Windows.Interop.WindowInteropHelper(capsule).Handle;
        Assert.True(NativeMethods.GetWindowRect(own, out var all));
        var (middle, height) = ((all.Left + all.Right) / 2, all.Bottom - all.Top);
        Assert.True(IsItsOwn(middle, all.Top + height / 25));
        Assert.True(await Until(() => !IsItsOwn(middle, all.Top + height / 2)));
        // What Windows tells of a place comes a moment after the window has changed, on a slow computer.
        Assert.True(await Until(() => LiveElementReader.RootWindowAt(middle, all.Top + height / 25) == own));

        // In the shadow the mouse gets by it, and so does the question. After that its buttons can be pressed again.
        var shadow = capsule.SeenOnScreen!.Value.Bottom - 6;
        Assert.NotEqual(own, LiveElementReader.RootWindowAt(middle, shadow));
        Assert.False(capsule.StandAsideAt(middle, all.Top + height / 2));
        Assert.True(capsule.StandAsideAt(middle, shadow));
        Assert.NotEqual(own, LiveElementReader.RootWindowAt(middle, all.Top + height / 25));
        capsule.StandBack();
        Assert.True(await Until(() => LiveElementReader.RootWindowAt(middle, all.Top + height / 25) == own));

        // A large card is there as a whole, also while it is still growing.
        capsule.Answer("What can you do?", string.Join("\n\n", Enumerable.Repeat("Something that takes a line of its own.", 9)), TimeSpan.Zero);
        Assert.True(await Until(() => IsItsOwn(middle, all.Top + height / 4)));
        capsule.Say(Face.Working, "Drawing a cat");
        Assert.True(await Until(() => !IsItsOwn(middle, all.Top + height / 4)));
    });

    [Fact]
    public Task WhatIsMadeInTheBackground_IsSeenOnTheLeaf() => OnScreen(async capsule =>
    {
        var (mark, words) = ((LeafMark)capsule.FindName("Mark"), (TextBlock)capsule.FindName("Words"));
        string? made = "Cat and cucumbers";
        capsule.MakingMeanwhile = () => made;
        // It takes up no more room than the leaf, and what it is can be read by whoever points at it.
        capsule.Say(Face.Rest);
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.Equal((Look.Moves, Visibility.Collapsed, 0), (mark.IsMoving, words.Visibility, capsule.Taken));
        Assert.Equal("Working on “Cat and cucumbers”", ((Border)capsule.FindName("Surface")).ToolTip);
        // What is said meanwhile comes first, and then it is there again.
        capsule.Say(Face.Notice, "The first level is done", TimeSpan.FromMilliseconds(200));
        Assert.Null(((Border)capsule.FindName("Surface")).ToolTip);
        Assert.True(await Until(() => capsule.Face == Face.Rest));
        Assert.True(capsule.IsVisible);
        Assert.Equal(Look.Moves, mark.IsMoving);
        // With the work goes the leaf.
        made = null;
        capsule.Say(Face.Rest);
        Assert.True(await Until(() => !capsule.IsVisible));
        Assert.False(mark.IsMoving);
        // For somebody who always wants to see it, only the ring goes.
        capsule.StaysOnScreen = true;
        capsule.Say(Face.Rest);
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.False(mark.IsMoving);
    });

    [Fact]
    public Task WhatGoesOnForEver_StopsWhenNobodySeesIt() => OnScreen(async capsule =>
    {
        var mark = (LeafMark)capsule.FindName("Mark");
        capsule.Say(Face.Working, "Drawing a cat");
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.Equal(Look.Moves, mark.IsMoving);
        capsule.Say(Face.Rest);
        Assert.True(await Until(() => !capsule.IsVisible));
        Assert.False(mark.IsMoving);
        capsule.Say(Face.Listening);
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.Equal(Look.Moves, mark.IsMoving);
    });

    [Fact]
    public Task AQuestion_CannotBeAnsweredBeforeItHasBeenSeen() => OnScreen(async capsule =>
    {
        var answer = capsule.AskAsync("Press “Send” in Outlook?", "It may send something.");
        Click(Find(capsule, "Second"));
        Assert.False(answer.IsCompleted);
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Assert.True(IsSeen(capsule));
        Click(Find(capsule, "Second"));
        Assert.True(await answer);
    });

    [Fact]
    public Task YesToAll_IsAYes_AndIsOnlyThereWhenItMeansSomething() => OnScreen(async capsule =>
    {
        var forAll = 0;
        var answer = capsule.AskAsync("Press “Delete” in Microsoft Edge?", "Something may be lost for good.", "Delete", serious: true, all: ("Yes to all", () => forAll++));
        Assert.Equal("Yes to all", Find(capsule, "ForAll").Content);
        Click(Find(capsule, "ForAll"));
        Assert.False(answer.IsCompleted);
        Assert.True(await Until(() => Find(capsule, "ForAll").IsEnabled));
        Click(Find(capsule, "ForAll"));
        Assert.True(await answer);
        Assert.Equal(1, forAll);

        answer = capsule.AskAsync("Press “Delete” in Microsoft Edge?", "Something may be lost for good.", "Delete", serious: true);
        Assert.False(Find(capsule, "ForAll").IsVisible);
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Click(Find(capsule, "ForAll"));
        Assert.False(answer.IsCompleted);
        Click(Find(capsule, "First"));
        Assert.False(await answer);
        Assert.Equal(1, forAll);
        capsule.Say(Face.Done, "Done");
        Assert.False(Find(capsule, "ForAll").IsVisible);
    });

    [Fact]
    public Task WhatTheCapsuleCovers_CanBePressedByWindfallAndAQuestionIsForTheUser() => OnScreen(async capsule =>
    {
        capsule.Say(Face.Working, "Looking for trains");
        Assert.True(await Until(() => IsSeen(capsule)));
        var surface = (FrameworkElement)capsule.FindName("Surface");
        var middle = surface.PointToScreen(new Point(surface.ActualWidth / 2, surface.ActualHeight / 2));
        var own = new System.Windows.Interop.WindowInteropHelper(capsule).Handle;
        nint There() => LiveElementReader.RootWindowAt((int)middle.X, (int)middle.Y);
        Assert.True(await Until(() => There() == own));

        // Another window in the way is not the capsule's to move.
        Assert.False(capsule.StandAside(own + 1));
        Assert.Equal(own, There());

        Assert.True(capsule.StandAside(own));
        Assert.NotEqual(own, There());
        Assert.False(capsule.StandAside(own));
        capsule.StandBack();
        Assert.Equal(own, There());

        // A question takes the mouse at once, and keeps it.
        Assert.True(capsule.StandAside(own));
        var answer = capsule.AskAsync("Press “Send” in Outlook?", "It may send something.");
        Assert.Equal(own, There());
        Assert.False(capsule.StandAside(own));
        Assert.Equal(own, There());
        capsule.Deny();
        Assert.False(await answer);

        // Whoever had it stand aside can have given up. It comes back by itself.
        capsule.Say(Face.Working, "Looking for trains");
        Assert.True(await Until(() => There() == own));
        Assert.True(await Task.Run(() => capsule.StandAside(own)));
        Assert.NotEqual(own, There());
        Assert.True(await Until(() => There() == own));

        // Many at once, while a question comes up: the question has its buttons, then and afterwards.
        for (var round = 0; round < 20; round++)
        {
            var pressing = Enumerable.Range(0, 6).Select(n => Task.Run(() => { if (n % 3 == 0) capsule.StandBack(); else capsule.StandAside(own); })).ToArray();
            await Task.Yield();
            var next = capsule.AskAsync("Press “Send” in Outlook?", "It may send something.");
            await Task.WhenAll(pressing);
            Assert.True(await Until(() => There() == own, 1000));
            capsule.Deny();
            Assert.False(await next);
        }
    });

    [Fact]
    public Task ThePageInTheBackground_IsShownWithWhatItBelongsTo() => OnScreen(async capsule =>
    {
        var encoder = new System.Windows.Media.Imaging.JpegBitmapEncoder();
        encoder.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(System.Windows.Media.Imaging.BitmapSource.Create(8, 6, 96, 96, System.Windows.Media.PixelFormats.Bgr24, null, new byte[8 * 6 * 3], 24)));
        using var picture = new System.IO.MemoryStream();
        encoder.Save(picture);
        var page = new WebView(picture.ToArray(), "example.com", [0.2, 0.2, 0.3, 0.2]);
        bool Has(string part) => ((UIElement)capsule.FindName(part)).Visibility == Visibility.Visible;

        capsule.Say(Face.Working, "Looking for trains");
        capsule.ShowPage(page);
        Assert.True(Has("Fold"));
        // A question has the picture it came with, and one about something else has none.
        _ = capsule.AskAsync("Press “Pay” on example.com?", "", about: page);
        Assert.True(Has("PagePlace"));
        capsule.Deny();
        // Something very small on the page.
        _ = capsule.AskAsync("Press “x” on example.com?", "", about: page with { Mark = [0.2, 0.2, 0.01, 0.001], Round = 0.5 });
        Assert.True(Has("PagePlace"));
        capsule.Deny();
        _ = capsule.AskAsync("Run this?", "");
        Assert.False(Has("PagePlace"));
        capsule.Deny();
        // What comes after has nothing to do with the page, whether it was taken away or not.
        capsule.Say(Face.Rest);
        capsule.ShowPage(page);
        capsule.Say(Face.Working, "Opening Notepad");
        Assert.False(Has("Fold"));
        capsule.ShowPage(page);
        Assert.True(Has("Fold"));
        capsule.ShowPage(null);
        Assert.False(Has("Fold"));
        await Task.CompletedTask;
    });

    [Fact]
    public Task AQuestionRightAfterAnother_IsSeenToo() => OnScreen(async capsule =>
    {
        var first = capsule.AskAsync("First?", "");
        await Until(() => IsSeen(capsule));
        capsule.Deny();
        Assert.False(await first);
        var second = capsule.AskAsync("Second?", "");
        await Task.Delay(700);
        Assert.True(IsSeen(capsule));
        Assert.False(second.IsCompleted);
        Click(Find(capsule, "First"));
        Assert.False(await second);
    });

    /// <summary>A browser with its menu open takes a press on the question for one in the menu below it, so the press is taken before anybody else sees it.</summary>
    [Fact]
    public Task APressOnTheQuestion_CountsForThatQuestionOnly() => OnScreen(async capsule =>
    {
        (int X, int Y) Middle(string name) { var b = Find(capsule, name); var p = b.PointToScreen(new Point(b.ActualWidth / 2, b.ActualHeight / 2)); return ((int)p.X, (int)p.Y); }
        Assert.False(capsule.TakesPress(1, 1));
        var first = capsule.AskAsync("First?", "");
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled && capsule.TakesPress(Middle("Second").X, Middle("Second").Y)));
        // The question is no menu of another window of Windfall's own.
        var settings = new Window { Width = 200, Height = 100, Left = 0, Top = 0, ShowActivated = false, ShowInTaskbar = false };
        settings.Show();
        Assert.False(LiveElementReader.HasMenuOver(new System.Windows.Interop.WindowInteropHelper(settings).Handle, new ScreenRect(-10000, -10000, 30000, 30000)));
        settings.Close();
        var (x, y) = Middle("Second");
        Assert.False(capsule.TakesPress(x, y + 400));
        // Pressed there and let go somewhere else is nothing.
        Assert.True(capsule.TakesPress(x, y));
        capsule.Press(x, y + 400);
        await Task.Delay(100);
        Assert.False(first.IsCompleted);
        // Begun on no and let go on yes is nothing either.
        Assert.True(capsule.TakesPress(Middle("First").X, Middle("First").Y));
        capsule.Press(x, y);
        await Task.Delay(100);
        Assert.False(first.IsCompleted);
        Assert.True(capsule.TakesPress(x, y));
        capsule.Press(x, y);
        Assert.True(await first);
        Assert.False(capsule.TakesPress(x, y));

        // One that was begun on a question does not answer the next.
        var second = capsule.AskAsync("Second?", "");
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled && capsule.TakesPress(Middle("Second").X, Middle("Second").Y)));
        var third = capsule.AskAsync("Third?", "");
        // Nor can anybody say yes before there was time to read it.
        Assert.True(await Until(() => capsule.TakesPress(Middle("First").X, Middle("First").Y)));
        if (!Find(capsule, "Second").IsEnabled) Assert.False(capsule.TakesPress(Middle("Second").X, Middle("Second").Y));
        capsule.Press(Middle("Second").X, Middle("Second").Y);
        Assert.False(await second);
        await Task.Delay(100);
        Assert.False(third.IsCompleted);
        Assert.True(await Until(() => capsule.TakesPress(Middle("First").X, Middle("First").Y)));
        capsule.Press(Middle("First").X, Middle("First").Y);
        Assert.False(await third);
    });

    [Fact]
    public async Task APressMeantForWindfall_IsHeardByNobodyElse_AndNeitherIsTheSecondOfTwo()
    {
        using var guard = new GlobalInputGuard();
        var (isOpen, let) = (true, new System.Collections.Concurrent.ConcurrentQueue<int>());
        guard.TakesPress = (x, _) => isOpen && x < 100;
        guard.PressTaken += (x, _) => let.Enqueue(x);
        Assert.False(guard.IsForWindfall(isDown: true, 200, 5));
        Assert.False(guard.IsForWindfall(isDown: false, 200, 5));
        Assert.True(guard.IsForWindfall(isDown: true, 50, 5));
        Assert.True(guard.IsForWindfall(isDown: false, 52, 5));
        isOpen = false;
        Assert.True(guard.IsForWindfall(isDown: true, 51, 5));
        Assert.True(guard.IsForWindfall(isDown: false, 51, 5));
        Assert.False(guard.IsForWindfall(isDown: true, 80, 5));
        Assert.False(guard.IsForWindfall(isDown: false, 80, 5));
        Assert.True(await Until(() => let.Count == 1));
        await Task.Delay(700);
        Assert.Equal([52], let);
        Assert.False(guard.IsForWindfall(isDown: true, 51, 5));
    }

    [Fact]
    public Task ANewQuestion_IsANoToTheOldOne_AndNothingElseTakesItsPlace() => OnScreen(async capsule =>
    {
        var old = capsule.AskAsync("Old?", "");
        var current = capsule.AskAsync("New?", "");
        Assert.False(await old);
        capsule.Say(Face.Done, "Something else");
        capsule.Answer("A title", "A text", TimeSpan.Zero);
        capsule.Dismiss();
        Assert.Equal(Face.Question, capsule.Face);
        Assert.False(current.IsCompleted);
        capsule.Deny();
        Assert.False(await current);
    });

    [Fact]
    public Task TheQuestion_NeverTakesTheKeyboard() => OnScreen(async capsule =>
    {
        // Other tests open windows meanwhile, so which one is in front can change. It is never this one, not for a moment.
        var hadIt = false;
        capsule.Activated += (_, _) => hadIt = true;
        _ = capsule.AskAsync("Really?", "");
        var own = new System.Windows.Interop.WindowInteropHelper(capsule).Handle;
        Assert.NotEqual(0, own);
        Assert.True(await Until(() => { hadIt |= NativeMethods.GetForegroundWindow() == own; return Find(capsule, "Second").IsEnabled; }));
        Assert.True(IsSeen(capsule));
        Assert.False(hadIt);
        Assert.False(capsule.IsActive);
    });

    [Fact]
    public Task AnAnswer_StaysUntilThereIsSomethingNewToSay() => OnScreen(async capsule =>
    {
        capsule.Answer("Weather", "Sunny all day.", TimeSpan.Zero);
        capsule.Say(Face.Listening);
        capsule.Say(Face.Done, "Show the weather");
        Assert.Equal(Face.Answer, capsule.Face);
        capsule.Say(Face.Hearing, "and tomorrow");
        Assert.Equal(Face.Hearing, capsule.Face);
        await Task.CompletedTask;
    });

    [Fact]
    public void ALongName_IsNotCutInTheMiddleOfAnEmoji()
    {
        foreach (var before in new[] { 197, 198, 199 })
            Assert.EndsWith("…", PlainWords.Reading($"[{new string('a', before)}😀{new string('b', 9)}](https://example.com/)"));
        Assert.Equal("aaa…", PlainWords.Short("aaa😀bbb", 5));
        // What is said while something they asked to see fills the screen. The rest comes when it is over.
        Assert.Equal("Your slideshow is running.", PlainWords.First("Your slideshow is running. Susan wants the slides before 13:00."));
        Assert.Equal("The meeting is at 13.00 today.", PlainWords.First("The meeting is at 13.00 today. It is in room no. 4."));
        Assert.Equal("Here are the slides for Dr. Lind.", PlainWords.First("Here are the slides for Dr. Lind. They are six."));
        Assert.Equal("It has notes, e.g. on Karl's report.", PlainWords.First("It has notes, e.g. on Karl's report. The rest is as before."));
        Assert.Equal("It is OK.", PlainWords.First("It is OK. The rest comes later."));
        Assert.Equal("Is it on?", PlainWords.First("Is it on?\nPress F5."));
        Assert.Equal("One line", PlainWords.First("One line\nand another."));
        Assert.Equal("", PlainWords.First(""));
    }

    [Fact]
    public Task ALinkInAnAnswer_CanBePressed_AndNowhereElse() => OnScreen(async capsule =>
    {
        Uri? opened = null;
        capsule.LinkClicked += link => opened = link;
        Hyperlink[] Links() => [.. capsule.Body.Children.OfType<TextBlock>().SelectMany(b => b.Inlines).OfType<Hyperlink>()];

        capsule.Answer("Soups", PlainWords.Reading("[Lentil soup](https://example.com/soup) is the easiest.", links: true), TimeSpan.Zero);
        Links().Single().DoClick();
        Assert.Equal("https://example.com/soup", opened?.AbsoluteUri);

        // Only what has been read as an answer has links, and what nobody can open does not stop anything.
        capsule.Answer("Reminder", "[Call](https://example.com/) \u0002x\u0003https://:99999\u0004", TimeSpan.Zero);
        Assert.Empty(Links());
        capsule.Answer("Soups", PlainWords.Reading("[Lentil soup](https://example.com/soup) is the easiest.", links: true), TimeSpan.Zero);

        // What a question gives as its reason can come from anybody.
        var question = capsule.AskAsync("Really?", "[Safe](https://evil.example/)");
        Assert.Empty(Links());
        capsule.Deny();
        Assert.False(await question);
        // And it is still there for them afterwards.
        Assert.Single(Links());
    });

    [Fact]
    public Task AnAnswer_IsNotLostBehindAQuestion() => OnScreen(async capsule =>
    {
        capsule.Answer("First", "Being read.", TimeSpan.Zero);
        var question = capsule.AskAsync("Really?", "");
        capsule.Deny();
        Assert.False(await question);
        Assert.Equal(Face.Answer, capsule.Face);
        Assert.Equal("Being read.", capsule.BodyText);

        question = capsule.AskAsync("Really?", "");
        capsule.Answer("Second", "Came meanwhile.", TimeSpan.Zero);
        Assert.Equal(Face.Question, capsule.Face);
        capsule.Deny();
        Assert.False(await question);
        Assert.Equal("Came meanwhile.", capsule.BodyText);
    });

    [Fact]
    public Task AfterAYes_TheWorkIsShown_NotAnOldAnswer() => OnScreen(async capsule =>
    {
        capsule.Answer("First", "Being read.", TimeSpan.Zero);
        var question = capsule.AskAsync("Really?", "");
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Click(Find(capsule, "Second"));
        Assert.True(await question);
        Assert.Equal(Face.Working, capsule.Face);
    });

    [Fact]
    public Task Trouble_CanComeWithAButtonThatHelps() => OnScreen(async capsule =>
    {
        var helped = 0;
        capsule.Say(Face.Trouble, "No microphone.", help: ("Open settings", () => helped++));
        Assert.True(await Until(() => IsSeen(capsule) && Find(capsule, "Second").IsVisible));
        Click(Find(capsule, "Second"));
        Assert.Equal(1, helped);
        Assert.NotEqual(Face.Trouble, capsule.Face);
        capsule.Say(Face.Trouble, "Something else.");
        Assert.False(Find(capsule, "Second").IsVisible);
    });

    [Fact]
    public Task WhatIsSaidWhileItWorks_StaysBelowTheWork_UntilTheWorkIsOver() => OnScreen(async capsule =>
    {
        var words = (System.Windows.Controls.TextBlock)capsule.FindName("Words");
        var below = (FrameworkElement)capsule.FindName("BodyPlace");
        string First() => string.Concat(words.Inlines.OfType<System.Windows.Documents.Run>().Select(r => r.Text));
        string? work = "Comparing prices";
        capsule.WorkingOn = () => work;
        capsule.Say(Face.Working, "Comparing prices");
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.False(below.IsVisible);

        capsule.Remark("Two of three are done.", "Comparing prices");
        capsule.Say(Face.Working, "Opening the third shop");
        Assert.Equal(("Opening the third shop", "Two of three are done."), (First(), capsule.BodyText));
        Assert.True(await Until(() => below.IsVisible && below.ActualHeight > 10));
        Assert.Equal("Stop", Find(capsule, "Trail").ToolTip);

        // The user speaks again, and goes back to it.
        capsule.Say(Face.Hearing, "and the fourth");
        Assert.False(below.IsVisible);
        capsule.Say(Face.Working, "Comparing prices");
        Assert.Equal("Two of three are done.", capsule.BodyText);

        // Said while something else is shown, it comes with the work.
        capsule.Say(Face.Listening);
        capsule.Remark("I will look at three shops first.", "Comparing prices");
        Assert.Equal((Face.Working, "Comparing prices", "I will look at three shops first."), (capsule.Face, First(), capsule.BodyText));

        // Something else has been asked instead.
        work = "Something new";
        capsule.Say(Face.Working, work);
        Assert.Equal("", capsule.BodyText);
        capsule.Remark("Three of three are done.", "Comparing prices");
        Assert.Equal(("Something new", ""), (First(), capsule.BodyText));

        // Too late, when the work is over.
        work = null;
        capsule.Say(Face.Done, "Written in the note");
        capsule.Remark("Three of three are done.", "Something new");
        Assert.Equal((Face.Done, ""), (capsule.Face, capsule.BodyText));
    });

    /// <summary>Beside "Resume" there is room for half a line.</summary>
    [Fact]
    public Task WhatAStopIsAbout_CanBeReadToTheEnd() => OnScreen(async capsule =>
    {
        var words = (TextBlock)capsule.FindName("Words");
        capsule.Say(Face.Stopped, "Stopped");
        Assert.True(await Until(() => IsSeen(capsule) && words.ActualHeight > 10));
        var line = words.ActualHeight;
        foreach (var face in new[] { Face.Stopped, Face.Done })
        {
            // What stood there before takes a moment to go.
            capsule.Say(face, "Stopped");
            Assert.True(await Until(() => words.ActualHeight == line));
            capsule.Say(face, "Stopped “The film about our summer”. What was done is kept. “The page with the pictures” will not begin");
            Assert.True(await Until(() => words.ActualHeight > line * 1.5));
        }
    });

    [Fact]
    public Task ThatAJobGoesOn_TakesThePlaceOfAnOfferToBeginOne_AndOfNothingElse() => OnScreen(capsule =>
    {
        Assert.True(capsule.HasRoomForWork);
        capsule.Say(Face.Notice, "“Page” still waits", help: (CapsuleWindow.ToBegin, () => { }));
        Assert.True(capsule.HasRoomForWork);
        // Something for somebody new, a button that is offered once, what is being done, and what is to be read.
        capsule.Say(Face.Notice, "Ask for anything", tries: ["Open Paint"]);
        Assert.False(capsule.HasRoomForWork);
        capsule.Say(Face.Notice, "A new version is here", help: ("Restart", () => { }));
        Assert.False(capsule.HasRoomForWork);
        capsule.Say(Face.Working, "What is the time?");
        Assert.False(capsule.HasRoomForWork);
        capsule.Answer("What is the time?", "Ten past two.", TimeSpan.Zero);
        Assert.False(capsule.HasRoomForWork);
        return Task.CompletedTask;
    });

    private const string OnScreenNow = "Using your screen. Hands off for a moment.", BesideNow = "Working in the background. Keep using your computer.";

    private static string? TurnShown(CapsuleWindow capsule) => capsule.Body.Children.OfType<TextBlock>().Select(b => b.Text).FirstOrDefault(t => t is OnScreenNow or BesideNow);

    [Fact]
    public Task WhoseTurnItIs_StandsUnderTheWork_AndDoesNotComeAndGo() => OnScreen(async capsule =>
    {
        string? work = "Booking a table";
        object? request = new();
        (capsule.WorkingOn, capsule.Request) = (() => work, () => request);
        // It has not touched anything yet.
        capsule.Say(Face.Working, work);
        Assert.Null(TurnShown(capsule));
        capsule.Say(Face.Working, "Looking at the restaurant", turn: Turn.Theirs);
        Assert.Equal(BesideNow, TurnShown(capsule));
        var below = (FrameworkElement)capsule.FindName("BodyPlace");
        Assert.True(await Until(() => IsSeen(capsule) && below.ActualHeight > 10));
        var height = capsule.Taken;

        // Once it has used the screen, that stands until the work is over: between two steps, and when it looks at a page meanwhile.
        capsule.Say(Face.Working, "Opening the calendar", turn: Turn.Windfalls);
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        capsule.Say(Face.Working, "Thinking");
        capsule.Say(Face.Working, "Looking at the restaurant", turn: Turn.Theirs);
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        // Whoever cannot see it is told too.
        Assert.Equal(OnScreenNow, System.Windows.Automation.AutomationProperties.GetHelpText(capsule));
        await Until(() => false, 300);
        Assert.Equal(height, capsule.Taken);

        // Above what it says meanwhile, which can come and go.
        capsule.Remark("They have a table at seven.", work);
        Assert.Equal([OnScreenNow, "They have a table at seven."], capsule.Body.Children.OfType<TextBlock>().Select(b => b.Text));
        // Something else that is said in between does not make it forgotten.
        capsule.Say(Face.Notice, "The volume is up", TimeSpan.FromMilliseconds(100));
        Assert.Null(TurnShown(capsule));
        Assert.Equal("", System.Windows.Automation.AutomationProperties.GetHelpText(capsule));
        Assert.True(await Until(() => capsule.Face == Face.Working));
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        // They are to do something themselves now.
        capsule.Say(Face.Working, "Waiting for you to sign in", turn: Turn.Unknown);
        Assert.Null(TurnShown(capsule));
        // For as long as that takes, whatever else is said meanwhile.
        capsule.Remark("The page asks for a password.", work);
        Assert.Null(TurnShown(capsule));
        capsule.Say(Face.Working, "Looking at the restaurant", turn: Turn.Theirs);
        Assert.Equal(OnScreenNow, TurnShown(capsule));

        // The next request has not touched anything, also when it is about the same.
        request = new();
        capsule.Say(Face.Working, work);
        Assert.Null(TurnShown(capsule));
        // What nobody has asked for just now, such as the work in the background, says it each time.
        (work, request) = (null, null);
        capsule.Say(Face.Working, "A film", turn: Turn.Windfalls);
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        capsule.Say(Face.Working, "A film", turn: Turn.Theirs);
        Assert.Equal(BesideNow, TurnShown(capsule));
        capsule.Say(Face.Working, "Putting it back");
        Assert.Null(TurnShown(capsule));
    });

    /// <summary>Nobody has asked for it just now, and it takes one step after the other all the same.</summary>
    [Fact]
    public Task WhileTheWorkInTheBackgroundHasTheScreen_TheLineStaysBetweenItsSteps() => OnScreen(capsule =>
    {
        var (job, hasScreen) = (new Job("A film", "It", "", DateTimeOffset.Now, Id: "1"), true);
        capsule.Request = () => App.ShownAs(null, hasScreen ? job : null);
        capsule.Say(Face.Working, job.Title, turn: Turn.Windfalls);
        job = job with { Latest = "Cutting the first scene." };
        capsule.Say(Face.Working, "Opening the editor");
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        // The next one has not touched anything yet, and one that has given the screen back does not any more.
        job = job with { Id = "2" };
        capsule.Say(Face.Working, job.Title);
        Assert.Null(TurnShown(capsule));
        capsule.Say(Face.Working, job.Title, turn: Turn.Windfalls);
        hasScreen = false;
        capsule.Say(Face.Working, "Looking for music");
        Assert.Null(TurnShown(capsule));
        return Task.CompletedTask;
    });

    [Fact]
    public Task WhoseTurnItWas_IsOver_WithTheAnswer_AndWhenWindfallIsToDoNothing() => OnScreen(capsule =>
    {
        var request = new object();
        (capsule.WorkingOn, capsule.Request) = (() => "Booking a table", () => request);
        capsule.Say(Face.Working, "Booking a table", turn: Turn.Windfalls);
        Assert.Equal(OnScreenNow, TurnShown(capsule));
        capsule.Answer("Booking a table", "It is booked.", TimeSpan.Zero);
        capsule.Say(Face.Working, "Booking a table");
        Assert.Null(TurnShown(capsule));

        capsule.Say(Face.Working, "Booking a table", turn: Turn.Windfalls);
        capsule.ForgetTurn();
        Assert.Equal((Face.Working, "Booking a table", null), (capsule.Face, capsule.TextNow, TurnShown(capsule)));
        capsule.Say(Face.Working, "Thinking");
        Assert.Null(TurnShown(capsule));
        return Task.CompletedTask;
    });

    [Fact]
    public Task WhatItDoesByItself_IsShownWhileItWorks_AndCoversNothingElse() => OnScreen(capsule =>
    {
        var request = new object();
        (capsule.WorkingOn, capsule.Request) = (() => "vilka enheter finns i mitt nätverk?", () => request);
        capsule.Say(Face.Working, "vilka enheter finns i mitt nätverk?");
        capsule.GoOnWith("Letar efter enheter i nätverket", Turn.Theirs);
        Assert.Equal((Face.Working, "Letar efter enheter i nätverket", BesideNow), (capsule.Face, capsule.TextNow, TurnShown(capsule)));
        // One that says nothing about itself takes nothing away.
        capsule.GoOnWith("", null);
        Assert.Equal(("Letar efter enheter i nätverket", BesideNow), (capsule.TextNow, TurnShown(capsule)));

        // One that needs the screen for itself promises them nothing, and the next that does not says so again.
        capsule.GoOnWith("Räknar i Excel", Turn.Unknown);
        Assert.Equal(("Räknar i Excel", (string?)null), (capsule.TextNow, TurnShown(capsule)));
        capsule.GoOnWith("Letar vidare", Turn.Theirs);
        Assert.Equal(BesideNow, TurnShown(capsule));
        // Once Windfall uses their screen, that holds for the whole request.
        capsule.Say(Face.Working, "Writing", turn: Turn.Windfalls);
        capsule.GoOnWith("Räknar i Excel", Turn.Unknown);
        Assert.Equal(OnScreenNow, TurnShown(capsule));

        // What was on its way when they stopped it, or when the answer came.
        foreach (var face in new[] { Face.Stopped, Face.Paused, Face.Listening })
        {
            capsule.Say(face, "Said");
            capsule.GoOnWith("Too late", Turn.Theirs);
            Assert.Equal((face, "Said"), (capsule.Face, capsule.TextNow));
        }
        capsule.Answer("Nätverket", "Nio enheter.", TimeSpan.FromSeconds(30));
        capsule.GoOnWith("Too late", Turn.Theirs);
        Assert.Equal(Face.Answer, capsule.Face);
        return Task.CompletedTask;
    });

    /// <summary>Such as a quick command, or what they dictate, while the assistant is busy with a page beside the screen.</summary>
    [Fact]
    public Task WhileTheScreenIsUsedForSomethingElse_NobodyIsToldToGoOnUsingIt() => OnScreen(capsule =>
    {
        var (request, isUsed) = (new object(), false);
        (capsule.WorkingOn, capsule.Request, capsule.IsScreenUsed) = (() => "Finding a train", () => request, () => isUsed);
        capsule.Say(Face.Working, "Finding a train", turn: Turn.Theirs);
        Assert.Equal(BesideNow, TurnShown(capsule));
        isUsed = true;
        capsule.Say(Face.Working, "Opening Paint");
        Assert.Null(TurnShown(capsule));
        // Not even when the page has come to its next step.
        capsule.Say(Face.Working, "Finding a train", turn: Turn.Theirs);
        Assert.Null(TurnShown(capsule));
        // And the page goes on after that.
        isUsed = false;
        capsule.Say(Face.Working, "Finding a train");
        Assert.Equal(BesideNow, TurnShown(capsule));
        return Task.CompletedTask;
    });

    [Fact]
    public Task AfterTheyTookOver_OnePressGoesOn_AndAnythingElseTakesItAway() => OnScreen(async capsule =>
    {
        var gone = 0;
        void Offer(int ms = 12_000) => capsule.Say(Face.Paused, "Stopped because you took over", TimeSpan.FromMilliseconds(ms), help: ("Go on", () => gone++));
        Offer();
        Assert.True(await Until(() => IsSeen(capsule) && Find(capsule, "Second").IsVisible && Find(capsule, "Trail").IsVisible));
        Assert.Equal("Go on", Find(capsule, "Second").Content);
        // That nothing goes on is no news.
        capsule.Say(Face.Rest);
        Assert.True(capsule.OffersToGoOn);
        Click(Find(capsule, "Second"));
        Assert.Equal((1, Face.Rest), (gone, capsule.Face));

        // Esc and the cross.
        Offer();
        capsule.Dismiss();
        Assert.False(capsule.OffersToGoOn);
        // Something else they want, or a stop.
        foreach (var other in new[] { Face.Listening, Face.Hearing, Face.Working, Face.Stopped })
        {
            Offer();
            capsule.Say(other, "Open Paint");
            Assert.Equal((other, false), (capsule.Face, capsule.OffersToGoOn));
        }
        // It goes by itself, too.
        Offer(200);
        Assert.True(await Until(() => capsule.Face == Face.Rest));
        // Without anything to go on with there is no button.
        capsule.Say(Face.Paused, "The screen is yours again");
        Assert.Equal((false, false), (Find(capsule, "Second").IsVisible, capsule.OffersToGoOn));
        Assert.Equal(1, gone);
    });

    [Fact]
    public async Task TheHandThatPressedGoOn_HasTimeToLeaveTheMouse()
    {
        var (began, touched) = (System.Diagnostics.Stopwatch.StartNew(), TimeSpan.FromMilliseconds(300));
        TimeSpan Untouched() => began.Elapsed < touched ? TimeSpan.Zero : began.Elapsed - touched;
        await GlobalInputGuard.UntilStillAsync(Untouched, TimeSpan.FromMilliseconds(200), TimeSpan.FromSeconds(20));
        Assert.InRange(began.ElapsedMilliseconds, 490, 10_000);
        // Whoever goes on using it is not waited for.
        began.Restart();
        await GlobalInputGuard.UntilStillAsync(() => TimeSpan.Zero, TimeSpan.FromMilliseconds(200), TimeSpan.FromMilliseconds(400));
        Assert.InRange(began.ElapsedMilliseconds, 390, 10_000);
        // And when nobody has touched it there is nothing to wait for.
        Assert.True(GlobalInputGuard.UntilStillAsync(() => TimeSpan.FromSeconds(1), TimeSpan.FromMilliseconds(200), TimeSpan.FromSeconds(20)).IsCompleted);
    }

    [Fact]
    public Task WhatIsWrong_AndWhatToDo_AreToldApart() => OnScreen(async capsule =>
    {
        capsule.Say(Face.Trouble, "It cannot hear you. Windows does not allow it.", help: ("Turn it on", () => { }));
        Assert.Equal("Windows does not allow it.", capsule.BodyText);
        Assert.True(await Until(() => IsSeen(capsule) && Find(capsule, "Trail").IsVisible));
        Click(Find(capsule, "Trail"));
        Assert.NotEqual(Face.Trouble, capsule.Face);
        capsule.Say(Face.Trouble, "It cannot hear you. Windows does not allow it.");
        Assert.Equal("", capsule.BodyText);
    });

    [Fact]
    public Task ACommand_HasABoxOfItsOwn() => OnScreen(async capsule =>
    {
        static string Shown(CapsuleWindow c) => string.Join("|", ((System.Windows.Controls.StackPanel)c.FindName("Body")).Children.OfType<System.Windows.Controls.Border>().Select(b => ((System.Windows.Controls.TextBlock)b.Child).Text));
        _ = capsule.AskAsync("Run this?", "Somebody wants to.", "Run it", true, "echo hello");
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.Equal("echo hello", Shown(capsule));
        // The next question has nothing to do with it.
        _ = capsule.AskAsync("Really?", "Because.");
        Assert.Equal("", Shown(capsule));
        capsule.Deny();
    });

    [Fact]
    public void ThePictureBehind_IsEvenedOut()
    {
        var points = new byte[8 * 4 * 4];
        for (var i = 0; i < points.Length; i++) points[i] = (byte)(i / 4 % 8 < 4 ? 0 : 255);
        var picture = Glass.Blurred(points, 8, 4);
        var after = new byte[points.Length];
        picture.CopyPixels(after, 32, 0);
        Assert.Equal(0, after[0]);
        Assert.Equal(255, after[28]);
        Assert.InRange(after[12], 60, 125);
        Assert.True(Glass.AreAlike(picture, Glass.Blurred(points, 8, 4)));
        Assert.False(Glass.AreAlike(null, picture));
    }

    [Fact]
    public Task Resume_StaysUntilItIsUsed() => OnScreen(async capsule =>
    {
        var stopped = true;
        capsule.IsStopped = () => stopped;
        capsule.Say(Face.Stopped);
        capsule.Say(Face.Hearing, "some words");
        capsule.Say(Face.Rest);
        capsule.Answer("A title", "A text", TimeSpan.Zero);
        Assert.Equal(Face.Stopped, capsule.Face);
        Assert.True(await Until(() => IsSeen(capsule) && Find(capsule, "Second").IsVisible));
        stopped = false;
        capsule.Say(Face.Listening);
        Assert.Equal(Face.Listening, capsule.Face);
    });

    [Fact]
    public Task ClosingTheCapsule_IsANo_AndItCanBeUsedAgain() => OnScreen(async capsule =>
    {
        var question = capsule.AskAsync("Really?", "");
        await Until(() => IsSeen(capsule));
        capsule.Close();
        Assert.False(await question);
        capsule.Say(Face.Notice, "Still here");
        Assert.True(await Until(() => IsSeen(capsule)));
    });

    /// <summary>The menu that a question is about is open when it comes, and then it lay over the buttons.</summary>
    [Fact]
    public Task AQuestion_ComesInFrontOfWhatLiesOverIt() => OnScreen(async capsule =>
    {
        _ = capsule.AskAsync("Really?", "");
        var (yes, own) = (Find(capsule, "Second"), new System.Windows.Interop.WindowInteropHelper(capsule).Handle);
        Assert.True(await Until(() => yes.IsEnabled));
        nint Front()
        {
            var middle = yes.PointToScreen(new Point(yes.ActualWidth / 2, yes.ActualHeight / 2));
            return NativeMethods.GetAncestor(NativeMethods.WindowFromPoint(new() { X = (int)middle.X, Y = (int)middle.Y }), NativeMethods.GA_ROOT);
        }
        Assert.True(await Until(() => Front() == own));
        var couldNotBePressed = false;
        yes.IsEnabledChanged += (_, _) => couldNotBePressed |= !yes.IsEnabled;
        var menu = new Window { WindowStyle = WindowStyle.None, ResizeMode = ResizeMode.NoResize, Topmost = true, ShowActivated = false, ShowInTaskbar = false, Left = capsule.Left, Top = capsule.Top, Width = capsule.Width, Height = capsule.Height };
        menu.Show();
        try
        {
            Assert.NotEqual(own, Front());
            Assert.True(await Until(() => Front() == own));
            // Nobody could read it meanwhile, so nobody can say yes right away.
            Assert.True(await Until(() => couldNotBePressed));
            Assert.True(await Until(() => yes.IsEnabled));
        }
        finally { menu.Close(); }
    });

    [Fact]
    public Task WhenItIsOver_NothingIsLeftOnTheScreen() => OnScreen(async capsule =>
    {
        capsule.Say(Face.Done, "Done", TimeSpan.FromMilliseconds(900));
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.True(await Until(() => !capsule.IsVisible));
        Assert.Equal(Face.Rest, capsule.Face);
    });
}
