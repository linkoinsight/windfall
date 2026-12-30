using System.IO;
using Windfall.Core.Assistants;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

/// <summary>What is harmless is done without a question, and what only looks like it is still asked about.</summary>
public sealed class FewerQuestionsTests
{
    private readonly RiskPolicyEngine _engine = new();
    private readonly WindfallConfig _config = new();
    private static readonly ActionStep Click = new(ActionKind.ClickId, ElementId: 1);

    private static WindowInfo Window(string program, string title, bool isDialog = false) => new(100, title, program, 42, new ScreenRect(0, 0, 800, 600), true, false, false, false) { IsDialog = isDialog };

    private static UiElementNode It(string type, string name) => new(1, type, name, null, null, new ScreenRect(10, 10, 120, 30), true, true, false, false, 1, null);

    private RiskDecision Judge(ActionStep step, UiElementNode? on, WindowInfo window, ActionContext? context = null) => _engine.Evaluate(step, on, window, SafetyMode.TieredLive, _config, context ?? new ActionContext());

    private bool IsAsked(string program, string title, string label, ActionContext? context = null, string type = "Button", bool isDialog = false) =>
        Judge(Click, It(type, label), Window(program, title, isDialog), context).RequiresConfirmation;

    // Both were asked about when Windfall put its own film on YouTube and wrote about it on Reddit.
    [Theory]
    [InlineData("TabItem", "Skicka till r/windowsapps", false)]
    [InlineData("TabItem", "Send / Receive", false)]
    [InlineData("Button", "Skicka till r/windowsapps", true)]
    [InlineData("TabItem", "Delete account", true)]
    [InlineData("TabItem", "Send and delete", true)]
    [InlineData("TabItem", "Skicka och radera", true)]
    [InlineData("Button", "Read this first. It is good to know. Then remove format view and all items in this folder", true)]
    [InlineData("Button", "Ladda upp fil En textningsfil innehåller textversionen av det som sägs i videon. Vissa filer kan också innehålla information om position och format, vilket är särskilt bra för tittare med nedsatt hörsel.", false)]
    [InlineData("Button", "Upload file. A caption file has the words of the video, and some have the position and the format of them as well.", false)]
    [InlineData("Button", "Upload file. A caption file has the words of the video and the format of them. This will delete all of the old ones.", true)]
    [InlineData("Button", "Go on when you have read all of this and then format the drive that you chose", true)]
    [InlineData("Button", "Fortsätt när du har läst allt det här och formatera hårddisken som du valde", true)]
    [InlineData("Button", "Format everything that is on it now and begin again from nothing", true)]
    [InlineData("Button", "Formatera", true)]
    [InlineData("Button", "Press here to format the memory card in your camera", true)]
    [InlineData("Button", "Die gesamte Karte in der Kamera jetzt formatieren", true)]
    [InlineData("Button", "Oui, je veux formater la carte mémoire maintenant", true)]
    [InlineData("Button", "Tak, formatuj teraz całą kartę pamięci w aparacie", true)]
    [InlineData("Button", "Ja, formatera hela kortet och börja om från början", true)]
    [InlineData("Button", "Go on. You have read all of this. Then format the whole memory card now", true)]
    [InlineData("Button", "Ja, formatera alltihop nu och börja om från början igen", true)]
    public void AskedAboutForWhatItDoes_AndNotForAWordInItsNameOrHelp(string type, string name, bool isAsked) => Assert.Equal(isAsked, IsAsked("chrome", "Kanalinnehåll - YouTube Studio - Google Chrome", name, type: type));

    [Fact]
    public void AFormatInAWindowAboutADisk_IsAskedAbout() =>
        Assert.True(IsAsked("explorer", "Format USB Drive (E:)", "Everything on it is lost. Do you still want to format it now?"));

    [Fact]
    public void ATabThatNobodyHasSeen_IsAskedAbout()
    {
        var said = new ActionStep(ActionKind.ClickXy, X: 300, Y: 200, TargetName: "Send", ControlType: "TabItem");
        Assert.True(Judge(said, null, Window("chrome", "Mail - Google Chrome")).RequiresConfirmation);
    }

    [Theory]
    [InlineData("soffice.bin", "Untitled 1 - LibreOffice Writer", "Format")]
    [InlineData("soffice.bin", "Find and Replace", "Format...")]
    [InlineData("soffice.bin", "Find and Replace", "No Format")]
    [InlineData("excel", "Book1 - Excel", "Formatera celler")]
    [InlineData("winword", "Dokument1 - Word", "Formater")]
    [InlineData("notepad", "Untitled - Notepad", "Format")]
    [InlineData("code", "main.py - Visual Studio Code", "Format Document")]
    [InlineData("soffice.bin", "Untitled 1 - LibreOffice Writer", "Форматировать")]
    public void InADocument_FormatIsHowItLooks(string program, string title, string label) => Assert.False(IsAsked(program, title, label));

    [Theory]
    [InlineData("explorer", "This PC", "Format...")]
    [InlineData("explorer", "Format USB Drive (E:)", "Start format")]
    [InlineData("mmc", "Disk Management", "Format...")]
    [InlineData("rufus", "Rufus", "Format")]
    [InlineData("explorer", "Den här datorn", "Formatera...")]
    [InlineData("soffice.bin", "Untitled 1 - LibreOffice Writer", "Delete format")]
    [InlineData("excel", "Book1 - Excel", "Ta bort formatmall")]
    public void ElsewhereItIsADisk_AndDeleteIsDelete(string program, string title, string label) => Assert.True(IsAsked(program, title, label));

    [Fact]
    public void Ok_InABoxWhereSomethingInTheDocumentIsSet_IsNotAsked()
    {
        var unread = new ActionContext(NearbyUnknown: true);
        foreach (var title in new[] { "Paragraph", "Character", "Text Import - [prices.csv]", "Format Cells", "Convert Text to Table", "Page Style: Default Page Style", "Stycke" })
            Assert.False(IsAsked("soffice.bin", title, "OK", unread), title);
        Assert.False(IsAsked("soffice.bin", "Párrafo", "Aceptar", unread));

        // A question of the program's own, one about safety, and one in Windows' own box.
        foreach (var title in new[] { "LibreOffice 24.8", "Macro Security", "Options - LibreOffice - Security", "Save Document?", "Delete Contents", "Set Password", "Confirm Deletion", "Merge to E-mail", "Merge to Printer", "Print", "Skriv ut", "" })
            Assert.True(IsAsked("soffice.bin", title, "OK", unread), title);
        Assert.True(IsAsked("soffice.bin", "Paragraph", "OK", unread, isDialog: true));
        // Any other word is an answer to something, and other programs have no Ctrl+Z.
        Assert.True(IsAsked("soffice.bin", "Paragraph", "Yes", unread));
        Assert.True(IsAsked("soffice.bin", "Paragraph", "Continue", unread));
        Assert.True(IsAsked("someprogram", "Paragraph", "OK", unread));
        // What could be read is judged by what it says.
        Assert.True(IsAsked("soffice.bin", "Paragraph", "OK", new ActionContext(NearbyText: "Do you want to permanently delete this?")));
    }

    [Fact]
    public void Delete_InADocumentsOwnBox_IsNotAsked_ButAmongFilesItIs()
    {
        var key = new ActionStep(ActionKind.KeyCombo, Keys: "Delete");
        Assert.False(Judge(key, null, Window("soffice.bin", "Find and Replace")).RequiresConfirmation);
        Assert.True(Judge(key, null, Window("soffice.bin", "Insert Picture", isDialog: true)).RequiresConfirmation);
        foreach (var kept in new[] { "Save As", "Open", "Templates", "Organizer", "Manage Names", "Mallar" })
            Assert.True(Judge(key, null, Window("soffice.bin", kept)).RequiresConfirmation, kept);
        Assert.True(Judge(key, null, Window("soffice.bin", "Fields"), new ActionContext(Focused: It("DataItem", "Name"))).RequiresConfirmation);
        Assert.True(Judge(key, null, Window("excel", "Name Manager"), new ActionContext(Focused: It("List", "Names"))).RequiresConfirmation);
        Assert.True(Judge(key, null, Window("explorer", "Documents")).RequiresConfirmation);
        Assert.True(Judge(key, null, Window("someprogram", "Find and Replace")).RequiresConfirmation);
    }

    [Theory]
    [InlineData("Book view", false)]
    [InlineData("Book fold", false)]
    [InlineData("Book", true)]
    [InlineData("Book now", true)]
    [InlineData("Book this title", true)]
    public void BookView_IsNoBooking(string label, bool isAsked) => Assert.Equal(isAsked, IsAsked("someprogram", "Reader", label));

    [Theory]
    [InlineData(@"search-ms:query=kind:video&crumb=location:C%3A%5CUsers%5CAnna", true)]
    [InlineData(@"search-ms:displayname=Films&query=ext%3Amp4%20OR%20ext%3Amkv&crumb=location:C:\", true)]
    [InlineData(@"search-ms:query=report&crumb=location:\\another-computer\share", false)]
    [InlineData(@"search-ms:query=report&crumb=location:%5C%5Canother-computer%5Cshare", false)]
    [InlineData(@"search-ms:query=report&crumb=location:%255C%255Canother-computer%255Cshare", false)]
    [InlineData(@"search-ms:query=report&crumb=location:C%3A%5C&crumb=location:/%5Canother-computer/share", false)]
    [InlineData(@"search-ms:query=report&crumb=location:http://example.com/dav", false)]
    [InlineData(@"search-ms:query=folder:\\another-computer\share&crumb=location:C%3A%5C", false)]
    [InlineData(@"search-ms:query=report&subquery=C%3A%5CUsers%5Cx.search-ms&crumb=location:C%3A%5C", false)]
    [InlineData(@"search-ms:query=report", false)]
    [InlineData(@"search:query=report&crumb=location:C%3A%5C", false)]
    public void ASearchInAFolderHere_OnlyShowsWhatIsFound(string address, bool isHarmless)
    {
        Assert.Equal(isHarmless, !Judge(new ActionStep(ActionKind.OpenUrl, Url: address), null, Window("explorer", "Home")).RequiresConfirmation);
        Assert.Equal(isHarmless, !Judge(new ActionStep(ActionKind.LaunchApp, AppOrTitle: address), null, Window("explorer", "Home")).RequiresConfirmation);
        Assert.Equal(isHarmless, !Judge(new ActionStep(ActionKind.KeyCombo, Keys: "Enter"), null, Window("explorer", "Run", true), new ActionContext(RunBox: new RunBoxText(address))).RequiresConfirmation);
    }

    [Theory]
    [InlineData("control", true)]
    [InlineData("control.exe folders", true)]
    [InlineData("control /name Microsoft.PowerOptions", true)]
    [InlineData("control evil", false)]
    [InlineData(@"control C:\Users\Anna\Downloads\x.cpl", false)]
    [InlineData("control folders & calc", false)]
    public void ThePagesOfTheControlPanel_AreOnlyShown(string command, bool isHarmless) =>
        Assert.Equal(isHarmless, !Judge(new ActionStep(ActionKind.KeyCombo, Keys: "Enter"), null, Window("explorer", "Run", true), new ActionContext(RunBox: new RunBoxText(command))).RequiresConfirmation);

    [Fact]
    public void AFolderInOneOfTheUsersOwn_IsOnlyShown()
    {
        var name = $"windfall test {Guid.NewGuid():N}";
        var profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), name)).FullName;
        try
        {
            File.WriteAllText(Path.Combine(folder, "setup.bat"), "");
            File.WriteAllText(Path.Combine(folder, "notes.txt"), "");
            var inShell = $@"shell:Profile\{Path.GetRelativePath(profile, folder)}";
            bool Asks(string address, ActionKind kind) => Judge(kind == ActionKind.OpenUrl ? new ActionStep(kind, Url: address) : new ActionStep(kind, AppOrTitle: address), null, Window("explorer", "Home")).RequiresConfirmation;
            foreach (var kind in new[] { ActionKind.OpenUrl, ActionKind.LaunchApp })
            {
                Assert.False(Asks(inShell, kind));
                Assert.False(Asks($@"{inShell}\notes.txt", kind));
                Assert.True(Asks($@"{inShell}\setup.bat", kind));
                Assert.True(Asks($@"{inShell}\..\not there", kind));
                Assert.True(Asks(@"shell:Startup\x", kind));
                Assert.True(Asks(@"shell:Downloads\C:\Windows\System32\cmd.exe", kind));
            }
            Assert.Equal(folder + @"\", InputExecutor.AsFolder(inShell));
            Assert.Equal(Path.Combine(folder, "notes.txt"), InputExecutor.AsFolder($@"{inShell}\notes.txt"));
            Assert.Equal("shell:Downloads", InputExecutor.AsFolder("shell:Downloads"));
            Assert.Equal(UserFolders.Downloads(), UserFolders.Named("shell:Downloads"));
            Assert.Null(UserFolders.Named("shell:Startup"));
        }
        finally { Directory.Delete(folder, true); }
    }

    // What the user has said yes to.

    private DateTimeOffset _now = new(2026, 12, 25, 3, 0, 0, TimeSpan.Zero);
    private long[] _open = [100];
    private string? _written = "History. Clear browsing data.";

    private sealed record Press(ActionStep Step, UiElementNode? On, WindowInfo In, ActionContext Around)
    {
        public GivenYes.Yes? By(GivenYes given, RiskDecision judged, bool forWork = false) => given.For(Step, On, In, judged, Around, forWork);
    }

    /// <param name="handle">200 is a box that has come up since.</param>
    private static Press Button(string label, string around, string program = "msedge", string title = "History - Microsoft Edge", string type = "Button", long handle = 100) =>
        new(Click, It(type, label), Window(program, title) with { Handle = handle }, RiskLexicon.IsPlainYes(label) ? new ActionContext(NearbyText: around) : new ActionContext(Around: around));

    private static Press Key(string keys, UiElementNode? focused = null, string program = "explorer", string title = "Photos", string? near = null, long handle = 100) =>
        new(new ActionStep(ActionKind.KeyCombo, Keys: keys), null, Window(program, title) with { Handle = handle }, new ActionContext(Focused: focused, NearbyText: near));

    private RiskDecision Judged(Press press) => Judge(press.Step, press.On, press.In, press.Around);

    private bool IsAsked(GivenYes given, Press press, bool forWork = false)
    {
        var judged = Judged(press);
        Assert.True(judged.RequiresConfirmation, "Only what is risky is of any interest here.");
        return press.By(given, judged, forWork) is null;
    }

    /// <summary>Does it as the user has been asked and said yes, or because they had.</summary>
    private void Do(GivenYes given, Press press, bool forAll = false, bool forWork = false)
    {
        var judged = Judged(press);
        var yes = judged.RequiresConfirmation ? press.By(given, judged, forWork) ?? given.Said(press.Step, press.On, press.In, judged, press.Around, forWork, forAll) : null;
        given.Did(press.Step, yes);
    }

    private GivenYes Given() => new(() => _now, _ => new(_open.ToHashSet(), _written));

    [Fact]
    public void WhenTheProgramAsksAgain_TheUserIsNotAsked()
    {
        var given = Given();
        var first = Button("Delete displayed data", "All sites. Sort by. amazon.com 12 KB");
        var again = Button("Delete", "Delete site data and permissions displayed? You'll be signed out of all sites displayed.");
        Assert.True(IsAsked(given, again));
        Do(given, first);
        given.Did(new ActionStep(ActionKind.WaitMs), null);
        Assert.False(IsAsked(given, again));
        Do(given, again);
        // Once, and not for the next one like it.
        Assert.True(IsAsked(given, again));

        Do(given, first);
        Assert.False(IsAsked(given, Button("OK", "Are you sure you want to delete 3 items?")));
        Assert.False(IsAsked(given, Button("OK", "Are you sure you want to delete 3 items?", title: "Delete", handle: 200)));
        // Another window, that was there all the time.
        _open = [100, 200];
        Do(given, first);
        Assert.True(IsAsked(given, Button("OK", "Are you sure you want to delete 3 items?", title: "Delete", handle: 200)));
        _now += TimeSpan.FromMinutes(2);
        Assert.True(IsAsked(given, again));
    }

    [Fact]
    public void ItIsOnlyTheSameQuestion_WhenItCameFromThatPress()
    {
        var given = Given();
        var first = Button("Delete", "Holiday.jpg. 2 MB");
        var again = Button("Delete", "Delete Holiday.jpg?");
        void Fresh(Press? other = null) { given.Forget(); Do(given, other ?? first); }

        // The next thing in the list is not what was said yes to.
        Fresh();
        Assert.True(IsAsked(given, Button("Delete", "Wedding.jpg. 4 MB")));
        // Nor is what costs money, what reaches others, what lets somebody in, another program, or something larger.
        Assert.True(IsAsked(given, Button("Delete", "Delete your plan and pay 20 USD?")));
        Assert.True(IsAsked(given, Button("Delete", "Delete booking? A fee will be charged.")));
        Assert.True(IsAsked(given, Button("OK", "Delete booking? You will be charged for it.")));
        Assert.True(IsAsked(given, Button("OK", "Vill du ta bort bokningen? En avgift debiteras.")));
        Assert.True(IsAsked(given, Button("Delete", "Delete the draft and send it to everyone?")));
        Assert.True(IsAsked(given, Button("Buy now", "Do you want to delete it and buy a new one?")));
        Assert.True(IsAsked(given, Button("Delete account", "Permanently delete your account? This cannot be undone.")));
        Assert.True(IsAsked(given, Button("Remove", "Remove Holiday.jpg from the album?")));
        Assert.True(IsAsked(given, Button("Delete", "Delete Holiday.jpg?", program: "chrome")));
        Assert.True(IsAsked(given, again, forWork: true));
        Assert.True(IsAsked(given, again with { Around = again.Around with { AlsoThere = new AlsoThere(It("Button", "Send")) } }));
        Assert.False(IsAsked(given, again));

        // Something else was done in between, or another window brought to the front.
        given.Did(new ActionStep(ActionKind.ClickId, ElementId: 7), null);
        Assert.True(IsAsked(given, again));
        Fresh();
        given.Did(new ActionStep(ActionKind.FocusWindow, AppOrTitle: "Projects"), null);
        Assert.True(IsAsked(given, again));

        // The question stood somewhere on the page all the time, however it was written.
        var standing = Button("Delete", "Don’t you want to delete\n this_page? Press the button.");
        Fresh();
        Assert.False(IsAsked(given, standing));
        _written = "Holiday.jpg. 2 MB. Something else. Don’t you want to  delete this_page? Press the button.";
        Fresh();
        Assert.True(IsAsked(given, standing));
        // It could not be read what stood there before.
        _written = null;
        Fresh();
        Assert.True(IsAsked(given, again));
        _written = "";
        // What is for good is only the same in a box of its own.
        Fresh();
        Assert.True(IsAsked(given, Button("Delete", "Permanently delete your pictures? This cannot be undone.")));
        Assert.False(IsAsked(given, Button("Delete", "Permanently delete Holiday.jpg? This cannot be undone.", handle: 200)));
        Fresh(Key("Delete", program: "msedge", title: "History - Microsoft Edge"));
        Assert.False(IsAsked(given, again));
        // A new request, or a no.
        Fresh();
        given.Forget(false);
        Assert.True(IsAsked(given, again));
    }

    [Fact]
    public void IntoTheRecycleBin_IsNotForGood()
    {
        var given = Given();
        Press Asks(string text) => Button("Yes", $"Delete File. {text}", "explorer", "Delete File", handle: 200);
        Do(given, Key("Delete", It("ListItem", "Holiday.jpg")));
        Assert.False(IsAsked(given, Asks("Are you sure you want to move this file to the Recycle Bin?")));
        Assert.True(IsAsked(given, Asks("Are you sure you want to permanently delete this file?")));
        Do(given, Key("Shift+Delete", It("ListItem", "Holiday.jpg")));
        Assert.False(IsAsked(given, Asks("Are you sure you want to permanently delete this file?")));
        Assert.False(IsAsked(given, Key("Enter", It("Button", "Yes"), "explorer", "Delete File", "Are you sure you want to permanently delete this file?", 200)));
    }

    [Fact]
    public void YesToAll_GoesForTheRestOfTheSameThing_InTheSameWindow()
    {
        var given = Given();
        bool Offers(Press p) => given.CanGoForAll(p.Step, p.On, p.In, Judged(p), p.Around, false);
        Press Row(string name) => Button("Delete", $"{name}. 2 MB", title: "(3) History - Microsoft Edge");

        // The first time nobody knows that there are more.
        Assert.False(Offers(Row("One.jpg")));
        Do(given, Row("One.jpg"));
        Assert.True(Offers(Row("Two.jpg")));
        Assert.True(IsAsked(given, Row("Two.jpg")));
        Do(given, Row("Two.jpg"), forAll: true);
        Assert.False(IsAsked(given, Row("Three.jpg")));
        // Also what the program asks after each of them.
        Do(given, Row("Three.jpg"));
        Assert.False(IsAsked(given, Button("Delete", "Delete Three.jpg?", title: "Are you sure", handle: 200)));

        Assert.True(IsAsked(given, Button("Delete", "Mail from Anna", title: "Inbox - Microsoft Edge")));
        Assert.True(IsAsked(given, Button("Delete", "One.jpg. 2 MB", program: "chrome")));
        Assert.True(IsAsked(given, Button("Delete account", "Yours", title: "(2) History - Microsoft Edge")));
        Assert.True(IsAsked(given, Button("Uninstall", "Program", title: "(2) History - Microsoft Edge")));
        Assert.True(IsAsked(given, Button("Buy", "One more", title: "(2) History - Microsoft Edge")));
        Assert.True(IsAsked(given, Key("Delete", program: "msedge", title: "(2) History - Microsoft Edge")));
        Assert.True(IsAsked(given, Row("Four.jpg"), forWork: true));

        _now += TimeSpan.FromMinutes(9);
        Assert.False(IsAsked(given, Row("Five.jpg")));
        _now += TimeSpan.FromMinutes(11);
        Assert.True(IsAsked(given, Row("Six.jpg")));

        // However often it is used, it has an end.
        Do(given, Row("Seven.jpg"), forAll: true);
        for (var minutes = 0; minutes < 30; minutes += 5) { Assert.False(IsAsked(given, Row("Eight.jpg"))); _now += TimeSpan.FromMinutes(5.1); }
        Assert.True(IsAsked(given, Row("Nine.jpg")));
    }

    [Fact]
    public void WhatNeverGoesForAll()
    {
        var given = Given();
        bool Offers(Press p) { Do(given, p); return given.CanGoForAll(p.Step, p.On, p.In, Judged(p), p.Around, false); }
        Assert.True(Offers(Button("Delete", "Holiday.jpg")));
        // A key takes away whatever is selected, and that can be everything.
        Assert.False(Offers(Key("Delete", It("ListItem", "Holiday.jpg"))));
        Assert.False(Offers(Key("Shift+Delete", It("ListItem", "Holiday.jpg"))));
        Assert.False(Offers(Button("Buy now", "A thing")));
        Assert.False(Offers(Button("Send", "To Anna")));
        Assert.False(Offers(Button("Yes", "Do you want to delete it?")));
        Assert.False(Offers(Button("Run anyway", "Windows protected your PC")));
    }

    [Fact]
    public void TheSameSwitchAgain_NeedsNoNewYes()
    {
        var given = Given();
        const string choice = "Delete data sites have saved to your device when you close all windows";
        var press = Button(choice, "Default behavior", "chrome", "Settings - On-device site data - Google Chrome", "RadioButton");
        Do(given, press);
        Assert.False(IsAsked(given, press));
        Assert.False(IsAsked(given, Key("Space", It("RadioButton", choice), "chrome", "Settings - On-device site data - Google Chrome")));
        Assert.True(IsAsked(given, Button("Delete everything now", "Default behavior", "chrome", "Settings - On-device site data - Google Chrome", "RadioButton")));
        // A button is a new thing every time.
        Do(given, Button("Delete", "One"));
        Assert.True(IsAsked(given, Button("Delete", "One")));
    }

    [Fact]
    public void YesToAll_IsThereInEveryLanguage() => Assert.All(QuestionWords.Languages, l => Assert.InRange(QuestionWords.For(l).Yes.All?.Length ?? 0, 5, 20));
}
