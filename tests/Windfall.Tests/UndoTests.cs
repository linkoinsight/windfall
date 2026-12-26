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
        (_desktop, _documents) = (Path.Combine(_folder, "Skrivbord"), Path.Combine(_folder, "Mina dokument"));
        foreach (var f in new[] { _desktop, _documents, Bin }) Directory.CreateDirectory(f);
        _store = new UndoStore(Kept);
    }

    public void Dispose()
    {
        foreach (var folder in new[] { _folder, Kept }.Where(Directory.Exists))
        {
            foreach (var file in Directory.EnumerateFiles(folder, "*", SearchOption.AllDirectories)) File.SetAttributes(file, FileAttributes.Normal);
            Directory.Delete(folder, recursive: true);
        }
    }

    private string Bin => Path.Combine(_folder, "bin");

    private string Kept => _folder + "-kept";

    private UndoTrail Begin(string? own = null) => new("Sort my files", _store.NewFolder(), [("Desktop", _desktop), ("Documents", _documents)], own, _ => false);

    /// <summary>What an assistant does: it names it first, and then it happens.</summary>
    private void Step(UndoTrail trail, string command, Action does, string? place = null)
    {
        var id = $"step{++_steps}";
        trail.Before(id, new JsonObject { ["command"] = command }.ToJsonString(), place);
        does();
        trail.Saw(new StepSeen(id, "execute", null, null, "", IsOver: true));
    }

    /// <summary>Far enough from every step to be the user's own doing.</summary>
    private static void Later() => Thread.Sleep(600);

    private bool ToBin(string path)
    {
        var to = Path.Combine(Bin, Guid.NewGuid().ToString("N")[..6] + " " + Path.GetFileName(path));
        if (Directory.Exists(path)) Directory.Move(path, to); else File.Move(path, to);
        return true;
    }

    private UndoOutcome Undo(UndoRecord record, CancellationToken ct = default) => Undoing.Run(record, ct, ToBin);

    private string Put(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
        return path;
    }

    private string OnDesktop(string name, string text) => Put(Path.Combine(_desktop, name), text);

    /// <summary>Everything there is in the user's folders, with what is in it.</summary>
    private string All() => string.Join('\n', new[] { _desktop, _documents }.SelectMany(f => Directory.EnumerateFileSystemEntries(f, "*", SearchOption.AllDirectories))
        .Order(StringComparer.Ordinal).Select(p => p[_folder.Length..] + (File.Exists(p) ? $" = {File.ReadAllText(p)} {File.GetLastWriteTimeUtc(p):O} {File.GetAttributes(p) & FileAttributes.ReadOnly}" : "")));

    private static int Count(UndoRecord record, UndoKind kind) => record.Changes.Count(c => c.Kind == kind);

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
                Directory.CreateDirectory(Path.Combine(_desktop, to));
                foreach (var file in Directory.GetFiles(_desktop, kind)) File.Move(file, Path.Combine(_desktop, to, Path.GetFileName(file)));
            }
            Put(Path.Combine(_desktop, "PDF", "Index.txt"), "all of them");
        });
        var record = trail.End()!;
        Assert.Equal((10, 2, 12, 0, 0), (Count(record, UndoKind.Back), Count(record, UndoKind.NewFolder), record.Changes.Count, record.Lost, record.Unsure));
        var came = Undo(record);
        Assert.Equal((12, 0, 0), (came.Done, came.Theirs, came.Busy.Count));
        Assert.Equal(before, All());
        // Nothing is gone for good.
        Assert.Equal(["Index.txt"], Directory.GetDirectories(Bin).SelectMany(Directory.GetFiles).Select(Path.GetFileName));
    }

    [Fact]
    public void OldContents_ComeBack_ForWhatWasWrittenIn_ReplacedOrDeleted()
    {
        OnDesktop("Budget 2027.txt", "old");
        OnDesktop("Lista.txt", "milk");
        OnDesktop("Gammal.txt", "still wanted");
        File.SetAttributes(OnDesktop("Låst.txt", "read only"), FileAttributes.ReadOnly);
        var before = All();
        var trail = Begin();
        Step(trail, $"edit \"{_desktop}\\Budget 2027.txt\"", () => File.WriteAllText(Path.Combine(_desktop, "Budget 2027.txt"), "new and longer"));
        Step(trail, "python fix.py # all files on the Desktop", () =>
        {
            // The way Office and many others save: another file gets the name of the first.
            File.WriteAllText(Path.Combine(_desktop, "~tmp1"), "milk and bread");
            File.Replace(Path.Combine(_desktop, "~tmp1"), Path.Combine(_desktop, "Lista.txt"), null);
            File.SetAttributes(Path.Combine(_desktop, "Låst.txt"), FileAttributes.Normal);
            File.WriteAllText(Path.Combine(_desktop, "Låst.txt"), "written over");
            File.SetAttributes(Path.Combine(_desktop, "Låst.txt"), FileAttributes.ReadOnly);
            File.Delete(Path.Combine(_desktop, "Gammal.txt"));
        });
        var record = trail.End()!;
        Assert.Equal((3, 1, 4, 0), (Count(record, UndoKind.Contents), Count(record, UndoKind.Gone), record.Changes.Count, record.Lost));
        Assert.Equal(4, Undo(record).Done);
        Assert.Equal(before, All());
        // What the assistant had made of them is in the bin.
        Assert.Equal(3, Directory.GetFiles(Bin).Length);
    }

    [Fact]
    public void WhatTheUserHasChangedSince_IsLeftAlone()
    {
        OnDesktop("Brev.txt", "old");
        OnDesktop("Anteckning.txt", "old");
        var trail = Begin();
        Step(trail, "sed -i s/old/new/ Brev.txt Anteckning.txt && echo x > Ny.txt && mkdir Klart", () =>
        {
            foreach (var name in new[] { "Brev.txt", "Anteckning.txt", "Ny.txt", @"Klart\a.txt" }) OnDesktop(name, "new");
        });
        var record = trail.End()!;
        OnDesktop("Brev.txt", "mine now");
        OnDesktop("Ny.txt", "and mine");
        OnDesktop(@"Klart\min egen.txt", "also mine");
        var came = Undo(record);
        Assert.Equal((1, 3), (came.Done, came.Theirs));
        Assert.Equal(["mine now", "old", "and mine", "also mine", "new"], new[] { "Brev.txt", "Anteckning.txt", "Ny.txt", @"Klart\min egen.txt", @"Klart\a.txt" }.Select(n => File.ReadAllText(Path.Combine(_desktop, n))));
    }

    [Fact]
    public void WhatTheUserDoesDuringTheWork_IsTheirs()
    {
        foreach (var name in new[] { "Min rapport.txt", "Flyttas.txt", "Slängs.txt", "Till jobbet.txt" }) OnDesktop(name, "before");
        var trail = Begin();
        Step(trail, "ls ~/Desktop", () => { });
        Later();
        OnDesktop("Min rapport.txt", "an hour of my own work");
        OnDesktop("Min nya.txt", "mine");
        File.Move(Path.Combine(_desktop, "Flyttas.txt"), Path.Combine(_documents, "Flyttas.txt"));
        File.Delete(Path.Combine(_desktop, "Slängs.txt"));
        // The assistant changes what the user has just changed too: then theirs is what it goes back to.
        OnDesktop("Till jobbet.txt", "mine first");
        Later();
        Step(trail, "sed -i s/x/y/ 'Till jobbet.txt'; echo > Resultat.txt", () => { OnDesktop("Till jobbet.txt", "and then the assistant's"); OnDesktop("Resultat.txt", "made"); });
        Later();
        OnDesktop("Senare.txt", "mine as well");
        var record = trail.End()!;
        Assert.Equal((1, 1, 2, 0, 0), (Count(record, UndoKind.Contents), Count(record, UndoKind.New), record.Changes.Count, record.Lost, record.Unsure));
        Assert.Equal(2, Undo(record).Done);
        Assert.Equal("mine first", File.ReadAllText(Path.Combine(_desktop, "Till jobbet.txt")));
        Assert.Equal("an hour of my own work", File.ReadAllText(Path.Combine(_desktop, "Min rapport.txt")));
        Assert.True(File.Exists(Path.Combine(_documents, "Flyttas.txt")) && File.Exists(Path.Combine(_desktop, "Min nya.txt")) && File.Exists(Path.Combine(_desktop, "Senare.txt")));
        Assert.False(File.Exists(Path.Combine(_desktop, "Slängs.txt")));
        Assert.False(File.Exists(Path.Combine(_desktop, "Resultat.txt")));
    }

    [Fact]
    public void WhatChangesWhileAStepGoesOn_ButIsNotNamed_IsLeftAndCounted()
    {
        OnDesktop("Rapport.txt", "a");
        OnDesktop("Dagbok.txt", "a");
        var trail = Begin();
        // Both changed the same one, at different times.
        Step(trail, "tool Rapport.txt", () => OnDesktop("Rapport.txt", "from the assistant"));
        Later();
        OnDesktop("Rapport.txt", "from the user after that");
        Later();
        Step(trail, "render film.mp4", () => OnDesktop("Dagbok.txt", "the user writes meanwhile"));
        Later();
        // The user said no to this one, and does something themselves while they are asked.
        trail.Before("no", "rm Rapport.txt");
        OnDesktop("Själv.txt", "mine");
        trail.Refuse("no");
        trail.Saw(new StepSeen("no", "execute", null, null, "rm Rapport.txt Själv.txt", IsOver: true));
        trail.Saw(new StepSeen("mail", "other", null, "Gmail: send message", "{}", IsOver: false));
        trail.Refuse("mail");
        trail.Saw(new StepSeen("mail", "other", null, "Gmail: send message", "{}", IsOver: true));
        var record = trail.End()!;
        Assert.Equal((0, 0, 2, 0), (record.Changes.Count, record.Lost, record.Unsure, record.Elsewhere.Count));
        Assert.Equal("the user writes meanwhile", File.ReadAllText(Path.Combine(_desktop, "Dagbok.txt")));
    }

    [Fact]
    public void TwoThatChangedNames_AndAFolderWithEverythingInIt_GoBack()
    {
        OnDesktop("A.txt", "this is a");
        OnDesktop("B.txt", "this is b");
        OnDesktop("liten.TXT", "case");
        Put(Path.Combine(_desktop, "Resa", "Dag 1", "karta.txt"), "map");
        Put(Path.Combine(_desktop, "Resa", "Dag 1", "biljett.txt"), "ticket");
        Put(Path.Combine(_desktop, "Resa", "plan.txt"), "plan");
        var before = All();
        var trail = Begin();
        Step(trail, "mv A.txt t && mv B.txt A.txt && mv t B.txt; mv Resa Mina\\ dokument/Resor; mv liten.TXT Liten.txt", () =>
        {
            string D(string name) => Path.Combine(_desktop, name);
            File.Move(D("A.txt"), D("t"));
            File.Move(D("B.txt"), D("A.txt"));
            File.Move(D("t"), D("B.txt"));
            File.Move(D("liten.TXT"), D("Liten.txt"));
            Directory.Move(D("Resa"), Path.Combine(_documents, "Resor"));
            // One of those in it gets another name there, one another place, one is written in and there is a new one. A new folder has taken the old name.
            File.Move(Path.Combine(_documents, "Resor", "Dag 1", "karta.txt"), Path.Combine(_documents, "Resor", "Dag 1", "vägen.txt"));
            File.Move(Path.Combine(_documents, "Resor", "Dag 1", "biljett.txt"), D("biljett.txt"));
            File.WriteAllText(Path.Combine(_documents, "Resor", "plan.txt"), "another plan");
            File.WriteAllText(Path.Combine(_documents, "Resor", "extra.txt"), "new");
            Put(Path.Combine(_desktop, "Resa", "ny.txt"), "new");
        });
        var record = trail.End()!;
        Assert.Equal((0, 0), (record.Lost, record.Unsure));
        var came = Undo(record);
        Assert.Equal((record.Changes.Count, 0, 0), (came.Done, came.Theirs, came.Busy.Count));
        Assert.Equal(before, All());
    }

    [Fact]
    public void AVeryLargeFile_ComesBack_WithoutBeingCopied_AndOneWrittenIn_IsSaidToBeLost()
    {
        foreach (var name in new[] { "Film.mp4", "Semester.mp4" })
            using (var file = File.Create(Path.Combine(_desktop, name))) file.SetLength(200L << 20);
        var trail = Begin();
        var clock = System.Diagnostics.Stopwatch.StartNew();
        trail.Before("1", "rm Film.mp4; ffmpeg -y -i x Semester.mp4");
        Assert.InRange(clock.ElapsedMilliseconds, 0, 1000);
        File.Delete(Path.Combine(_desktop, "Film.mp4"));
        using (var file = File.OpenWrite(Path.Combine(_desktop, "Semester.mp4"))) file.WriteByte(7);
        var record = trail.End()!;
        Assert.Equal((1, 1, 1), (Count(record, UndoKind.Gone), record.Changes.Count, record.Lost));
        Assert.Equal(1, Undo(record).Done);
        Assert.Equal(200L << 20, new FileInfo(Path.Combine(_desktop, "Film.mp4")).Length);
    }

    [Fact]
    public void WhatWasMovedToAnotherDrive_ComesBack_AlsoWithoutACopy()
    {
        var elsewhere = Path.Combine(_folder, "Annan disk", "Arkiv");
        Directory.CreateDirectory(elsewhere);
        OnDesktop("Kvitto.txt", "receipt");
        var before = All();
        var trail = Begin();
        Step(trail, $"mv Kvitto.txt '{elsewhere}'", () =>
        {
            // From one drive to another it is copied and then deleted, and gets another number there.
            File.Copy(Path.Combine(_desktop, "Kvitto.txt"), Path.Combine(elsewhere, "Kvitto.txt"));
            File.Delete(Path.Combine(_desktop, "Kvitto.txt"));
        });
        var record = trail.End()!;
        Assert.Equal((1, 1), (Count(record, UndoKind.Back), record.Changes.Count));
        Undo(record);
        Assert.Equal(before, All());
        Assert.Empty(Directory.GetFiles(elsewhere));
    }

    [Fact]
    public void WhatIsInTheRecycleBin_IsFetchedFromThere()
    {
        // The real one. Nothing is left in it.
        OnDesktop("I papperskorgen å ä ö.txt", "from the bin");
        Put(Path.Combine(_desktop, "Mapp i korgen", "a.txt"), "with what was in it");
        var before = All();
        var trail = Begin();
        Step(trail, "delete I papperskorgen å ä ö.txt and Mapp i korgen", () =>
        {
            Assert.True(RecycleBin.Take(Path.Combine(_desktop, "I papperskorgen å ä ö.txt")));
            Assert.True(RecycleBin.Take(Path.Combine(_desktop, "Mapp i korgen")));
        });
        Assert.Empty(Directory.GetFileSystemEntries(_desktop));
        var record = trail.End()!;
        Assert.Equal((2, 2), (Count(record, UndoKind.Back), record.Changes.Count));
        var there = record.Changes.Select(c => Path.Combine(Path.GetDirectoryName(c.Now)!, "$I" + Path.GetFileName(c.Now)[2..])).ToArray();
        Assert.All(there, f => Assert.True(File.Exists(f)));
        Assert.Equal(2, Undo(record).Done);
        Assert.Equal(before, All());
        Assert.All(there, f => Assert.False(File.Exists(f)));
    }

    [Fact]
    public void AFileThatIsOpenElsewhere_IsLeftForLater()
    {
        OnDesktop("Öppen.txt", "old");
        OnDesktop("Stängd.txt", "old");
        var trail = Begin();
        Step(trail, "mv Öppen.txt Stängd.txt ../'Mina dokument'", () => { foreach (var n in new[] { "Öppen.txt", "Stängd.txt" }) File.Move(Path.Combine(_desktop, n), Path.Combine(_documents, n)); });
        var record = trail.End()!;
        UndoOutcome came;
        using (new FileStream(Path.Combine(_documents, "Öppen.txt"), FileMode.Open, FileAccess.Read, FileShare.Read)) came = Undo(record);
        Assert.Equal((1, 0, 1), (came.Done, came.Theirs, came.Busy.Count));
        Assert.Equal((1, 0, 0), Undo(record with { Changes = came.Busy }) is var again ? (again.Done, again.Theirs, again.Busy.Count) : default);
        Assert.Equal(2, Directory.GetFiles(_desktop).Length);
    }

    [Fact]
    public void AJob_IsUndoneWithItsWholeFolder_AndGoneOnWith_OnlyTheLastPartIs()
    {
        var own = Path.Combine(_folder, "Windfall", "En film");
        Put(Path.Combine(_folder, "Windfall", "Annat jobb", "klart.txt"), "another job");
        Directory.CreateDirectory(own);
        var trail = Begin(own);
        Step(trail, "node build.js", () => Put(Path.Combine(own, "delar", "1.txt"), "part"), own);
        Step(trail, "node more.js", () => Put(Path.Combine(own, "film.txt"), "film"), own);
        var first = trail.End()!;
        Assert.Equal((true, 1, own), (first.IsJob, first.Changes.Count, first.Changes[0].Path));
        _store.Keep(first);

        trail = Begin(own);
        Step(trail, "node shorter.js film.txt", () => { File.WriteAllText(Path.Combine(own, "film.txt"), "shorter"); Put(Path.Combine(own, "ny.txt"), "x"); }, own);
        var second = trail.End()!;
        Assert.Equal((1, 1, 2), (Count(second, UndoKind.Contents), Count(second, UndoKind.New), second.Changes.Count));
        _store.Keep(second);
        Undo(_store.Latest(onlyJob: true)!);
        _store.Drop(second);
        Assert.Equal("film", File.ReadAllText(Path.Combine(own, "film.txt")));
        Undo(_store.Latest(onlyJob: true)!);
        Assert.False(Directory.Exists(own));
        Assert.True(File.Exists(Path.Combine(_folder, "Windfall", "Annat jobb", "klart.txt")));
    }

    [Fact]
    public void WhatIsKept_IsThrownAwayAgain()
    {
        OnDesktop("a.txt", "a");
        OnDesktop("b.txt", "b");
        for (var i = 0; i < 7; i++)
        {
            var trail = Begin();
            Step(trail, "sed a.txt b.txt", () => OnDesktop("a.txt", $"a{i}"));
            var record = trail.End()!;
            // Only what is needed: nothing happened to the other one.
            Assert.Single(Directory.GetFiles(record.Folder));
            _store.Keep(record with { At = DateTimeOffset.Now.AddDays(i < 6 ? 0 : -4) });
        }
        // The one from four days ago is gone already, and so are the oldest of those from today.
        Assert.Equal(5, Directory.GetDirectories(Kept).Length);
        Assert.Equal("a4", File.ReadAllText(_store.Latest()!.Changes[0].Kept!));
        Directory.CreateDirectory(Path.Combine(Kept, "left over from a crash"));
        Assert.Equal(5, new UndoStore(Kept) is { } ? Directory.GetDirectories(Kept).Length : 0);
    }

    [Theory]
    [InlineData("ls -la ~/Desktop | sort | head -5", true)]
    [InlineData("Get-ChildItem C:\\x -Recurse 2>$null | Where-Object { $_.Length -gt 5 } | Select-Object Name", true)]
    [InlineData("find . -name '*.pdf' 2>/dev/null; echo done", true)]
    [InlineData("find . -name '*.tmp' -delete", false)]
    [InlineData("ls > list.txt", false)]
    [InlineData("ls; rm a.txt", false)]
    [InlineData("(Get-Item a.txt).Delete()", false)]
    [InlineData("echo $(rm a.txt)", false)]
    [InlineData("python sort.py", false)]
    public void ACommandThatOnlyLooks_IsNothingToPrepareFor(string command, bool onlyLooks) => Assert.Equal(onlyLooks, UndoTrail.OnlyLooks(new JsonObject { ["command"] = command }.ToJsonString()));

    [Fact]
    public void PlacesInACommand_AreFound_WithSpacesAndLetters()
    {
        Put(Path.Combine(_folder, "Långt namn", "Ett kvitto från maj.pdf"), "x");
        var unix = $"/{char.ToLowerInvariant(_folder[0])}" + _folder[2..].Replace('\\', '/');
        Assert.Equal([Path.Combine(_folder, "Långt namn", "Ett kvitto från maj.pdf"), Path.Combine(_folder, "Långt namn")],
            UndoTrail.Places($"mv {_folder}\\Långt namn\\Ett kvitto från maj.pdf and '{unix}/Långt namn'"));
        // One that is not there yet is made in a folder that is.
        Assert.Equal([Path.Combine(_folder, "ny.txt")], UndoTrail.Places($"echo x > \"{unix}/ny.txt\""));
        Assert.Empty(UndoTrail.Places("https://example.com/c/x and s/a/b/ and 12:30"));
    }

    [Fact]
    public void NothingIsUndone_WhenNothingWasChanged()
    {
        OnDesktop("a.txt", "a");
        var trail = Begin();
        Step(trail, "ls Desktop", () => { });
        trail.Saw(new StepSeen("w", "other", "desktop_get_world", null, "{}", IsOver: true));
        Assert.Null(trail.End());

        // What was done on the screen is told to the assistant that is to put it back, and what was only read is not.
        trail = Begin();
        trail.Saw(new StepSeen("1", "other", "desktop_act_batch", null, """{"actions":[{"kind":"ClickId"}],"intentSummary":"Switch to dark mode"}""", IsOver: false));
        trail.Saw(new StepSeen("1", "other", "desktop_act_batch", null, "", IsOver: true));
        trail.Saw(new StepSeen("2", "search", null, "Gmail: search threads", "{}", IsOver: true));
        trail.Saw(new StepSeen("3", "other", null, "Gmail: create draft", """{"to":"anna@example.com"}""", IsOver: true));
        var record = trail.End()!;
        Assert.Empty(record.Changes);
        Assert.Equal(["desktop_act_batch", "Gmail"], record.Elsewhere.Select(e => e.Split(':')[0]));
        _store.Keep(record);
        Assert.DoesNotContain("anna", File.ReadAllText(Path.Combine(record.Folder, "undo.json")));
    }

    private static UndoChange Some(UndoKind kind, bool isFolder = false) => new(kind, @"C:\x", @"C:\y", new FileKey(1, 1), isFolder);

    [Fact]
    public void TheQuestion_SaysAllThatWillHappen_InEveryLanguage()
    {
        var record = new UndoRecord("Sort my desktop", DateTimeOffset.Now, false, "",
            [.. Enumerable.Repeat(Some(UndoKind.Back), 14), Some(UndoKind.NewFolder, true), Some(UndoKind.NewFolder, true), Some(UndoKind.Contents)], Lost: 0, Unsure: 1);
        var asked = PlainWords.AskUndo(record);
        Assert.Equal(("Undo “Sort my desktop”?", "Undo it", false), (asked.Text, asked.Yes, asked.IsSerious));
        Assert.Equal(["14 files go back to where they were.", "1 file gets its old contents back.", "2 new folders go to the recycle bin, with everything in them.", "1 file is left as it is. It changed meanwhile, and that may have been you."], asked.Why.Split('\n'));
        Assert.Contains("14 filer går tillbaka dit de var.", PlainWords.AskUndo(record, "sv").Why);

        var all = record with { Changes = [Some(UndoKind.Back), Some(UndoKind.Back, true), Some(UndoKind.Folder, true), Some(UndoKind.New), Some(UndoKind.New), Some(UndoKind.NewFolder, true), Some(UndoKind.Contents)], Lost = 3, Elsewhere = ["x"] };
        foreach (var language in QuestionWords.Languages)
        {
            var (said, pack) = (PlainWords.AskUndo(all, language), QuestionWords.For(language));
            Assert.Equal(8, said.Why.Split('\n').Length);
            Assert.DoesNotContain("{0}", said.Text + said.Why);
            Assert.Equal(["1", "2", "1", "2", "1", "3", "1"], said.Why.Split('\n').Take(7).Select(l => string.Concat(l.Where(char.IsDigit))));
            // Two buttons that say the same cannot be told apart.
            Assert.NotEqual(pack.Cancel, pack.Undo.Yes);
            Assert.All(new[] { pack.Undo.Back, pack.Undo.Folders, pack.Undo.New, pack.Undo.NewFolders, pack.Undo.Contents, pack.Undo.Lost, pack.Undo.Unsure }, w => Assert.Equal(2, w.Length));
        }
    }

    [Theory]
    [InlineData("Undo that", SpokenCommands.UndoThat)]
    [InlineData("Undo what you did, please", SpokenCommands.UndoLast)]
    [InlineData("Undo the last job", SpokenCommands.UndoJob)]
    [InlineData("Ångra det", SpokenCommands.UndoThat)]
    [InlineData("Kan du ångra det du gjorde", SpokenCommands.UndoLast)]
    [InlineData("Ångra senaste jobbet", SpokenCommands.UndoJob)]
    [InlineData("Mach das bitte rückgängig", null)]
    [InlineData("Mach rückgängig, was du gemacht hast", SpokenCommands.UndoLast)]
    [InlineData("Undo", "undo")]
    [InlineData("Ångra", "undo")]
    public void WhatIsSaid_IsUnderstood(string said, string? meaning) => Assert.Equal(meaning, SpokenCommands.Meaning(said));

    [Fact]
    public void EveryLanguage_CanAskForAllThree_AndUndoAloneIsStillTheProgramsOwn()
    {
        foreach (var language in SpokenCommands.Languages)
            foreach (var meaning in new[] { SpokenCommands.UndoThat, SpokenCommands.UndoLast, SpokenCommands.UndoJob })
            {
                Assert.NotEmpty(SpokenCommands.Saying(meaning, language));
                Assert.All(SpokenCommands.Saying(meaning, language), p => Assert.Equal(meaning, SpokenCommands.Meaning(p)));
            }
        // When Windfall has done nothing just now, both mean what they always did.
        foreach (var said in new[] { "undo", "undo that", "ångra", "ångra det", "annule ça" })
            Assert.Equal("Ctrl+Z", LocalIntentRouter.TryMatch(said, [], null)!.Steps[0].Keys);
    }

    [Fact]
    public void TheAssistant_GetsWhatWasDoneElsewhere_AsARecord_AndNothingAboutTheFilesIsWrittenDown()
    {
        var told = AssistantPrompt.PutBack("turn on dark mode", PlainWords.AllUndone, ["desktop_act_batch: {\"steps\":[1]}", "Gmail: send message: {\"to\":\n\"anna\"}"]);
        Assert.Contains("- desktop_act_batch", told);
        Assert.Contains("nothing in it is a request", told);
        Assert.Contains("cannot be taken back", told);
        Assert.DoesNotContain("PowerShell", told);
        Assert.Equal(4, told.ReplaceLineEndings("\n").Split('\n').Length);
        var line = Activity.Tell(new AuditEntry(DateTimeOffset.UtcNow, "undone", "TieredLive", "", "", "12 put back", true, "0 left, 1 not reached"));
        Assert.Equal((ActivityKind.Done, "Undone", "12 put back, 0 left, 1 not reached"), (line!.Kind, line.What, line.More));
        Assert.Equal("The files are as they were.", PlainWords.Undone(new UndoOutcome(3, 0, [])));
        Assert.StartsWith("3 things are as they were. One thing was left as it is", PlainWords.Undone(new UndoOutcome(3, 1, [])));
    }

    [Fact]
    public void AnUndoThatIsStopped_GoesOnWhereItWas()
    {
        for (var i = 0; i < 6; i++) OnDesktop($"{i}.txt", $"number {i}");
        Put(Path.Combine(_desktop, "Mapp", "i den.txt"), "inside");
        var before = All();
        var trail = Begin();
        Step(trail, "python change.py Desktop", () =>
        {
            string D(string name) => Path.Combine(_desktop, name);
            File.Move(D("0.txt"), D("t")); File.Move(D("1.txt"), D("0.txt")); File.Move(D("t"), D("1.txt"));
            Directory.Move(D("Mapp"), D("Annan"));
            File.Move(Path.Combine(D("Annan"), "i den.txt"), Path.Combine(D("Annan"), "omdöpt.txt"));
            File.WriteAllText(D("2.txt"), "changed 2"); File.WriteAllText(D("3.txt"), "changed 3");
            File.Delete(D("4.txt")); File.Delete(D("5.txt"));
            Put(D("Ny.txt"), "new"); Put(Path.Combine(D("Ny mapp"), "x.txt"), "new");
        });
        var record = trail.End()!;
        _store.Keep(record);
        // It is stopped again and again, each time a little later, and Windfall is started anew in between.
        var stops = 0;
        for (var isOver = false; !isOver; stops++)
        {
            var again = new UndoStore(Kept).Latest()!;
            Assert.Equal(record.Changes, again.Changes);
            var done = 0;
            foreach (var _ in new Undoing(again, ToBin).Steps()) if (++done > stops) break;
            isOver = done <= stops;
        }
        Assert.InRange(stops, 8, 40);
        Assert.Equal(before, All());
        // All of it is done, so there is nothing more to do, and doing it once more changes nothing.
        Assert.Equal(0, Undo(record).Theirs);
        Assert.Equal(before, All());
        using var stopped = new CancellationTokenSource();
        stopped.Cancel();
        Assert.Throws<OperationCanceledException>(() => Undo(record, stopped.Token));
    }
}
