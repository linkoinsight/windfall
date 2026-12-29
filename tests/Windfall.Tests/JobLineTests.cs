using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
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
        foreach (var bad in new[] { "{", "null", "{}", """{"waiting":[null,{"title":"Page"}]}""" })
        {
            File.WriteAllText(LineFile, bad);
            await using var desk = Desk((_, _, _) => Task.CompletedTask);
            Assert.Empty(desk.Waiting);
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
            // The same plan gives nothing more for that somebody has signed in.
            before.LetLineGo(Worker.Id);
            Assert.True(before.IsHeld);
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
        line["hold"]!["until"] = DateTimeOffset.Now.AddMilliseconds(500).ToString("O");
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
        Assert.Contains("when what stopped the last one is mended", AssistantPrompt.AboutWork(desk, DateTimeOffset.Now));
        desk.LetLineGo("another");
        Assert.Null(desk.BeginNext());

        isSignedOut = false;
        desk.LetLineGo(Worker.Id);
        Assert.Equal("Page", desk.BeginNext()!.Title);
        await Until(() => ended == 2);
        Assert.Null(desk.Latest!.SignInTo);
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
    public void WhatAStopIsAbout_IsSaid()
    {
        Job Called(string title, JobState state = JobState.Waiting) => new(title, "It", "", DateTimeOffset.Now, state);
        var film = Called("Film", JobState.Working);
        Assert.Equal("Stopped “Film”. What was done is kept", PlainWords.Stopped(film, []));
        Assert.Equal("Stopped “Film”. What was done is kept. “Page” will not begin", PlainWords.Stopped(film, [Called("Page")]));
        Assert.Equal("Stopped “Film”. What was done is kept. 2 others will not begin", PlainWords.Stopped(film, [Called("Page"), Called("Song")]));
        Assert.Equal("Stopped. “Page” will not begin", PlainWords.Stopped(null, [Called("Page")]));

        Assert.Equal("Stop “Film”", PlainWords.InMenu(film, []));
        Assert.Equal("Stop “Film” · 1 waiting", PlainWords.InMenu(film, [Called("Page")]));
        // Nothing is worked on, and there is something to stop all the same.
        Assert.Equal("Do not begin “Page”", PlainWords.InMenu(film with { State = JobState.Done }, [Called("Page")]));
        Assert.Equal("Do not begin the 2 that wait", PlainWords.InMenu(null, [Called("Page"), Called("Song")]));
        Assert.Equal("Open “Film”", PlainWords.InMenu(film with { State = JobState.Done }, []));
        Assert.Equal("", PlainWords.InMenu(null, []));
    }
}
