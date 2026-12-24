using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Ipc;
using Windfall.Core.Languages;
using Xunit;

namespace Windfall.Tests;

/// <summary>Work in the background, held with the same made-up assistant.</summary>
public sealed partial class AssistantTests
{
    private static readonly Assistant Worker = Someone with { Judges = "auto" };

    private JobDesk Desk(Func<Actor, string, JsonObject, Task> play, Action<Job>? ended = null, Func<Actor, JsonObject, string>? told = null, bool takesRules = true, JsonNode? modes = null,
        Func<string, OutsideStep, CancellationToken, Task<bool>>? mayDo = null, TimeSpan? pause = null) =>
        new("Windfall.Mcp.exe", Path.Combine(_folder, "jobs"), Path.Combine(_folder, "data", "job.json"), () => new AssistantChoice(null, null, null), _ => Worker, (_, _) =>
        {
            var actor = new Actor(async (a, p) => { await play(a, p["sessionId"]!.ToString(), p); return EndTurn.DeepClone(); }, null) { Told = told, TakesRules = takesRules, Modes = modes };
            _started.Add(actor);
            return actor.Line;
        }, pause ?? TimeSpan.FromMilliseconds(1)) { Ended = ended, MayDo = mayDo, MayJudge = () => true };

    [Fact]
    public async Task AJob_IsDoneInAFolderOfItsOwn_AndToldWhenItIsFinished()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk((a, c, _) =>
        {
            a.Says(c, "Looking at how others do it.", "1");
            a.Tell(c, Call("1", kind: "search", title: "Search"));
            a.Says(c, "The film is ready.", "2");
            return Task.CompletedTask;
        }, finished.SetResult);

        Assert.Null(desk.Begin("A film: about us?", "Make a film about us"));
        var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(5));

        Assert.Equal((JobState.Done, "The film is ready."), (job.State, job.Answer));
        Assert.Equal(Path.Combine(_folder, "jobs", "A film about us"), job.Folder);
        Assert.True(Directory.Exists(job.Folder));
        Assert.Contains("Make a film about us", TextOf(_started[0].Sent("session/prompt")[0]));
        Assert.Contains(job.Folder, TextOf(_started[0].Sent("session/prompt")[0]));
        // Its tools know what it is for, and so does it.
        var opened = _started[0].Sent("session/new")[0];
        Assert.Equal(job.Folder, opened["cwd"]!.ToString());
        Assert.Equal("Work", opened["mcpServers"]![0]!["env"]!.AsArray().Single(e => e!["name"]!.ToString() == WindfallTools.RoleVariable)!["value"]!.ToString());
        Assert.Contains("NOTES.md", opened.ToJsonString());

        // The next one of the same name does not get mixed up with it.
        Assert.Null(desk.Begin("A film: about us?", "And another one"));
        Assert.EndsWith("A film about us 2", desk.Latest!.Folder);
    }

    [Fact]
    public async Task WhatIsSaidAboutAJob_ReachesItWhileItWorks_AndAfterwards()
    {
        var (working, enough) = (new TaskCompletionSource(), new TaskCompletionSource());
        var ended = 0;
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("Make a film")) { working.SetResult(); await enough.Task; }
            a.Says(c, "Ready.");
        }, _ => ended++, told: (_, _) => "injected");
        desk.Begin("Film", "Make a film");
        await working.Task.WaitAsync(TimeSpan.FromSeconds(5));
        Assert.Contains("one job at a time", desk.Begin("Other", "Something else"));

        Assert.Null(await desk.TellAsync("Use a warmer voice"));
        Assert.Contains("Use a warmer voice", _started[0].Sent("_session/steering").Single().ToJsonString());
        enough.SetResult();
        await Until(() => ended == 1);

        Assert.Null(await desk.TellAsync("Make it shorter"));
        await Until(() => ended == 2);
        // The same conversation, which still knows what it has made.
        Assert.Single(_started);
        Assert.Single(_started[0].Sent("session/new"));
        Assert.Contains("Make it shorter", TextOf(_started[0].Sent("session/prompt")[1]));
    }

    [Fact]
    public async Task AJobThatLosesItsAssistant_GoesOnWhereItWas_AndOneThatNeverWorksIsGivenUp()
    {
        var finished = new TaskCompletionSource<Job>();
        await using (var desk = Desk(async (a, c, p) =>
        {
            if (_started.Count == 1) { await Task.Delay(60); a.Dispose(); return; }
            a.Says(c, "Ready.");
        }, finished.SetResult))
        {
            desk.Begin("Film", "Make a film");
            Assert.Equal(JobState.Done, (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).State);
            Assert.Equal(2, _started.Count);
            Assert.Contains("begun before", TextOf(_started[1].Sent("session/prompt")[0]));
            Assert.Contains("NOTES.md", TextOf(_started[1].Sent("session/prompt")[0]));
        }

        _started.Clear();
        finished = new TaskCompletionSource<Job>();
        await using (var desk = Desk((a, _, _) => { a.Dispose(); return Task.CompletedTask; }, finished.SetResult, pause: TimeSpan.FromMinutes(1)))
        {
            desk.Begin("Film", "Make a film");
            Assert.Equal(JobState.Failed, (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).State);
            Assert.Single(_started);
        }
    }

    [Fact]
    public async Task AJobTheUserStops_IsOver_AndCanGoOnLater()
    {
        var (working, ended) = (new TaskCompletionSource(), 0);
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("go on after all")) { a.Says(c, "Ready."); return; }
            working.SetResult();
            await a.Cancelled.Task;
        }, _ => ended++);
        desk.Begin("Film", "Make a film");
        await working.Task.WaitAsync(TimeSpan.FromSeconds(5));
        var stopping = desk.Stopping;
        Assert.True(desk.Stop());
        Assert.True(stopping.IsCancellationRequested);
        await Until(() => !desk.IsWorking);
        Assert.Equal((JobState.Stopped, 0), (desk.Latest!.State, ended));
        Assert.False(desk.Stop());
        Assert.Contains("stopped by the user", AssistantPrompt.AboutWork(desk.Latest, DateTimeOffset.Now));

        Assert.Null(await desk.TellAsync("go on after all"));
        await Until(() => ended == 1);
        Assert.Equal("Ready.", desk.Latest!.Answer);
    }

    [Fact]
    public async Task AJobThatWasGoingOnWhenWindfallWasClosed_CanGoOn()
    {
        var working = new TaskCompletionSource();
        var before = Desk(async (_, _, _) => { working.TrySetResult(); await Task.Delay(Timeout.Infinite); });
        before.Begin("Film", "Make a film");
        await working.Task.WaitAsync(TimeSpan.FromSeconds(5));
        await before.DisposeAsync();

        var finished = new TaskCompletionSource<Job>();
        await using var after = Desk((a, c, _) => { a.Says(c, "Ready."); return Task.CompletedTask; }, finished.SetResult);
        Assert.Equal("Film", after.Interrupted!.Title);
        Assert.True(after.GoOn());
        var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(5));
        Assert.Contains("begun before", TextOf(_started[1].Sent("session/prompt")[0]));
        Assert.Contains(job.Folder, TextOf(_started[1].Sent("session/prompt")[0]));

        await using var later = Desk((_, _, _) => Task.CompletedTask);
        Assert.Null(later.Interrupted);
        Assert.Equal("Ready.", later.Latest!.Answer);
    }

    [Fact]
    public async Task OneWithAJudgeOfItsOwn_JudgesByItself_AndWhatThatOneStopsIsAskedAbout()
    {
        JsonNode Modes() => new JsonObject { ["currentModeId"] = "default", ["availableModes"] = new JsonArray(new JsonObject { ["id"] = "default" }, new JsonObject { ["id"] = "auto" }) };
        var asked = new List<OutsideStep>();
        var mayJudge = true;
        await using var client = Client(async (a, c, _) => await a.MayI(c, Call("1", "x", "read", new JsonObject { ["path"] = "C:\\secret.txt" })), who: Worker, modes: Modes());
        client.MayDo = (step, _) => { asked.Add(step); return Task.FromResult(true); };
        client.MayJudge = () => mayJudge;
        await client.AskAsync(Ask("one"));
        mayJudge = false;
        await client.AskAsync(Ask("two"));

        Assert.Equal(["auto", "default"], _started[0].Sent("session/set_mode").Select(p => p["modeId"]!.ToString()));
        Assert.Equal([true, false], asked.Select(a => a.IsDoubted));
    }

    [Fact]
    public async Task WhatWasSaidBefore_IsOnlyToldWhenTheConversationIsNew()
    {
        await using var client = Client((_, _, _) => Task.CompletedTask, perConversation: 2);
        for (var i = 1; i <= 3; i++) await client.AskAsync(Ask($"question {i}") with { Earlier = $"BEFORE {i}" });
        Assert.Equal([true, false, true], _started[0].Sent("session/prompt").Select(p => p.ToJsonString().Contains("BEFORE")));
    }

    [Fact]
    public void EachAssistant_IsOnlyToldOfTheToolsItCanUse()
    {
        string[] Tools(string? role) => [.. Mcp.McpStdioServer.BuildToolSchemas(role).Select(t => t!["name"]!.ToString())];
        Assert.Contains(WindfallTools.Job, Tools("Talk"));
        Assert.DoesNotContain(WindfallTools.Job, Tools("Work"));
        Assert.DoesNotContain(WindfallTools.Job, Tools(null));
        Assert.Contains("desktop_act_batch", Tools("Work"));
        Assert.DoesNotContain("desktop_session_control", Tools("Work"));
        Assert.Contains("desktop_session_control", Tools(null));
    }

    // ---- The screen ----------------------------------------------------------------------------------------------

    [Fact]
    public async Task TheScreen_IsAskedForOnce_AndGivenBackWhenTheUserNeedsIt()
    {
        var (asked, answer, now, used) = (0, true, DateTimeOffset.Now, 0L);
        var screen = new ScreenLease(_ => { asked++; return Task.FromResult(answer); }, () => TimeSpan.Zero, () => used, () => false, () => now);
        Assert.Null(await screen.TakeAsync(true, default));
        Assert.Null(await screen.TakeAsync(true, default));
        Assert.Equal(1, asked);

        // Somebody types: they have gone on with their own work, and are left in peace for a while.
        used = Environment.TickCount64 + 1000;
        Assert.Contains("needs the screen", await screen.TakeAsync(true, default));
        Assert.Equal(1, asked);
        now += TimeSpan.FromMinutes(6);
        answer = false;
        Assert.Contains("did not say yes", await screen.TakeAsync(true, default));
        Assert.Contains("needs the screen", await screen.TakeAsync(true, default));
        Assert.Equal(2, asked);
    }

    [Fact]
    public async Task TheScreen_IsNotAskedForWhenNobodyIsThere_OrWhenTheUserDoesNotWantToBeAsked()
    {
        Task<bool> Never(CancellationToken _) => throw new InvalidOperationException("asked");
        Assert.Null(await new ScreenLease(Never, () => TimeSpan.FromMinutes(3), () => 0, () => false).TakeAsync(true, default));
        Assert.Null(await new ScreenLease(Never, () => TimeSpan.Zero, () => 0, () => false).TakeAsync(false, default));
    }

    [Fact]
    public async Task WhatTheUserAsksForNow_HasTheScreenFirst()
    {
        var isTaken = true;
        var screen = new ScreenLease(_ => Task.FromResult(true), () => TimeSpan.Zero, () => 0, () => isTaken);
        var taking = screen.TakeAsync(true, default);
        await Task.Delay(300);
        Assert.False(taking.IsCompleted);
        isTaken = false;
        Assert.Null(await taking.WaitAsync(TimeSpan.FromSeconds(5)));
    }

    // ---- Yes and no ----------------------------------------------------------------------------------------------

    [Theory]
    [InlineData("Yes.", null, true)]
    [InlineData("yes please", null, true)]
    [InlineData("Okay, go ahead", null, true)]
    [InlineData("Ja.", null, true)]
    [InlineData("ja, kör", null, true)]
    [InlineData("Ja tack", null, true)]
    [InlineData("Kör det", "Kör det", true)]
    [InlineData("Let it", "Let it", true)]
    [InlineData("No", null, false)]
    [InlineData("nej tack", null, false)]
    [InlineData("no thanks", null, false)]
    [InlineData("Ja, men byt till Chrome först", null, null)]
    [InlineData("yes it was yesterday", null, null)]
    [InlineData("How is it going?", null, null)]
    [InlineData("Thanks", null, null)]
    [InlineData("", null, null)]
    public void YesAndNo_AreHeard_AndNothingElseIsTakenForThem(string said, string? button, bool? means) => Assert.Equal(means, YesOrNo.Read(said, button));

    [Fact]
    public void YesAndNo_AreKnownInEveryLanguage()
    {
        Assert.All(QuestionWords.Languages, language =>
        {
            Assert.True(YesOrNo.Read(YesOrNo.Yes(language)), language);
            Assert.True(YesOrNo.Read(QuestionWords.For(language).Yes.Let, QuestionWords.For(language).Yes.Let), language);
        });
    }
}
