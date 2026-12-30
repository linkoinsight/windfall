using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Undo;
using Windfall.Daemon;
using Xunit;

namespace Windfall.Tests;

/// <summary>What is asked for while something is being made: it waits for its turn, and nothing of it is lost.</summary>
public sealed partial class AssistantTests
{
    private string LineFile => Path.Combine(_folder, "data", "job.line.json");

    // One that works until it is let go, and says so when it has begun.
    private static Func<Actor, string, JsonObject, Task> Works(Func<Task> enough) => async (a, c, _) => { await enough(); a.Says(c, "Ready."); };

    [Fact]
    public async Task WhatIsAskedForMeanwhile_Waits_AndBeginsAfterThat_WithItsOwnWords()
    {
        List<Job> ended = [];
        var enough = new TaskCompletionSource();
        await using var desk = Desk(Works(() => enough.Task), ended.Add);
        Assert.Null(desk.Begin("Film", "Make a film", ["Make us a film"]));
        Assert.Null(desk.Begin("Page", "Make a page", ["and a page"]));
        Assert.Null(desk.Begin("Song", "Make a song", []));
        Assert.Equal("Film", desk.Latest!.Title);
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));
        // It has nothing to show yet, and gets its folder when it begins.
        Assert.Equal((JobState.Waiting, "", null), (desk.Waiting[0].State, desk.Waiting[0].Folder, desk.Waiting[0].Made));
        Assert.Single(Directory.GetDirectories(Path.Combine(_folder, "jobs")));
        // Not while another is being worked on.
        Assert.Null(desk.BeginNext());

        enough.SetResult();
        await Until(() => ended.Count == 1);
        Assert.Null(desk.Before);
        Assert.Equal("Page", desk.BeginNext()!.Title);
        Assert.Equal(("Film", "Page", true), (desk.Before!.Title, desk.Latest!.Title, desk.Latest.Folder.EndsWith("Page")));
        await Until(() => ended.Count == 2);
        // In a conversation of its own, where nothing is said of the one before it.
        Assert.Equal(2, _started.Count);
        var told = TextOf(_started[1].Sent("session/prompt").Single());
        Assert.Contains("\"and a page\"", told);
        Assert.DoesNotContain("film", told);
        Assert.Equal("Song", desk.BeginNext()!.Title);
        await Until(() => ended.Count == 3);
        Assert.Equal("Page", desk.Before!.Title);
        Assert.Null(desk.BeginNext());
    }

    [Fact]
    public async Task AskedForTwice_ItIsDoneOnce_AndThereIsAnEndToTheLine()
    {
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)));
        desk.Begin("Film", "Make a film", []);
        Assert.Null(desk.Begin("film", "Make a film", []));
        Assert.Empty(desk.Waiting);
        for (var i = 0; i < 2; i++) Assert.Null(desk.Begin("Page", " Make a page ", []));
        // The same name and something else is something else.
        Assert.Null(desk.Begin("Page", "Make another page", []));
        for (var i = 3; i <= JobDesk.MostWaiting; i++) Assert.Null(desk.Begin($"Song {i}", "Make a song", []));
        Assert.Equal(JobDesk.MostWaiting, desk.Waiting.Count);
        var why = desk.Begin("One more", "Make it", []);
        Assert.Contains("\"Film\" is being worked on", why);
        Assert.Contains("\"Song 5\"", why);
        Assert.Equal(JobDesk.MostWaiting, desk.Waiting.Count);
    }

    [Fact]
    public async Task WithItsTitle_OneInLineIsTold_AndTakenAway_WhileTheOtherGoesOn()
    {
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)), told: (_, _) => "injected");
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", ["a page"]);
        desk.Begin("Song", "Make a song", []);
        var stopping = desk.Stopping;
        Assert.Null(await desk.TellAsync("In blue", ["make that one blue"], "PAGE"));
        Assert.Equal("Make a page\nIn blue", desk.Waiting[0].Goal);
        Assert.Equal(["a page", "make that one blue"], desk.Waiting[0].Said!);
        Assert.Empty(desk.Latest!.Said!);

        var unknown = await desk.TellAsync("In blue", [], "Boat");
        Assert.Equal(unknown, desk.Stop("Boat"));
        foreach (var title in new[] { "Film", "Page", "Song" }) Assert.Contains($"\"{title}\"", unknown);

        Assert.Null(desk.Stop("page"));
        Assert.Equal(["Song"], desk.Waiting.Select(j => j.Title));
        Assert.False(stopping.IsCancellationRequested);
        // Without one it is about the one that is worked on, and the next is still there.
        Assert.Null(desk.Stop(null));
        Assert.True(stopping.IsCancellationRequested);
        Assert.Equal("Song", desk.BeginNext()!.Title);
        Assert.Null(desk.Stop("song"));
        Assert.Contains("Nothing is being worked on", desk.Stop(null));
    }

    [Fact]
    public async Task AStopOfTheirOwn_EmptiesTheLine_AlsoWhenNothingIsWorkedOn()
    {
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)));
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        Assert.True(desk.Stop());
        Assert.False(desk.Stop());
        Assert.Equal("Page", Assert.Single(desk.EmptyLine()).Title);
        Assert.Empty(desk.EmptyLine());
        Assert.Null(desk.BeginNext());
        await using var after = Desk(Works(() => Task.CompletedTask));
        Assert.Empty(after.Waiting);
    }

    [Fact]
    public async Task AStopIsUndone_TheSameOneGoesOn_AndThoseThatWaitedWaitAgain()
    {
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)));
        desk.Begin("Film", "Make a film", ["a film"]);
        desk.Begin("Page", "Make a page", ["a page"]);
        desk.Begin("Song", "Make a song", []);
        var folder = desk.Latest!.Folder;
        // Stopped before it has begun, on a computer that is busy, it never starts an assistant at all.
        await Until(() => _started.Count == 1 && _started[0].Sent("session/prompt").Any());
        StoppedWork Stop()
        {
            var gone = desk.EmptyLine();
            desk.Stop(null, out var stopped);
            return new StoppedWork(stopped, gone);
        }

        var what = Stop();
        var on = desk.TakeUpAgain(what);
        Assert.Equal(("Film", folder, true, null), (on!.Title, on.Folder, on.IsWorking, on.Ended));
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));
        Assert.Equal(["a page"], desk.Waiting[0].Said!);
        await Until(() => _started.Count == 2 && _started[1].Sent("session/prompt").Any());
        Assert.Contains("begun before, in " + folder, TextOf(_started[1].Sent("session/prompt").Single()));
        // A second press does nothing more.
        Assert.Null(desk.TakeUpAgain(what));
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));

        // Another has been begun since, and it is not taken from that.
        what = Stop();
        desk.Begin("Boat", "Make a boat", []);
        desk.Begin("Song", "Make a song", []);
        Assert.Null(desk.TakeUpAgain(what));
        Assert.Equal("Boat", desk.Latest!.Title);
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));

        // Two presses in a hurry, and the second one found nothing any more.
        what = Stop();
        what = what.And(Stop());
        Assert.Equal(("Boat", 2), (what.Job!.Title, what.Waiting.Count));
        Assert.Equal("Boat", desk.TakeUpAgain(what)!.Title);

        // Only one waited, and nothing was worked on.
        Stop();
        Assert.Null(desk.TakeUpAgain(new StoppedWork(null, what.Waiting)));
        Assert.Equal("Page", desk.BeginNext()!.Title);
    }

    [Fact]
    public async Task TheLine_IsThereAfterARestart_AndWhatIsOldIsNotBegunWithoutThem()
    {
        await using (var before = Desk(Works(() => Task.Delay(Timeout.Infinite))))
        {
            before.Begin("Film", "Make a film", []);
            before.Begin("Page", "Make a page", ["a page"]);
            before.Begin("Song", "Make a song", []);
        }
        var line = JsonNode.Parse(File.ReadAllText(LineFile))!;
        line["waiting"]![0]!["queuedAt"] = DateTimeOffset.Now.AddHours(-25).ToString("O");
        File.WriteAllText(LineFile, line.ToJsonString());

        var ended = 0;
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++);
        Assert.Equal("Film", desk.Interrupted!.Title);
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));
        Assert.Equal(["a page"], desk.Waiting[0].Said!);
        Assert.Equal("Song", desk.BeginNext()!.Title);
        await Until(() => ended == 1);
        Assert.Null(desk.BeginNext());
        Assert.Contains("start with the same title begins it", AssistantPrompt.AboutWork(desk, DateTimeOffset.Now));
        Assert.Contains("“Page” has waited for more than a day", PlainWords.AfterJob(desk.Latest!, desk, DateTimeOffset.Now));

        // They still want it, and what they said then is not lost.
        Assert.Null(desk.Begin("page", "The page", ["yes, the page"]));
        Assert.Empty(desk.Waiting);
        Assert.Equal(["a page", "yes, the page"], desk.Latest!.Said!);
        Assert.Equal("Make a page\nThe page", desk.Latest.Goal);
    }

    [Fact]
    public async Task ALineThatCannotBeRead_IsNone()
    {
        Directory.CreateDirectory(Path.GetDirectoryName(LineFile)!);
        foreach (var bad in new[] { "{", "null", "{}", """{"waiting":[null,{"title":"Page"}]}""", """{"before":{"title":"Film"}}""", """{"before":{"title":"Film","goal":"It","folder":"C:\\Film","answer":"","state":3}}""" })
        {
            File.WriteAllText(LineFile, bad);
            await using var desk = Desk((_, _, _) => Task.CompletedTask);
            Assert.Empty(desk.Waiting);
            // Nor is anything told of one that is not whole.
            Assert.Null(AssistantPrompt.AboutWork(desk, DateTimeOffset.Now));
        }
    }

    [Fact]
    public async Task APlanThatIsUsedUp_HoldsTheLine_UntilItGivesMore_AndARestartDoesNotForgetThat()
    {
        // Longer than a day, so that the time they were held does not make them old.
        var (anew, ended, due) = (DateTimeOffset.Now.AddDays(2), 0, 0);
        await using (var before = Desk((_, _, _) => Task.CompletedTask, _ => ended++, usedUp: () => new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = anew.ToString("O") } }))
        {
            before.Begin("Film", "Make a film", []);
            before.Begin("Page", "Make a page", []);
            await Until(() => ended == 1);
            Assert.True(before.IsHeld);
            Assert.Null(before.BeginNext());
            Assert.StartsWith("“Page” begins ", PlainWords.AfterJob(before.Latest!, before, DateTimeOffset.Now));
            Assert.Contains($"The next one begins {anew.ToLocalTime().ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture)}", AssistantPrompt.AboutWork(before, DateTimeOffset.Now));
        }

        await using (var after = Desk((_, _, _) => Task.CompletedTask, due: () => due++))
        {
            Assert.True(after.IsHeld);
            Assert.Null(after.BeginNext());
            await Task.Delay(300);
            Assert.Equal(0, due);
        }

        var line = JsonNode.Parse(File.ReadAllText(LineFile))!;
        line["heldUntil"] = DateTimeOffset.Now.AddMilliseconds(500).ToString("O");
        line["waiting"]![0]!["queuedAt"] = DateTimeOffset.Now.AddDays(-2).ToString("O");
        File.WriteAllText(LineFile, line.ToJsonString());
        await using var later = Desk((_, _, _) => Task.CompletedTask, due: () => due++);
        Assert.Null(later.BeginNext());
        await Until(() => due > 0);
        Assert.False(later.IsHeld);
        Assert.Equal("Page", later.BeginNext()!.Title);
        // The clock stands still again.
        due = 0;
        await Task.Delay(300);
        Assert.Equal(0, due);
    }

    [Fact]
    public async Task OneThatLeavesThemTheRestOfTheirPlan_DoesNotLeaveItToTheNextOne()
    {
        var ended = 0;
        await using var desk = Desk(async (a, c, p) =>
        {
            if (!TextOf(p).Contains("Make a film")) { a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "Half of it is done.");
        }, _ => ended++, told: (_, _) => "injected", plan: () => Plan(Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        Assert.Equal((JobState.Done, true), (desk.Latest!.State, desk.IsHeld));
        Assert.Null(desk.BeginNext());
        // Another assistant has another plan.
        desk.LetLineGo();
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended == 2);
        Assert.False(desk.IsHeld);
    }

    [Fact]
    public async Task WithoutASignIn_TheLineWaitsForThatOne()
    {
        var (ended, isSignedOut) = (0, true);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => isSignedOut);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        Assert.Equal((JobState.Failed, Worker.Id), (desk.Latest!.State, desk.Latest.SignInTo));
        Assert.Contains("“Page” waits until that is mended", PlainWords.AfterJob(desk.Latest, desk, DateTimeOffset.Now));
        Assert.Contains("start with the same title begins one", AssistantPrompt.AboutWork(desk, DateTimeOffset.Now));
        Assert.Null(desk.BeginNext());

        // Signed in, somebody has to say so. One press is enough for all that wait.
        isSignedOut = false;
        desk.Begin("Song", "Make a song", []);
        await Until(() => ended == 2);
        Assert.Equal((null, false), (desk.Latest!.SignInTo, desk.IsHeld));
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended == 3);
    }

    [Fact]
    public async Task AStopIsUndone_AlsoForTheOneThatWaitedForSomebodyToSignIn()
    {
        var (ended, isSignedOut) = (0, true);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => isSignedOut);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        var gone = desk.EmptyLine();
        desk.Stop(null, out var stopped);
        Assert.Null(stopped);
        Assert.Null(desk.TakeUpAgain(new StoppedWork(stopped, gone)));
        Assert.Equal((JobState.Failed, "Page"), (desk.Latest!.State, desk.Waiting.Single().Title));
        isSignedOut = false;
        Assert.True(desk.SignedIn(Worker.Id));
        await Until(() => ended == 2);
        Assert.Equal(("Film", JobState.Done), (desk.Latest!.Title, desk.Latest.State));
    }

    [Fact]
    public async Task WhenItIsKnownThatSomebodyHasSignedIn_TheOneThatNeededItGoesOn_AndThenTheLine_WithoutAPress()
    {
        var (ended, isSignedOut) = (0, true);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => isSignedOut);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        // To another one is no help.
        Assert.False(desk.SignedIn("another"));
        Assert.Equal((true, false), (desk.IsHeld, desk.IsWorking));
        isSignedOut = false;
        Assert.True(desk.SignedIn(Worker.Id));
        Assert.Equal(("Film", false), (desk.Latest!.Title, desk.IsHeld));
        await Until(() => ended == 2);
        Assert.Equal((JobState.Done, "Page"), (desk.Latest.State, desk.BeginNext()?.Title));
        await Until(() => ended == 3);
        // It answers each time they talk, and that begins nothing anew.
        Assert.False(desk.SignedIn(Worker.Id));
    }

    [Fact]
    public async Task ThatSomebodyHasSignedIn_BeginsNothingTheyHaveStopped_AndNothingOldBeforeTheLine()
    {
        var ended = 0;
        await using (var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => true))
        {
            desk.Begin("Film", "Make a film", []);
            await Until(() => ended == 1);
            desk.Stop();
            Assert.True(desk.SignedIn(Worker.Id));
            Assert.Equal((false, false), (desk.IsWorking, desk.IsHeld));
            desk.Begin("Song", "Make a song", []);
            desk.Begin("Page", "Make a page", []);
            await Until(() => ended == 2);
        }
        var memo = Path.Combine(_folder, "data", "job.json");
        var job = JsonNode.Parse(File.ReadAllText(memo))!;
        job["ended"] = DateTimeOffset.Now.AddHours(-25).ToString("O");
        File.WriteAllText(memo, job.ToJsonString());
        await using var after = Desk(Works(() => Task.Delay(Timeout.Infinite)));
        Assert.True(after.SignedIn(Worker.Id));
        Assert.False(after.IsWorking);
        Assert.Equal("Page", after.BeginNext()!.Title);
    }

    /// <summary>With the button on its card, or by saying so. Which of the two comes first is not to matter.</summary>
    [Fact]
    public async Task ThatSomebodyHasSignedIn_LetsTheLineGo_AlsoWhenTheOneThatNeededItHasBeenTriedAgainBeforeThat()
    {
        var (ended, isSignedOut) = (0, true);
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)), _ => ended++, needsSignIn: () => isSignedOut);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        isSignedOut = false;
        Assert.True(desk.GoOn());
        // It goes on already, so there is nothing more to begin and nothing to tell.
        Assert.False(desk.SignedIn(Worker.Id));
        Assert.Equal((false, "Film"), (desk.IsHeld, desk.Latest!.Title));
        Assert.Null(desk.Stop("Film"));
        Assert.Equal("Page", desk.BeginNext()?.Title);
    }

    [Fact]
    public async Task SignedInToOneTheyDoNotUseAnyMore_NothingGoesOn()
    {
        var ended = 0;
        await using (var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => true))
        {
            desk.Begin("Film", "Make a film", []);
            await Until(() => ended == 1);
        }
        await using var after = Desk(Works(() => Task.CompletedTask), who: Worker with { Id = "another" });
        Assert.Equal(Worker.Id, after.Latest!.SignInTo);
        Assert.False(after.SignedIn(Worker.Id));
        Assert.False(after.IsWorking);
    }

    [Fact]
    public async Task ThatSomebodyHasSignedIn_LeavesThemTheRestOfTheirPlan()
    {
        var ended = 0;
        // When it begins anew is known for one and not for the other. An answer to something they ask shows nothing about either.
        foreach (var anew in new DateTimeOffset?[] { DateTimeOffset.Now.AddDays(3), null })
        {
            await using var desk = Desk(async (a, c, _) => { await Until(() => a.Sent("_session/steering").Length == 1); a.Says(c, "Half of it is done."); }, _ => ended++, told: (_, _) => "injected", plan: () => Plan(Limit("Week", 81, anew)));
            var before = ended;
            desk.Begin("Film", "Make a film", []);
            desk.Begin("Page", "Make a page", []);
            await Until(() => ended > before);
            Assert.False(desk.SignedIn(Worker.Id));
            Assert.True(desk.IsHeld);
            Assert.Null(desk.BeginNext());
        }
    }

    [Fact]
    public async Task AStopThatWasOnlyForTheTalk_HoldsNoJob_AndOneThatStoppedAJobDoes_UntilItIsOver()
    {
        var (ended, isStopped, enough) = (0, false, new TaskCompletionSource());
        var stop = new JobStop(() => isStopped);
        await using var desk = Desk(Works(() => enough.Task), _ => ended++, whyNot: () => stop.Holds ? "Stopped." : null);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        desk.Begin("Song", "Make a song", []);
        // Until it is known what it was about, nothing begins.
        isStopped = true;
        Assert.True(stop.Holds);
        stop.IsForTalk(() => desk.IsWorking);
        // Then what is told of the film may take the place of "Stopped", for nothing waits for the button there.
        Assert.False(stop.Holds);
        enough.SetResult();
        await Until(() => ended == 1);
        Assert.Equal("Page", desk.BeginNext()?.Title);
        await Until(() => ended == 2);

        // The next one is about the job.
        stop.Reset();
        Assert.True(stop.Holds);
        Assert.Null(desk.BeginNext());
        Assert.False(desk.GoOn());
        // Nor does anything begin right after a stop when no job was going on.
        stop.IsForTalk(() => desk.IsWorking);
        Assert.Null(desk.BeginNext());
        isStopped = false;
        Assert.Equal("Song", desk.BeginNext()!.Title);
    }

    [Fact]
    public async Task ThePressOfAButton_BeginsThatOne_WhateverHoldsTheOthers_AndNoOtherInItsPlace()
    {
        var ended = 0;
        await using var desk = Desk((_, _, _) => Task.CompletedTask, _ => ended++, usedUp: () => new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = DateTimeOffset.Now.AddDays(2).ToString("O") } });
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        desk.Begin("Song", "Make a song", []);
        Assert.Null(desk.Next);
        await Until(() => ended == 1);
        var page = desk.Next!;
        Assert.Equal("Begin “Page” now", PlainWords.ToBegin(page));
        // What is said of it meanwhile does not make it another one.
        Assert.Null(await desk.TellAsync("In blue", [], "Page"));
        Assert.Equal("Make a page\nIn blue", desk.BeginNext(page)!.Goal);
        await Until(() => ended == 2);
        Assert.Null(desk.BeginNext(page));
        Assert.True(desk.IsHeld);
        Assert.Equal(["Song"], desk.Waiting.Select(j => j.Title));
        Assert.Equal("", PlainWords.ToBegin(null));
    }

    [Fact]
    public async Task WhileEverythingIsStopped_NothingBegins_HoweverItIsAskedFor()
    {
        var (ended, why) = (0, (string?)null);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, whyNot: () => why);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        why = "Everything is stopped.";
        await Until(() => ended == 1);
        Assert.Null(desk.Next);
        Assert.Null(desk.BeginNext());
        Assert.Null(desk.BeginNext(desk.Waiting[0]));
        Assert.False(desk.GoOn());
        Assert.Equal(why, desk.Begin("Page", "Make a page", []));
        Assert.Equal(why, desk.Begin("Song", "Make a song", []));
        Assert.Equal(why, await desk.TellAsync("In blue", []));
        // To say more about one that waits begins nothing.
        Assert.Null(await desk.TellAsync("In blue", [], "Page"));
        Assert.Equal((false, 1), (desk.IsWorking, _started.Count));

        // And nothing of it is lost.
        why = null;
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended == 2);
    }

    /// <summary>The power can go between two files, and a file can be kept from being written.</summary>
    [Fact]
    public async Task OneThatHasBegun_IsNotInLineAfterARestart_WhateverWasWrittenLast()
    {
        var ended = 0;
        string line;
        await using (var before = Desk(Works(() => Task.CompletedTask), _ => ended++))
        {
            before.Begin("Film", "Make a film", []);
            before.Begin("Page", "Make a page", []);
            await Until(() => ended == 1);
            line = File.ReadAllText(LineFile);
            // With more said about it than stands there.
            before.Begin("Page", "In blue", ["the page, in blue"]);
            Assert.Empty(JsonNode.Parse(File.ReadAllText(LineFile))!["waiting"]!.AsArray());
            await Until(() => ended == 2);
        }
        foreach (var state in new[] { JobState.Working, JobState.Done })
        {
            var job = JsonNode.Parse(File.ReadAllText(Path.Combine(_folder, "data", "job.json")))!;
            job["state"] = (int)state;
            File.WriteAllText(Path.Combine(_folder, "data", "job.json"), job.ToJsonString());
            File.WriteAllText(LineFile, line);
            await using var after = Desk(Works(() => Task.CompletedTask));
            Assert.Equal("Page", after.Latest!.Title);
            Assert.Empty(after.Waiting);
        }
    }

    [Fact]
    public async Task WhatWasBegunAndWhatWasStopped_IsToldByTheOneThatDidIt()
    {
        await using var desk = Desk(Works(() => Task.Delay(Timeout.Infinite)));
        Assert.Null(desk.Begin("Film", "Make a film", [], out var begun));
        Assert.Equal("Film", begun!.Title);
        Assert.Null(desk.Begin("Page", "Make a page", [], out begun));
        Assert.Null(begun);
        desk.Begin("Song", "Make a song", []);
        // Out of the line, nothing that is worked on is stopped.
        Assert.Null(desk.Stop("Page", out var stopped));
        Assert.Null(stopped);
        Assert.Null(desk.Stop(null, out stopped));
        Assert.Equal(("Film", JobState.Stopped), (stopped!.Title, stopped.State));
        desk.BeginNext();
        // The one that has ended is not mistaken for the one that has begun since.
        Assert.NotNull(desk.Stop("Film", out stopped));
        Assert.Null(stopped);
        Assert.True(desk.IsWorking);
    }

    /// <summary>The assistant thinks for a while about what they said, and the next one begins by itself.</summary>
    [Fact]
    public async Task WhatWasSaidOfOneThatHasEnded_NeitherReachesNorStopsTheNext()
    {
        var (ended, enough) = (0, new TaskCompletionSource());
        await using var desk = Desk(async (a, c, p) => { await (TextOf(p).Contains("Make a film") ? enough.Task : Task.Delay(Timeout.Infinite)); a.Says(c, "Ready."); }, _ => ended++, told: (_, _) => "injected");
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        var film = desk.Latest!;
        enough.SetResult();
        await Until(() => ended == 1);
        Assert.Equal("Page", desk.BeginNext()!.Title);
        var stopping = desk.Stopping;
        var why = desk.Stop(null, out var stopped, film);
        Assert.StartsWith("Nothing was told or stopped: \"Film\" has ended, and \"Page\" has begun since.", why);
        Assert.Equal(why, await desk.TellAsync("Make it shorter", ["make the film shorter"], about: film));
        Assert.Equal((null, false, 0), (stopped, stopping.IsCancellationRequested, desk.Latest!.Said!.Count));

        // With its title there is no doubt.
        Assert.Null(desk.Stop("Page", out stopped, film));
        Assert.Equal("Page", stopped!.Title);
    }

    /// <summary>Whether it had heard it or not.</summary>
    [Theory]
    [InlineData("injected")]
    [InlineData("promptRequired")]
    public async Task OneThatEndsWhileItIsTold_LeavesNothingOfThatToTheNext(string outcome)
    {
        var (ended, enough) = (0, new TaskCompletionSource());
        JobDesk desk = null!;
        await using var _ = desk = Desk(async (a, c, p) => { await (TextOf(p).Contains("Make a film") ? enough.Task : Task.Delay(Timeout.Infinite)); a.Says(c, "Ready."); }, _ => ended++, told: (_, _) =>
        {
            enough.TrySetResult();
            SpinWait.SpinUntil(() => ended == 1, TimeSpan.FromSeconds(20));
            desk.BeginNext();
            return outcome;
        });
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await desk.TellAsync("Make it shorter", ["make the film shorter"]);
        Assert.Equal("Page", desk.Latest!.Title);
        Assert.Empty(desk.Latest.Said!);
        Assert.Single(_started.SelectMany(a => a.Sent("_session/steering")));
    }

    /// <summary>The internet can be gone for half a night.</summary>
    [Fact]
    public async Task WhenItCannotBeReached_TheSameOneIsTriedAgain_AndTheOthersKeepTheirPlaces()
    {
        var (tries, ended, heard, isLined) = (0, new List<string>(), new List<string>(), new TaskCompletionSource());
        await using var desk = Desk(async (a, c, _) => { await isLined.Task; if (++tries < 9) a.Dispose(); else a.Says(c, "Ready."); }, job => ended.Add($"{job.Title}: {job.State}"), heard: heard);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        desk.Begin("Song", "Make a song", []);
        isLined.SetResult();
        await Until(() => ended.Count == 1);
        Assert.Equal((9, "Film: Done"), (tries, ended[0]));
        Assert.Contains(heard, h => h.StartsWith("Resting until") && h.Contains("tried again then"));
        Assert.Equal(["Page", "Song"], desk.Waiting.Select(j => j.Title));
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended.Count == 2);
        Assert.Equal("Page: Done", ended[1]);
    }

    [Fact]
    public async Task WhileItCannotBeReached_AWordOfTheirsIsEnoughToTryAtOnce()
    {
        var (ended, isThere, isLined) = (0, false, new TaskCompletionSource());
        await using var desk = Desk(async (a, c, _) => { await isLined.Task; if (isThere) a.Says(c, "Ready."); else a.Dispose(); }, _ => ended++, pause: TimeSpan.FromMinutes(1));
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        isLined.SetResult();
        await Until(() => desk.IsResting);
        Assert.Equal((0, "Page"), (ended, desk.Waiting.Single().Title));
        isThere = true;
        Assert.Null(await desk.TellAsync("Try again", ["it is back, try again"]));
        await Until(() => ended == 1);
        Assert.Equal(("Film", JobState.Done), (desk.Latest!.Title, desk.Latest.State));
    }

    [Fact]
    public async Task OneThatFailsForAReasonOfItsOwn_HoldsNobodyUp()
    {
        var (ended, heard, isLined) = (0, new List<string>(), new TaskCompletionSource());
        await using var desk = Desk(async (a, c, p) =>
        {
            await isLined.Task;
            if (!TextOf(p).Contains("Make a film")) { a.Says(c, "Ready."); return; }
            a.Tell(c, Call("1", kind: "execute"));
            a.Dispose();
        }, _ => ended++, heard: heard);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        isLined.SetResult();
        await Until(() => ended == 1);
        Assert.Equal((JobState.Failed, false), (desk.Latest!.State, desk.IsHeld));
        Assert.DoesNotContain(heard, h => h.Contains("Resting until"));
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended == 2);
        Assert.Equal(JobState.Done, desk.Latest.State);
    }

    [Fact]
    public async Task WhatTheyLetOneGoBeyond_StaysTheirs_WhenThatIsDone_AndWhenAnotherWas()
    {
        var ended = 0;
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("Make a film") && ended == 0) await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "Ready.");
        }, _ => ended++, told: (_, _) => "injected", plan: () => Plan(Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        Assert.True(desk.IsHeld);
        Assert.True(desk.GoOn());
        await Until(() => ended == 2);
        Assert.Null(desk.BeginNext());
        // Over before anybody has looked at the plan.
        desk.Begin("Song", "Make a song", []);
        await Until(() => ended == 3);
        Assert.Equal((JobState.Done, true), (desk.Latest!.State, desk.IsHeld));
        Assert.Null(desk.BeginNext());
        Assert.Equal(["Page"], desk.Waiting.Select(j => j.Title));
    }

    [Fact]
    public async Task WhatWasInTheWayOfAnEarlierTry_SaysNothingAboutTheEnd()
    {
        var (tries, ended, week) = (0, 0, DateTimeOffset.Now.AddDays(3));
        // Used up for a moment, and after that it stops to leave them the rest of the week.
        await using var desk = Desk(async (a, c, _) => { await Until(() => a.Sent("_session/steering").Length > 0); a.Says(c, "Half of it is done."); }, _ => ended++, told: (_, _) => "injected",
            plan: () => Plan(Limit("Week", 81, week)), usedUp: () => tries++ == 0 ? new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = DateTimeOffset.Now.AddMilliseconds(50).ToString("O") } } : null);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        Assert.Equal(2, tries);
        Assert.True(desk.HeldUntil > week.AddMinutes(-1));
        Assert.Null(desk.BeginNext());
    }

    [Fact]
    public async Task AskedToTryAtOnce_AndDone_ItLeavesNothingInTheWay()
    {
        var (tries, ended) = (0, 0);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, usedUp: () => tries++ == 0 ? new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = DateTimeOffset.Now.AddHours(1).ToString("O") } } : null);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => desk.IsResting);
        Assert.Null(await desk.TellAsync("There is more of it now", ["try again now"]));
        await Until(() => ended == 1);
        Assert.False(desk.IsHeld);
        Assert.Equal("Page", desk.BeginNext()!.Title);
    }

    [Fact]
    public async Task ToTryAgain_LetsTheLineGoToo()
    {
        var (ended, isSignedOut) = (0, true);
        await using var desk = Desk(Works(() => Task.CompletedTask), _ => ended++, needsSignIn: () => isSignedOut);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        isSignedOut = false;
        Assert.True(desk.GoOn());
        await Until(() => ended == 2);
        // It is the same one, and none was before it.
        Assert.Equal((JobState.Done, null, false), (desk.Latest!.State, desk.Before, desk.IsHeld));
        Assert.Equal("Page", desk.BeginNext()!.Title);
    }

    [Fact]
    public async Task WhoeverTalksWithThem_KnowsOfAllOfIt()
    {
        var (ended, enough) = (0, new TaskCompletionSource());
        await using var desk = Desk(async (a, c, p) => { if (!TextOf(p).Contains("Make a film")) await enough.Task; a.Says(c, "Ready."); }, _ => ended++);
        Assert.Null(AssistantPrompt.AboutWork(desk, DateTimeOffset.Now));
        desk.Begin("Film", "Make a film", []);
        await Until(() => ended == 1);
        desk.Begin("Page", "Make a page", []);
        desk.Begin("Song", "Make a song", []);
        var told = AssistantPrompt.AboutWork(desk, DateTimeOffset.Now)!.Split('\n');
        Assert.Equal("WORK IN THE BACKGROUND (desktop_job)", told[0]);
        Assert.StartsWith("\"Page\" has been going on", told[1]);
        Assert.StartsWith("Before that: \"Film\" was finished", told[2]);
        Assert.Equal(["Waiting for their turn, in this order:", "- \"Song\": Make a song"], told[3..]);
        Assert.Equal("Now working on “Page”.", PlainWords.AfterJob(desk.Before!, desk, DateTimeOffset.Now));
        Assert.Equal("", PlainWords.AfterJob(desk.Latest!, desk, DateTimeOffset.Now));
        // Nobody goes on with one that another has begun after.
        desk.Stop();
        Assert.EndsWith("tell makes it go on.", AssistantPrompt.AboutWork(desk.Latest, DateTimeOffset.Now));
        Assert.DoesNotContain("tell makes", AssistantPrompt.AboutWork(desk.Latest, DateTimeOffset.Now, isBefore: true));
        // After a day only what waits is left to tell of.
        Assert.DoesNotContain("Film", AssistantPrompt.AboutWork(desk, DateTimeOffset.Now.AddHours(25)));
    }

    [Fact]
    public async Task ThatItCanBeUndone_IsPromisedOnlyWhenItWouldBeDone()
    {
        var ended = 0;
        await using var desk = Desk(async (a, c, p) => { if (!TextOf(p).Contains("Make a film")) await Task.Delay(Timeout.Infinite); a.Says(c, "Ready."); }, _ => ended++);
        desk.Begin("Film", "Make a film", []);
        desk.Begin("Page", "Make a page", []);
        await Until(() => ended == 1);
        var (film, now) = (desk.Latest!, DateTimeOffset.Now);
        UndoRecord Changed(string folder) => new("Film", now, folder, [new UndoChange(UndoKind.New, "a", "a", default)], 0);
        const string promise = "undo the last job";
        Assert.Equal("", PlainWords.EndOf(film, desk, null, null, isTrying: false, now));
        Assert.Contains(promise, PlainWords.EndOf(film, desk, Changed("1"), Changed("1"), isTrying: false, now));
        // Another request has changed something since, or Windfall is set to do nothing.
        foreach (var end in new[] { PlainWords.EndOf(film, desk, Changed("1"), Changed("2"), isTrying: false, now), PlainWords.EndOf(film, desk, Changed("1"), Changed("1"), isTrying: true, now) })
            Assert.Equal("Files of your own were changed too.", end);
        desk.BeginNext();
        Assert.Equal("Files of your own were changed too.\n\nNow working on “Page”.", PlainWords.EndOf(film, desk, Changed("1"), Changed("1"), isTrying: false, now));
    }

    /// <summary>Everything can be stopped, or a question come up, on the way to where it is shown.</summary>
    [Fact]
    public async Task WhatCannotBeShownNow_IsKeptUntilItCan()
    {
        var (looks, told) = (0, 0);
        // It may, and on the thread that shows it no longer. Then it may not for a while.
        bool May() => ++looks is not (2 or 3);
        await App.WhenItMayAsync(May, asked => Task.FromResult(asked()), () => told++);
        Assert.Equal((5, 1), (looks, told));
    }

    [Fact]
    public void WhatAStopIsAbout_IsSaid()
    {
        Job Called(string title, JobState state = JobState.Waiting) => new(title, "It", "", DateTimeOffset.Now, state);
        var film = Called("Film", JobState.Working);
        Assert.Equal("Stopped “Film”. What was done is kept", PlainWords.Stopped(new StoppedWork(film, [])));
        Assert.Equal("Stopped “Film”. What was done is kept. “Page” will not begin", PlainWords.Stopped(new StoppedWork(film, [Called("Page")])));
        Assert.Equal("Stopped “Film”. What was done is kept. 2 others will not begin", PlainWords.Stopped(new StoppedWork(film, [Called("Page"), Called("Song")])));
        Assert.Equal("Stopped. “Page” will not begin", PlainWords.Stopped(new StoppedWork(null, [Called("Page")])));

        Assert.Equal("Stop “Film”", PlainWords.InMenu(film, []));
        Assert.Equal("Stop “Film” · 1 waiting", PlainWords.InMenu(film, [Called("Page")]));
        // Nothing is worked on, and there is something to stop all the same.
        Assert.Equal("Do not begin “Page”", PlainWords.InMenu(film with { State = JobState.Done }, [Called("Page")]));
        Assert.Equal("Do not begin the 2 that wait", PlainWords.InMenu(null, [Called("Page"), Called("Song")]));
        Assert.Equal("Open “Film”", PlainWords.InMenu(film with { State = JobState.Done }, []));
        Assert.Equal("", PlainWords.InMenu(null, []));
    }
}
