using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Undo;
using Xunit;

namespace Windfall.Tests;

/// <summary>What a request did to the user's files is put back, and nothing else is touched. On real folders, in a place of their own.</summary>
public sealed class UndoTests : IDisposable
{
    private readonly string _folder = Path.Combine(Path.GetTempPath(), "windfall-undo-" + Guid.NewGuid().ToString("N")[..8]);
    private readonly string _desktop, _documents;
    private readonly UndoStore _store;
    private int _steps;

    public UndoTests()
    {
        (_desktop, _documents) = (Path.Combine(_folder, "Desktop"), Path.Combine(_folder, "Documents"));
        foreach (var f in new[] { _desktop, _documents, Bin }) Directory.CreateDirectory(f);
        _store = new UndoStore(Kept);
    }

    public void Dispose()
    {
        foreach (var folder in new[] { _folder, Kept }.Where(Directory.Exists)) Directory.Delete(folder, recursive: true);
    }

    private string Bin => Path.Combine(_folder, "bin");

    private string Kept => _folder + "-kept";

    // With all the time it needs: these are about what is undone, and the computer they run on can be a very slow one.
    private UndoTrail Begin(string? own = null, params string[] more) => new("Sort my files", _store.NewFolder(), ["", _desktop, _documents, .. more], own) { Limit = (200_000, 60_000), Keeps = 60 * TimeSpan.TicksPerSecond };

    /// <summary>What an assistant does: it names it first, and then it happens.</summary>
    private void Step(UndoTrail trail, string command, Action does)
    {
        var id = $"step{++_steps}";
        trail.Before(id, new JsonObject { ["command"] = command }.ToJsonString());
        // Two writes within a thousandth of a second can have the same time. An assistant is never that close upon what was there before.
        Thread.Sleep(20);
        does();
        trail.Saw(new StepSeen(id, true, "", IsOver: true));
    }

    /// <summary>Far enough from every step to be the user's own doing.</summary>
    private static void Later() => Thread.Sleep(600);

    private bool ToBin(string path)
    {
        var to = Path.Combine(Bin, Guid.NewGuid().ToString("N")[..6] + " " + Path.GetFileName(path));
        if (Directory.Exists(path)) Directory.Move(path, to); else File.Move(path, to);
        return true;
    }

    private (int, int, int) Undo(UndoRecord record) => new Undoing(record, ToBin).Run(default) is var came ? (came.Done, came.Theirs, came.Rest.Count) : default;

    private static string Put(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
        return path;
    }

    private string D(string name) => Path.Combine(_desktop, name);

    private string OnDesktop(string name, string text) => Put(D(name), text);

    /// <summary>Everything there is in the user's folders, with what is in it.</summary>
    private string All() => string.Join('\n', new[] { _desktop, _documents }.SelectMany(f => Directory.EnumerateFileSystemEntries(f, "*", SearchOption.AllDirectories))
        .Order(StringComparer.Ordinal).Select(p => p[_folder.Length..] + (File.Exists(p) ? $" = {File.ReadAllText(p)} {File.GetLastWriteTimeUtc(p):O}" : "")));

    private static string Kinds(UndoRecord record) => string.Join(' ', record.Changes.GroupBy(c => c.Kind).OrderBy(g => g.Key).Select(g => $"{g.Key}:{g.Count()}").Append($"left:{record.Left}"));

    [Fact]
    public void FilesThatWereSorted_GoBack_AndTheNewFoldersGoToTheBin()
    {
        for (var i = 0; i < 5; i++) { OnDesktop($"Räkning {i}.pdf", $"r{i}"); OnDesktop($"Foto å ä ö {i}.jpg", $"f{i}"); }
        var before = All();
        var trail = Begin();
        Step(trail, $"cd '{_desktop}'; mkdir Bilder, PDF; Move-Item *.jpg Bilder; Move-Item *.pdf PDF", () =>
        {
            foreach (var (kind, to) in new[] { ("*.jpg", "Bilder"), ("*.pdf", "PDF") })
            {
                Directory.CreateDirectory(D(to));
                foreach (var file in Directory.GetFiles(_desktop, kind)) File.Move(file, Path.Combine(D(to), Path.GetFileName(file)));
            }
            OnDesktop(@"PDF\Index.txt", "all of them");
        });
        var record = trail.End();
        Assert.Equal("Back:10 New:2 left:0", Kinds(record));
        Assert.Equal((12, 0, 0), Undo(record));
        Assert.Equal(before, All());
        // Nothing is gone for good.
        Assert.Equal(["Index.txt"], Directory.GetDirectories(Bin).SelectMany(Directory.GetFiles).Select(Path.GetFileName));
    }

    [Fact]
    public void OldContents_ComeBack_ForWhatWasWrittenIn_ReplacedOrDeleted()
    {
        OnDesktop("Budget 2027.txt", "old");
        OnDesktop("Lista.txt", "milk");
        OnDesktop(@"Gammal\Brev.txt", "still wanted");
        OnDesktop("Ett.txt", "one");
        OnDesktop("Två.txt", "two");
        var before = All();
        var trail = Begin();
        Step(trail, "edit 'Budget 2027.txt'", () => OnDesktop("Budget 2027.txt", "new and longer"));
        Step(trail, "python fix.py # all files on the Desktop", () =>
        {
            // The way Office and many others save: another file gets the name of the first.
            OnDesktop("~tmp1", "milk and bread");
            File.Replace(D("~tmp1"), D("Lista.txt"), null);
            Directory.Delete(D("Gammal"), recursive: true);
            File.Move(D("Ett.txt"), D("Två.txt"), overwrite: true);
        });
        var record = trail.End();
        Assert.Equal("Folder:1 Back:1 Contents:2 Gone:2 left:0", Kinds(record));
        Assert.Equal((6, 0, 0), Undo(record));
        Assert.Equal(before, All());
        // What the assistant had made of them is in the bin.
        Assert.Equal(2, Directory.GetFiles(Bin).Length);
    }

    [Fact]
    public void WhatTheUserHasChangedSince_IsLeftAlone()
    {
        foreach (var name in new[] { "Brev.txt", "Anteckning.txt", "Flyttad.txt" }) OnDesktop(name, "old");
        var trail = Begin();
        Step(trail, "sed -i s/old/new/ Brev.txt Anteckning.txt && echo x > Ny.txt && mkdir Klart && mv Flyttad.txt ../Documents", () =>
        {
            foreach (var name in new[] { "Brev.txt", "Anteckning.txt", "Ny.txt", @"Klart\a.txt" }) OnDesktop(name, "new");
            File.Move(D("Flyttad.txt"), Path.Combine(_documents, "Flyttad.txt"));
        });
        var record = trail.End();
        Assert.Equal("Back:1 New:2 Contents:2 left:0", Kinds(record));
        OnDesktop("Brev.txt", "mine now");
        OnDesktop("Ny.txt", "and mine");
        OnDesktop(@"Klart\min egen.txt", "also mine");
        Put(Path.Combine(_documents, "Flyttad.txt"), "written in since it was moved");
        Assert.Equal((1, 4, 0), Undo(record));
        Assert.Equal(["mine now", "old", "and mine", "also mine", "new"], new[] { "Brev.txt", "Anteckning.txt", "Ny.txt", @"Klart\min egen.txt", @"Klart\a.txt" }.Select(n => File.ReadAllText(D(n))));
        Assert.Equal("written in since it was moved", File.ReadAllText(Path.Combine(_documents, "Flyttad.txt")));
    }

    [Fact]
    public void WhatTheUserDoesBetweenTheSteps_IsTheirs()
    {
        foreach (var name in new[] { "Min rapport.txt", "Flyttas.txt", "Slängs.txt", "Till jobbet.txt" }) OnDesktop(name, "before");
        var trail = Begin();
        Step(trail, "ls ~/Desktop", () => { });
        Later();
        OnDesktop("Min rapport.txt", "an hour of my own work");
        OnDesktop("Min nya.txt", "mine");
        File.Move(D("Flyttas.txt"), Path.Combine(_documents, "Flyttas.txt"));
        File.Delete(D("Slängs.txt"));
        Later();
        Step(trail, "echo > Resultat.txt", () => OnDesktop("Resultat.txt", "made"));
        Later();
        OnDesktop("Senare.txt", "mine as well");
        var record = trail.End();
        Assert.Equal("New:1 left:0", Kinds(record));
        Assert.Equal((1, 0, 0), Undo(record));
        Assert.Equal(["Min nya.txt", "Min rapport.txt", "Senare.txt", "Till jobbet.txt"], Directory.GetFiles(_desktop).Select(Path.GetFileName).Order(StringComparer.Ordinal));
        Assert.Equal("an hour of my own work", File.ReadAllText(D("Min rapport.txt")));
    }

    [Fact]
    public void AFolderThatAnotherStepNamed_SaysNothingOfThisOne()
    {
        // The first step names Documents, and the user saves something there while the second one works on the desktop.
        OnDesktop("a.txt", "a");
        var trail = Begin();
        Step(trail, "ls ~/Documents", () => { });
        Later();
        Step(trail, "python sort.py ~/Desktop", () =>
        {
            OnDesktop("a.txt", "from the assistant");
            Put(Path.Combine(_documents, "Min egen.txt"), "the user's own");
        });
        var record = trail.End();
        Assert.Equal("Contents:1 left:1", Kinds(record));
        Undo(record);
        Assert.Equal("the user's own", File.ReadAllText(Path.Combine(_documents, "Min egen.txt")));
    }

    [Fact]
    public void WhatChangesWhileAStepGoesOn_ButIsNotNamed_IsLeftAndCounted()
    {
        foreach (var name in new[] { "Rapport.txt", "Dagbok.txt", "notes" }) OnDesktop(name, "a");
        var trail = Begin();
        // Both changed the same one, at different times.
        Step(trail, "tool Rapport.txt", () => OnDesktop("Rapport.txt", "from the assistant"));
        Later();
        OnDesktop("Rapport.txt", "from the user after that");
        Later();
        // A word that is in many a text is not the name of a file.
        Step(trail, "render film.mp4 --title 'my notes'", () => { OnDesktop("Dagbok.txt", "the user writes meanwhile"); OnDesktop("notes", "and here"); });
        Later();
        // The user said no to this one, and does something themselves while they are asked.
        trail.Before("no", "rm Rapport.txt Själv.txt");
        OnDesktop("Själv.txt", "mine");
        trail.Saw(new StepSeen("no", true, "rm Rapport.txt Själv.txt", IsAllowed: false));
        trail.Saw(new StepSeen("no", true, "", IsOver: true));
        Assert.Equal("left:3", Kinds(trail.End()));

        trail = Begin();
        Step(trail, $"tool /c{D("notes")[2..].Replace('\\', '/')}", () => OnDesktop("notes", "with the whole of where it is, it is"));
        Assert.Equal("Contents:1 left:0", Kinds(trail.End()));
    }

    [Theory]
    [InlineData(@"C:\Users\h\Documents\list.txt", "")]
    [InlineData(@"C:\Users\h\Documents\sub\x", "")]
    [InlineData(@"rm Documents\sub\*", "sub")]
    [InlineData(@"cd ~/Documents", "Documents")]
    [InlineData(@"cd ~/Documents; ls", "Documents")]
    [InlineData("dir \"C:\\Users\\h\\Documents\\\" /s", "Documents")]
    [InlineData(@"del Documents\*.pdf", "Documents")]
    [InlineData(@"rm ~/Documents/list*.pdf; ls", "Documents")]
    [InlineData("mv x.pdf ~/Documents/sub/; ls", "sub")]
    [InlineData(@"for f in ('Documents', 'sub'): print(f)", "Documents sub")]
    [InlineData("mv ~/Documents/sub ~/Documents/ && ls", "Documents sub")]
    public void AFolderIsNamed_WhereAPathEndsWithIt_AndNotWhereItGoesOn(string command, string named)
    {
        var (list, inSub) = (Put(Path.Combine(_documents, "annat.txt"), "a"), Put(Path.Combine(_documents, "sub", "inuti.txt"), "a"));
        var trail = Begin();
        Step(trail, command, () => { foreach (var f in new[] { list, inSub }) File.WriteAllText(f, "changed in those seconds"); });
        var record = trail.End();
        // What lies in a folder in a folder that is named is in both.
        Assert.Equal(named.Contains("Documents") ? "Contents:2 left:0" : named.Length > 0 ? "Contents:1 left:1" : "left:2", Kinds(record));
        // And nothing else has been copied.
        Assert.Equal(record.Changes.Count, Directory.Exists(record.Folder) ? Directory.GetFiles(record.Folder).Length : 0);
    }

    [Fact]
    public void OneFileThatIsWritten_SaysNothingOfTheOthersInItsFolder_NorDoesWhatIsWrittenInIt()
    {
        var (list, contract) = (Put(Path.Combine(_documents, "list.txt"), "milk"), Put(Path.Combine(_documents, "Avtal.txt"), "a"));
        var trail = Begin();
        void Tool(string id, JsonObject given, Action does) { trail.Before(id, given.ToJsonString()); does(); trail.Saw(new StepSeen(id, true, given.ToJsonString(), IsOver: true)); }
        Tool("edit", new() { ["file_path"] = list, ["old_string"] = "in Documents", ["new_string"] = "see Avtal.txt in Documents", ["edits"] = new JsonArray(new JsonObject { ["new_string"] = "Avtal.txt" }) }, () =>
        {
            File.WriteAllText(list, "milk and bread");
            File.WriteAllText(contract, "the user saves theirs in the same second");
        });
        // The folder it needs is made for it, and goes with it.
        Tool("write", new() { ["file_path"] = D(@"Ny mapp\Lista.txt"), ["content"] = "more in Documents, such as Avtal.txt" }, () => OnDesktop(@"Ny mapp\Lista.txt", "new"));
        var record = trail.End();
        Assert.Equal("New:1 Contents:1 left:1", Kinds(record));
        Assert.Equal((2, 0, 0), Undo(record));
        Assert.Equal(["the user saves theirs in the same second", "milk"], new[] { contract, list }.Select(File.ReadAllText));
        Assert.False(Directory.Exists(D("Ny mapp")));
    }

    [Fact]
    public void AFolderWithTooMuchInIt_IsNotFollowed_AndNeverHalfOfIt()
    {
        for (var i = 0; i < 8; i++) Put(Path.Combine(_documents, $"{i}.txt"), "a");
        OnDesktop("a.txt", "a");
        foreach (var isThenOnly in new[] { false, true })
        {
            // Too much already, or only when it is looked at again: then what is gone from it may have been moved, or may not, and nothing is done at all.
            var trail = new UndoTrail("x", _store.NewFolder(), [_desktop, _documents]) { Limit = (isThenOnly ? 9 : 8, 60_000) };
            Step(trail, "python fix.py ~/Desktop ~/Documents", () =>
            {
                OnDesktop("a.txt", $"changed {isThenOnly}");
                Put(Path.Combine(_documents, "1.txt"), $"changed {isThenOnly}");
                Put(Path.Combine(_documents, $"ny {isThenOnly}.txt"), "new");
            });
            var record = trail.End();
            Assert.Equal((isThenOnly ? "left:0" : "Contents:1 left:0", true), (Kinds(record), record.IsBlind));
            File.Delete(Path.Combine(_documents, $"ny {isThenOnly}.txt"));
        }
        // The same goes for one that takes too long.
        var slow = new UndoTrail("x", _store.NewFolder(), [_desktop]) { Limit = (50_000, 0) };
        Step(slow, "python fix.py ~/Desktop", () => OnDesktop("a.txt", "changed again"));
        Assert.Equal(("left:0", true), slow.End() is var none ? (Kinds(none), none.IsBlind) : default);
        Assert.Equal((8, true, true), (FileIndex.Look(_documents)!.Count, FileIndex.Look(_documents, 8) is null, FileIndex.Look(_documents, 9) is not null));
    }

    [Fact]
    public async Task WhileItLooks_NobodyWaitsToTellOfAStep_AndWhatIsDoneMeanwhileIsKnown()
    {
        using var goOn = new ManualResetEventSlim();
        // The desktop has been looked at, and the next one takes its time.
        IEnumerable<string> Slowly() { yield return _desktop; goOn.Wait(30_000); yield return _documents; }
        var trail = new UndoTrail("x", _store.NewFolder(), Slowly());
        var keeping = Task.Run(() => trail.Before("1", """{"command":"echo > ~/Desktop/Ny.txt"}"""));
        await Task.Delay(2000);
        // Claude Code has given up on it by now, and goes on.
        OnDesktop("Ny.txt", "made");
        await Task.Delay(500);
        var clock = System.Diagnostics.Stopwatch.StartNew();
        trail.Saw(new StepSeen("1", true, "", IsOver: true));
        trail.Saw(new StepSeen("2", true, "rm Min.txt"));
        trail.Saw(new StepSeen("2", true, "", IsAllowed: false));
        Assert.InRange(clock.ElapsedMilliseconds, 0, 200);
        await Task.Delay(600);
        OnDesktop("Min.txt", "the user's, long after that step was over");
        Assert.False(keeping.IsCompleted);
        goOn.Set();
        await keeping;
        Assert.Equal("New:1 left:0", Kinds(trail.End()));
    }

    [Fact]
    public void AStepThatTakesLong_PutsBackWhatItMovedAndDeleted_ButMayNotHaveMadeWhatIsNew()
    {
        foreach (var name in new[] { "a.jpg", "b.jpg", "c.jpg", "d.jpg" }) OnDesktop(name, "a");
        var trail = new UndoTrail("Sort my photos", _store.NewFolder(), [_desktop, _documents]) { Brief = 0 };
        Step(trail, $"cd '{_desktop}' && for f in *.jpg; do slowly \"$f\"; done", () =>
        {
            File.Move(D("a.jpg"), Path.Combine(_documents, "a.jpg"));
            File.Delete(D("b.jpg"));
            OnDesktop("c.jpg", "written in");
            OnDesktop("Min.txt", "by whom?");
            Directory.CreateDirectory(D("Photos"));
            File.Move(D("d.jpg"), D(@"Photos\d.jpg"));
        });
        var record = trail.End();
        Assert.Equal("Back:2 New:1 Gone:1 left:2", Kinds(record));
        Assert.Equal((4, 0, 0), Undo(record));
        Assert.False(Directory.Exists(D("Photos")));
        Assert.Equal("a a written in by whom?", string.Join(' ', new[] { "a.jpg", "b.jpg", "c.jpg", "Min.txt" }.Select(n => File.ReadAllText(D(n)))));
    }

    [Fact]
    public void WhatCannotBeFollowed_IsOnlyToldOf_WhenItWasInTheWork()
    {
        OnDesktop("a.txt", "a");
        for (var i = 0; i < 8; i++) Put(Path.Combine(_documents, $"{i}.txt"), "a");
        foreach (var (command, isTold) in new[] { ("rm ~/Desktop/a.txt", false), ("mv ~/Desktop/a.txt ~/Documents", true) })
        {
            OnDesktop("a.txt", "a");
            var trail = new UndoTrail("x", _store.NewFolder(), [_desktop, _documents]) { Limit = (8, 60_000) };
            Step(trail, command, () => File.Delete(D("a.txt")));
            Assert.Equal(("Gone:1 left:0", isTold), trail.End() is var record ? (Kinds(record), record.IsBlind) : default);
        }
        Assert.Equal("Put back: 1. One of the folders could not be followed, so look there yourself.", PlainWords.Undone(new UndoOutcome(1, 0, []), isBlind: true));
    }

    [Fact]
    public void WhatIsStopped_EndsThere()
    {
        OnDesktop("a.txt", "a");
        var trail = Begin();
        trail.Before("1", """{"command":"python fix.py ~/Desktop"}""");
        OnDesktop("a.txt", "changed");
        var stopped = DateTime.UtcNow;
        Later();
        OnDesktop("Min.txt", "the user's, while it is waited for that what was stopped ends");
        Assert.Equal("Contents:1 left:0", Kinds(trail.End(stopped)));
    }

    [Fact]
    public void AStepThatWasAskedAbout_BeginsWithTheYes()
    {
        OnDesktop("Avtal.txt", "a");
        var trail = Begin();
        trail.Saw(new StepSeen("1", true, "edit Avtal.txt"));
        OnDesktop("Avtal.txt", "finished by the user while they were asked");
        Later();
        trail.Saw(new StepSeen("1", true, "edit Avtal.txt", IsAllowed: true));
        OnDesktop("Avtal.txt", "the assistant's");
        var record = trail.End();
        Assert.Equal("Contents:1 left:0", Kinds(record));
        Undo(record);
        Assert.Equal("finished by the user while they were asked", File.ReadAllText(D("Avtal.txt")));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ANewFolder_WithSomethingOfTheUsersInIt_Stays(bool isJob)
    {
        var own = Path.Combine(_folder, "Windfall", "En film");
        Directory.CreateDirectory(own);
        var made = Path.Combine(isJob ? own : _desktop, "Klart");
        for (var i = 0; i < 2; i++)
        {
            var trail = Begin(isJob ? own : null);
            Step(trail, "mkdir Klart && echo > Klart/film.txt", () => Put(Path.Combine(made, "film.txt"), "film"));
            Later();
            // Saved there by the user between two steps, or moved in from a place that nobody looked at.
            if (i == 0) Put(Path.Combine(made, "min egen.txt"), "mine");
            else File.Move(Put(Path.Combine(_folder, "min egen.txt"), "mine"), Path.Combine(made, "min egen.txt"));
            var record = trail.End();
            Assert.Equal("left:1", Kinds(record));
            Undo(record);
            Assert.True(File.Exists(Path.Combine(made, "min egen.txt")));
            Directory.Delete(made, recursive: true);
        }
    }

    [Fact]
    public void AFolderWithEverythingInIt_GoesBack_AlsoWhenOnlyItsLettersChanged()
    {
        Put(D(@"Resa\Dag 1\karta.txt"), "map");
        Put(D(@"Resa\Dag 1\biljett.txt"), "ticket");
        Put(D(@"Resa\plan.txt"), "plan");
        Put(D(@"photos\a.txt"), "a");
        OnDesktop("liten.TXT", "case");
        var before = All();
        var trail = Begin();
        Step(trail, "mv Resa ~/Documents/Resor; mv photos Photos; mv liten.TXT Liten.txt", () =>
        {
            string R(string name) => Path.Combine(_documents, "Resor", name);
            File.Move(D("liten.TXT"), D("Liten.txt"));
            Directory.Move(D("photos"), D("t"));
            Directory.Move(D("t"), D("Photos"));
            Directory.Move(D("Resa"), R(""));
            // One of those in it gets another name there, one another place, one is written in and there is a new one. A new folder has taken the old name.
            File.Move(R(@"Dag 1\karta.txt"), R(@"Dag 1\vägen.txt"));
            File.Move(R(@"Dag 1\biljett.txt"), D("biljett.txt"));
            File.WriteAllText(R("plan.txt"), "another plan");
            File.WriteAllText(R("extra.txt"), "new");
            OnDesktop(@"Resa\ny.txt", "new");
        });
        var record = trail.End();
        Assert.Equal("Back:5 New:2 Contents:1 left:0", Kinds(record));
        Assert.Equal((8, 0, 0), Undo(record));
        Assert.Equal(before, All());
    }

    [Fact]
    public void WhatIsTooLarge_TooPrivate_OrOnlyALink_IsNotCopied()
    {
        using (var file = File.Create(D("Film.mp4"))) file.SetLength(33L << 20);
        foreach (var name in new[] { "Lösenord.kdbx", "min.pem", ".env.local", @".ssh\id_rsa" }) OnDesktop(name, "secret");
        OnDesktop("Vanlig.txt", "plain");
        var link = false;
        // Not every account may make one.
        try { File.CreateSymbolicLink(D("Länk.txt"), Put(Path.Combine(_folder, "utanför.txt"), "elsewhere")); link = true; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
        var trail = Begin();
        Step(trail, "rm -r Desktop", () => { foreach (var f in Directory.GetFiles(_desktop, "*", SearchOption.AllDirectories)) File.Delete(f); });
        var record = trail.End();
        Assert.Equal($"Gone:1 left:{(link ? 6 : 5)}", Kinds(record));
        Assert.Equal("plain", File.ReadAllText(Assert.Single(Directory.GetFiles(record.Folder))));
    }

    [Fact]
    public void WithoutTheNotesOfWindows_NothingIsKnown_AndNothingIsDone()
    {
        // A folder that only points to another place, as when somebody has moved their documents to a second disk that way.
        var (there, here) = (Path.Combine(_folder, "Annan disk"), Path.Combine(_folder, "Music"));
        Put(Path.Combine(there, "a.txt"), "a");
        using (var make = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("cmd.exe", $"/c mklink /J \"{here}\" \"{there}\"") { CreateNoWindow = true, UseShellExecute = false, RedirectStandardOutput = true })!) make.WaitForExit();
        var trail = Begin(null, here);
        Step(trail, "rm Music/a.txt", () => File.Delete(Path.Combine(there, "a.txt")));
        var record = trail.End();
        Assert.Equal((0, 0, true), (record.Changes.Count, record.Left, record.IsBlind));
        Directory.Delete(here);

        var drive = Path.GetPathRoot(_folder)!;
        var end = FileIndex.NotesEnd(drive)!.Value;
        Assert.NotNull(FileIndex.Notes(drive, end));
        // They have been begun anew since, or what is asked for is no longer there.
        Assert.Null(FileIndex.Notes(drive, (end.Id + 1, end.End)));
        Assert.Null(FileIndex.Notes(drive, (end.Id, 8)));
        Assert.Null(FileIndex.NotesEnd(@"\\server\share"));
    }

    [Fact]
    public void AFileThatIsOpenElsewhere_IsLeftForLater()
    {
        OnDesktop("Öppen.txt", "old");
        OnDesktop("Stängd.txt", "old");
        var trail = Begin();
        Step(trail, "mv Öppen.txt Stängd.txt ../Documents", () => { foreach (var n in new[] { "Öppen.txt", "Stängd.txt" }) File.Move(D(n), Path.Combine(_documents, n)); });
        var record = trail.End();
        UndoOutcome came;
        using (new FileStream(Path.Combine(_documents, "Öppen.txt"), FileMode.Open, FileAccess.Read, FileShare.Read)) came = new Undoing(record, ToBin).Run(default);
        Assert.Equal((1, 0, 1), (came.Done, came.Theirs, came.Rest.Count));
        Assert.Equal("Put back: 1. Not reached: 1. A program may have them open: close it and say “undo the last job”.", PlainWords.Undone(came));
        Assert.Equal((1, 0, 0), Undo(record with { Changes = came.Rest }));
        Assert.Equal(2, Directory.GetFiles(_desktop).Length);
    }

    [Fact]
    public void AJob_IsUndone_AndGoneOnWith_OnlyTheLastPartIs()
    {
        var own = Path.Combine(_folder, "Windfall", "En film");
        var other = Put(Path.Combine(_folder, "Windfall", "Annat jobb", "klart.txt"), "another job");
        Directory.CreateDirectory(own);
        var trail = Begin(own);
        Step(trail, "node build.js", () => Put(Path.Combine(own, "delar", "1.txt"), "part"));
        Step(trail, "node more.js", () => Put(Path.Combine(own, "film.txt"), "film"));
        var first = trail.End();
        Assert.Equal("New:2 left:0", Kinds(first));
        _store.Keep(first);

        trail = Begin(own);
        Step(trail, "node shorter.js film.txt", () => { File.WriteAllText(Path.Combine(own, "film.txt"), "shorter"); Put(Path.Combine(own, "ny.txt"), "x"); });
        var second = trail.End();
        Assert.Equal("New:1 Contents:1 left:0", Kinds(second));
        _store.Keep(second);
        Undo(_store.Latest()!);
        _store.Drop(second.Folder);
        Assert.Equal("film", File.ReadAllText(Path.Combine(own, "film.txt")));
        Undo(_store.Latest()!);
        Assert.Empty(Directory.GetFileSystemEntries(own));
        Assert.True(File.Exists(other));
    }

    [Fact]
    public void WhatIsKept_IsThrownAwayAgain()
    {
        foreach (var name in new[] { "a.txt", "b.txt" }) OnDesktop(name, "a");
        File.SetAttributes(D("a.txt"), FileAttributes.ReadOnly);
        for (var i = 0; i < 7; i++)
        {
            var trail = Begin();
            Step(trail, "sed a.txt b.txt", () => { File.SetAttributes(D("a.txt"), FileAttributes.Normal); OnDesktop("a.txt", $"a{i}"); File.SetAttributes(D("a.txt"), FileAttributes.ReadOnly); });
            var record = trail.End();
            // Only what is needed: nothing happened to the other one.
            Assert.Single(Directory.GetFiles(record.Folder));
            _store.Keep(record with { At = DateTimeOffset.Now.AddDays(i < 6 ? 0 : -4) });
        }
        File.SetAttributes(D("a.txt"), FileAttributes.Normal);
        // The one from four days ago is gone already, and so are the oldest of those from today.
        Assert.Equal(5, Directory.GetDirectories(Kept).Length);
        Assert.Equal("a4", File.ReadAllText(_store.Latest()!.Changes[0].Kept!));
        // The space is counted from the files that are there.
        using (var file = File.Create(Path.Combine(_store.Latest()!.Folder, "0"))) file.SetLength((2L << 30) + 1);
        _store.Tidy();
        Assert.Null(_store.Latest());
        Assert.Empty(Directory.GetDirectories(Kept));

        Directory.CreateDirectory(Path.Combine(Kept, "left over from a crash"));
        var again = new UndoStore(Kept);
        Assert.Empty(Directory.GetDirectories(Kept));
        var last = Begin();
        Step(last, "sed b.txt", () => OnDesktop("b.txt", "new"));
        again.Keep(last.End());
        again.Clear();
        Assert.Null(again.Latest());
        Assert.Empty(Directory.GetDirectories(Kept));
    }

    [Fact]
    public void NothingIsUndone_WhenNothingWasChanged_AndNothingIsLookedAt_WhenNoStepCouldChangeAFile()
    {
        OnDesktop("a.txt", "a");
        var trail = Begin();
        Step(trail, "ls Desktop", () => { });
        var record = trail.End();
        Assert.Equal((0, 0, false), (record.Changes.Count, record.Left, record.IsBlind));

        trail = Begin(null, @"\\no such computer\that takes long to look at");
        trail.Saw(new StepSeen("1", false, """{"actions":[{"kind":"ClickId"}]}"""));
        OnDesktop("b.txt", "the user's");
        trail.Saw(new StepSeen("1", false, "", IsOver: true));
        Assert.Equal((0, 0, false), (trail.End() is var none ? (none.Changes.Count, none.Left, none.IsBlind) : default));
    }

    private static UndoRecord Some(int back, int fresh, int left) => new("Sort my desktop", DateTimeOffset.Now, "",
        [.. Enumerable.Repeat(UndoKind.Back, back).Concat(Enumerable.Repeat(UndoKind.New, fresh)).Select(k => new UndoChange(k, @"C:\x", @"C:\y", new FileKey(1, 1)))], left);

    [Fact]
    public void TheQuestion_IsShort_InEveryLanguage()
    {
        var asked = PlainWords.AskUndo(Some(14, 2, 1));
        Assert.Equal(("Undo “Sort my desktop”?", "Undo it", false), (asked.Text, asked.Yes, asked.IsSerious));
        Assert.Equal(["14 things go back to how they were. 2 new things go to the recycle bin.", "1 thing is left as it is: it may be yours, or there is no copy of it."], asked.Why.Split('\n'));
        Assert.Equal("14 saker blir som de var.", PlainWords.AskUndo(Some(14, 0, 0), "sv").Why);
        foreach (var language in QuestionWords.Languages)
        {
            var (one, many, pack) = (PlainWords.AskUndo(Some(1, 1, 1), language).Why, PlainWords.AskUndo(Some(2, 3, 4), language).Why, QuestionWords.For(language));
            Assert.Equal(("111", 2), (string.Concat(one.Where(char.IsDigit)), one.Split('\n').Length));
            Assert.Equal(("234", 2), (string.Concat(many.Where(char.IsDigit)), many.Split('\n').Length));
            Assert.DoesNotContain("{", one + many + PlainWords.AskUndo(Some(1, 1, 1), language).Text);
            // Two buttons that say the same cannot be told apart.
            Assert.NotEqual(pack.Cancel, pack.Undo.Yes);
        }
    }

    [Fact]
    public void ItIsNotBegun_WhileAnythingIsGoingOn()
    {
        Assert.Null(PlainWords.WhyNoUndo(Some(1, 0, 2), isWorking: false, isTrying: false));
        Assert.StartsWith("Windfall is still working.", PlainWords.WhyNoUndo(Some(1, 0, 0), isWorking: true, isTrying: false));
        Assert.Equal("Windfall is set to do nothing now", PlainWords.WhyNoUndo(Some(1, 0, 0), isWorking: false, isTrying: true));
        Assert.Equal("There is nothing left to undo", PlainWords.WhyNoUndo(null, isWorking: false, isTrying: false));
        Assert.StartsWith("Files were changed, but it may have been you", PlainWords.WhyNoUndo(Some(0, 0, 1), isWorking: false, isTrying: false));
        Assert.Contains("since you did \"Sort my files\", they have had Windfall undo part of it.", AssistantPrompt.Undone("Sort my files", isAll: false));
        Assert.StartsWith("Windows could not tell", PlainWords.WhyNoUndo(Some(0, 0, 0) with { IsBlind = true }, isWorking: false, isTrying: false));
    }

    [Theory]
    [InlineData("Undo that", SpokenCommands.UndoThat)]
    [InlineData("Undo what you did, please", SpokenCommands.UndoLast)]
    [InlineData("Undo the last job", SpokenCommands.UndoLast)]
    [InlineData("Ångra det", SpokenCommands.UndoThat)]
    [InlineData("Kan du ångra det du gjorde", SpokenCommands.UndoLast)]
    [InlineData("Ångra senaste jobbet", SpokenCommands.UndoLast)]
    [InlineData("Mach das bitte rückgängig", null)]
    [InlineData("Mach rückgängig, was du gemacht hast", SpokenCommands.UndoLast)]
    [InlineData("Undo", "undo")]
    [InlineData("Ångra", "undo")]
    public void WhatIsSaid_IsUnderstood(string said, string? meaning) => Assert.Equal(meaning, SpokenCommands.Meaning(said));

    [Theory]
    [InlineData("Undo that.", SpokenCommands.UndoThat, true)]
    [InlineData("Under that.", SpokenCommands.UndoThat, false)]
    [InlineData("Please under that.", SpokenCommands.UndoThat, false)]
    [InlineData("Hm, undo that.", SpokenCommands.UndoThat, true)]
    [InlineData("Oh no! Undo that.", SpokenCommands.UndoThat, true)]
    [InlineData("Actually, undo the last job.", SpokenCommands.UndoLast, true)]
    [InlineData("Nej, ångra det.", SpokenCommands.UndoThat, true)]
    [InlineData("Hm, under that.", SpokenCommands.UndoThat, false)]
    [InlineData("Do that.", null, false)]
    [InlineData("Under that table there is a cat.", null, false)]
    [InlineData("Put the title above the picture, and the date under that.", null, false)]
    [InlineData("Write to Anna that I am late, undo that.", null, false)]
    [InlineData("Don't undo that.", null, false)]
    [InlineData("Under the last job.", SpokenCommands.UndoLast, true)]
    [InlineData("Actually undo that.", SpokenCommands.UndoThat, true)]
    [InlineData("Oh wait undo that", SpokenCommands.UndoThat, true)]
    [InlineData("Hm, actually undo that.", SpokenCommands.UndoThat, true)]
    [InlineData("Non annullare questo.", null, false)]
    [InlineData("Non annulla questo.", null, false)]
    [InlineData("No deshacer eso.", null, false)]
    [InlineData("No deja todo como estaba.", null, false)]
    [InlineData("No dejes todo como estaba.", null, false)]
    [InlineData("Okay, write to Anna, undo that.", null, false)]
    [InlineData("Actually, undo that, please.", SpokenCommands.UndoThat, true)]
    [InlineData("Actually undo that, please.", SpokenCommands.UndoThat, true)]
    [InlineData("Wait, undo what you did, please.", SpokenCommands.UndoLast, true)]
    [InlineData("Nej, ångra det, tack.", SpokenCommands.UndoThat, true)]
    [InlineData("Hm, mach rückgängig, was du gemacht hast.", SpokenCommands.UndoLast, true)]
    [InlineData("Hm under that.", SpokenCommands.UndoThat, false)]
    [InlineData("Nej ångra det", SpokenCommands.UndoThat, true)]
    [InlineData("No under the table.", null, false)]
    [InlineData("Actually make it blue.", null, false)]
    [InlineData("Annuler ça.", SpokenCommands.UndoThat, true)]
    [InlineData("Ångra den.", SpokenCommands.UndoThat, true)]
    [InlineData("Ändra det.", null, false)]
    [InlineData("Ändra det du gjorde.", null, false)]
    [InlineData("Redo what you did.", null, false)]
    [InlineData("Under.", null, false)]
    [InlineData("Nej, under.", null, false)]
    [InlineData("No. Stop.", null, false)]
    [InlineData("Yes, do it.", null, false)]
    [InlineData("Hm.", null, false)]
    [InlineData("", null, false)]
    public void WhatIsToBeUndone_IsUnderstood_AlsoWhenItIsHeardWrong(string said, string? what, bool isSure) => Assert.Equal((what, isSure), SpokenCommands.WhatToUndo(said));

    [Fact]
    public void EveryLanguage_CanAskForBoth_AndUndoAloneIsStillTheProgramsOwn()
    {
        foreach (var language in SpokenCommands.Languages)
            foreach (var meaning in new[] { SpokenCommands.UndoThat, SpokenCommands.UndoLast })
            {
                Assert.NotEmpty(SpokenCommands.Saying(meaning, language));
                Assert.All(SpokenCommands.Saying(meaning, language), p => Assert.Equal(meaning, SpokenCommands.Meaning(p)));
            }
        // When Windfall has done nothing just now, both mean what they always did.
        foreach (var said in new[] { "undo", "undo that", "ångra", "ångra det", "annule ça" })
            Assert.Equal("Ctrl+Z", LocalIntentRouter.TryMatch(said, [], null)!.Steps[0].Keys);
    }

    [Fact]
    public void WhatCameOfIt_IsSaid_AndWrittenDownWithNothingAboutTheFiles()
    {
        var line = Activity.Tell(new AuditEntry(DateTimeOffset.UtcNow, "action_executed", "TieredLive", "", "", "Undone: 12 put back, 0 left, 1 not reached", true, ""));
        Assert.Equal((ActivityKind.Done, "Undone: 12 put back, 0 left, 1 not reached"), (line!.Kind, line.What));
        Assert.Equal("Put back: 3. Left as they are, for they have been changed since: 1.", PlainWords.Undone(new UndoOutcome(3, 1, [])));
    }

    [Fact]
    public void AnUndoThatIsStopped_GoesOnWhereItWas()
    {
        for (var i = 0; i < 6; i++) OnDesktop($"{i}.txt", $"number {i}");
        Put(D(@"Mapp\i den.txt"), "inside");
        var before = All();
        var trail = Begin();
        Step(trail, "python change.py Desktop", () =>
        {
            File.Move(D("0.txt"), D("t.txt")); File.Move(D("1.txt"), D("0.txt"));
            Directory.Move(D("Mapp"), D("Annan"));
            File.Move(D(@"Annan\i den.txt"), D(@"Annan\omdöpt.txt"));
            File.WriteAllText(D("2.txt"), "changed 2"); File.WriteAllText(D("3.txt"), "changed 3");
            File.Delete(D("4.txt")); File.Delete(D("5.txt"));
            Put(D("Ny.txt"), "new"); Put(D(@"Ny mapp\x.txt"), "new");
        });
        _store.Keep(trail.End());
        // It is stopped after each thing it puts back, and Windfall is started anew in between.
        var stops = 0;
        for (; stops < 40 && new UndoStore(Kept).Latest() is { } again; stops++)
        {
            using var stop = new CancellationTokenSource();
            var left = again.Changes.Count;
            var came = new Undoing(again, path => { stop.Cancel(); return ToBin(path); }).Run(stop.Token);
            Assert.Equal((left, 0), (came.Done + came.Rest.Count, came.Theirs));
            if (came.Rest.Count > 0) _store.Keep(again with { Changes = came.Rest }); else _store.Drop(again.Folder);
        }
        Assert.InRange(stops, 3, 12);
        Assert.Equal(before, All());
    }
}
