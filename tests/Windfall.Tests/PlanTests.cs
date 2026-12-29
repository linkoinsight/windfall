using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Models;
using Xunit;

namespace Windfall.Tests;

/// <summary>How much of the user's plan is used, and what a job leaves of it.</summary>
public sealed partial class AssistantTests
{
    private static JsonObject Limit(string name, double percent, DateTimeOffset? anew) => new() { ["meterId"] = name, ["label"] = name, ["usedPercent"] = percent, ["resetsAt"] = anew?.ToString("O") };

    private static JsonObject Plan(params JsonObject[] limits) => new() { ["pools"] = new JsonArray(new JsonObject { ["poolId"] = "plan", ["state"] = "available", ["meters"] = new JsonArray([.. limits]) }) };

    // What there is to choose from is told like this by the same bridge, some of it in a group of its own.
    private const string Models = """
        [{"id":"model","name":"Model","category":"model","type":"select","currentValue":"default","options":[{"value":"default","name":"Default (recommended)","description":"Opus 5.6"},
          {"name":"Others","options":[{"value":"sonnet","name":"Sonnet","description":"Sonnet 5.6"},{"value":"haiku","name":"Haiku","description":"Haiku 5.5"}]}]}]
        """;

    [Fact]
    public void WhatAnAssistantTellsOfThePlan_IsRead()
    {
        var now = DateTimeOffset.Parse("2026-12-25T09:00:00Z");
        // Word for word from Claude Code's bridge, 25 December 2026, with a limit of five hours put in.
        var told = JsonNode.Parse("""
            {"pools":[{"poolId":"plan","label":"Plan usage","state":"available","meters":[
              {"meterId":"five_hour","label":"5-hour limit","usedPercent":80.5,"window":"PT5H","resetsAt":"2026-12-25T11:00:00.000Z"},
              {"meterId":"seven_day","label":"Weekly limit","usedPercent":1.1,"window":"P7D","resetsAt":"2027-01-01T07:00:00.000Z"},
              {"meterId":"old","label":"Yesterday","usedPercent":90,"resetsAt":"2026-12-24T07:00:00.000Z"}, {"meterId":"silent","label":"Says nothing"}, {"meterId":"full","label":"Full","status":"exceeded"}]},
             {"poolId":"seven_day_fable","label":"Fable weekly","state":"available","meters":[{"meterId":"seven_day","label":"Weekly limit","usedPercent":99}]},
             {"poolId":"extra_usage","label":"Extra usage","state":"unavailable","meters":[]}]}
            """);
        Assert.Equal([("5-hour limit", 80.5), ("Weekly limit", 1.1), ("Full", 100)], PlanLimit.Read(told, now).Select(l => (l.Name, l.Percent)));
        // One for the model in use counts too.
        Assert.Contains(("Fable weekly", 99), PlanLimit.Read(told, now, "Default (recommended) Fable 5.2").Select(l => (l.Name, l.Percent)));
        Assert.DoesNotContain("Fable weekly", PlanLimit.Read(told, now, "Opus 5.6 For complex work").Select(l => l.Name));
        Assert.Contains("Weekly limit 1 %, begins anew 2027-01-01", PlanLimit.InWords(PlanLimit.Read(told, now), "Claude Code", now));
        // The week is another one by then.
        Assert.DoesNotContain("Weekly", PlanLimit.InWords(PlanLimit.Read(told, now), "Claude Code", now.AddDays(8)));

        foreach (var other in new[] { "{}", """{"pools":[]}""", """{"pools":7}""", """{"pools":[7]}""", """{"pools":[{"meters":[7,null]}]}""", """{"pools":[{"state":"unavailable","meters":[{"usedPercent":90}]}]}""" })
            Assert.Empty(PlanLimit.Read(JsonNode.Parse(other), now));
        Assert.Empty(PlanLimit.Read(null, now));
        Assert.Equal("Limit", Assert.Single(PlanLimit.Read(JsonNode.Parse("""{"pools":[{"meters":[{"label":"","usedPercent":5}]}]}"""), now)).Name);
        Assert.Null(PlanLimit.InWords([], "Claude Code", now));
    }

    [Theory]
    [InlineData("RESTING", true, "")]
    [InlineData("Notes are written.\n\n**RESTING**", true, "Notes are written.")]
    [InlineData("The film about resting birds is ready.", false, "The film about resting birds is ready.")]
    [InlineData("RESTING. The film is still being put together.", true, "")]
    [InlineData("The title says RESTING now.", false, "The title says RESTING now.")]
    public void TheWordForResting_IsHeardAndNeverPassedOn(string said, bool rests, string rest)
    {
        Assert.Equal(rests, AssistantPrompt.SaysItRests(said));
        Assert.Equal(rest, AssistantPrompt.WithoutWaiting(said));
    }

    [Fact]
    public async Task AJobThatHasUsedMostOfWhatBeginsAnewSoon_Rests_AndGoesOnByItself()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddSeconds(4);
        List<string> heard = [];
        DateTimeOffset? wentOn = null;
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("you rested")) { wentOn = DateTimeOffset.Now; a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "RESTING");
        }, finished.SetResult, told: (_, _) => "injected", heard: heard, longest: TimeSpan.FromSeconds(3), plan: () => DateTimeOffset.Now < anew ? Plan(Limit("Week", 85, DateTimeOffset.Now.AddSeconds(1)), Limit("Hours", 80, anew)) : Plan(Limit("Hours", 1, anew.AddHours(5))));
        desk.Begin("Film", "Make a film", ["Make us a film"]);

        await Until(() => heard.Any(h => h.StartsWith("Resting until")));
        Assert.True(desk.IsWorking);
        Assert.Contains("Resting until", AssistantPrompt.AboutWork(desk.Latest, DateTimeOffset.Now));
        var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(15));
        Assert.Equal((JobState.Done, "Ready."), (job.State, job.Answer));
        Assert.True(wentOn >= anew, $"It went on {anew - wentOn} too early.");
        // The one that begins anew last is the one to wait for. It is told once, as Windfall's word.
        var said = _started[0].Sent("_session/steering").Single().ToJsonString();
        Assert.Contains("Hours 80 %", said);
        Assert.Contains("not from the person", said);
        Assert.Contains(AssistantPrompt.Resting, said);
        // The same conversation, and enough to go on with if that should be gone.
        Assert.Single(_started);
        var again = TextOf(_started[0].Sent("session/prompt")[1]);
        Assert.Contains("\"Make us a film\"", again);
        Assert.Contains(job.Folder, again);
        Assert.DoesNotContain(heard, h => h.Contains(AssistantPrompt.Resting));
    }

    [Fact]
    public async Task OneThatRests_GoesOnAtOnceWhenTheUserSaysSo_AndIsNotToldToRestAgain()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddHours(3);
        await using var desk = Desk(async (a, c, p) =>
        {
            // It is looked at twice more, and nothing comes of it.
            if (TextOf(p).Contains("you rested")) { var looks = a.Sent("quota/status").Length; await Until(() => a.Sent("quota/status").Length > looks + 1); a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "RESTING");
        }, finished.SetResult, told: (_, _) => "injected", plan: () => Plan(Limit("Hours", 91, anew), Limit("Hour", 85, anew.AddHours(-2))));
        desk.Begin("Film", "Make a film", []);
        await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
        Assert.Equal((true, true), (desk.IsWorking, desk.IsResting));

        Assert.Null(await desk.TellAsync("Go on now", ["Go on now, it is fine"]));
        Assert.Equal(JobState.Done, (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).State);
        Assert.False(desk.IsResting);
        Assert.Contains("Go on now, it is fine", TextOf(_started[0].Sent("session/prompt")[1]));
        Assert.Contains("Go on now, it is fine", desk.Latest!.Said!);
        Assert.Single(_started[0].Sent("_session/steering"));
    }

    [Fact]
    public async Task WhatTheUserSaysBeforeItRests_IsDoneFirst()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("you rested")) { a.Says(c, "Ready."); return; }
            if (TextOf(p).Contains(AssistantPrompt.WorkBeforeRest)) { var looks = a.Sent("quota/status").Length; await Until(() => a.Sent("quota/status").Length > looks + 1); a.Says(c, "Shorter now.\n\nRESTING"); return; }
            await Until(() => a.Sent("_session/steering").Length == 2);
            a.Says(c, "RESTING");
        }, finished.SetResult, told: (_, _) => "injected", plan: () => Plan(Limit("Hours", 91, DateTimeOffset.Now.AddHours(3))));
        desk.Begin("Film", "Make a film", []);
        await Until(() => _started.Count == 1 && _started[0].Sent("_session/steering").Length == 1);
        // They know nothing of the rest, and it is not three hours before anything comes of it.
        Assert.Null(await desk.TellAsync("Make it shorter", ["Make it shorter"]));
        Assert.Contains("still stands", _started[0].Sent("_session/steering")[1].ToJsonString());
        await Until(() => _started[0].Sent("session/prompt").Length == 2);
        // Only that, and not all of the work. Then it rests until the time it was told, without being told again.
        await Until(() => desk.Latest!.Latest.Contains("Resting until"));
        await Task.Delay(300);
        // What it answered them is told too.
        Assert.StartsWith("Shorter now.\n\nResting until", desk.Latest!.Latest);
        Assert.Equal((2, 2), (_started[0].Sent("session/prompt").Length, _started[0].Sent("_session/steering").Length));
        Assert.Null(await desk.TellAsync("Go on now", ["Go on now"]));
        Assert.Equal("Ready.", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).Answer);
        Assert.Contains("\"Make it shorter\"", TextOf(_started[0].Sent("session/prompt")[2]));
    }

    [Fact]
    public async Task OneThatShouldFinishAndOnlyRests_IsOver_AndSaysWhy()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk(async (a, c, _) => { await Until(() => a.Sent("_session/steering").Length == 1); a.Says(c, "RESTING"); }, finished.SetResult, told: (_, _) => "injected",
            plan: () => Plan(Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);
        var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(10));
        Assert.Equal(JobState.Failed, job.State);
        Assert.Contains("to leave you the rest", job.Answer);
    }

    [Fact]
    public async Task AJobThatHasUsedMostOfTheWeek_LeavesTheRest_AndGoesOnOnlyWhenTheUserSaysSo()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("Go on")) { await Until(() => a.Sent("_session/steering").Length == 2); a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "Half of it is done. Say so if I shall go on.");
        }, job => finished.TrySetResult(job), told: (_, _) => "injected", plan: () => Plan(Limit("Hours", 95, DateTimeOffset.Now.AddHours(1)), Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);

        Assert.StartsWith("Half of it", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).Answer);
        var said = _started[0].Sent("_session/steering").Single().ToJsonString();
        Assert.Contains("Week 81 %", said);
        Assert.Contains("is stopped in 20 minutes", said);
        Assert.DoesNotContain(AssistantPrompt.Resting, said);

        finished = new TaskCompletionSource<Job>();
        Assert.Null(await desk.TellAsync("Go on", ["Go on"]));
        Assert.Equal("Ready.", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).Answer);
        // They have let it go beyond what the week gives, and have said nothing of the hours.
        Assert.Contains("Hours 95 %", _started[0].Sent("_session/steering")[1].ToJsonString());
        Assert.DoesNotContain(_started[0].Sent("_session/steering").Skip(1), t => t.ToJsonString().Contains("Week"));
    }

    [Fact]
    public async Task OneThatDoesNotListen_IsStoppedToLeaveTheRest()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk((_, _, _) => Task.Delay(Timeout.Infinite), finished.SetResult, told: (_, _) => "injected", longest: TimeSpan.FromSeconds(24), plan: () => Plan(Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);
        // A twelfth of the longest time is what it gets to finish.
        var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(15));
        Assert.Equal(JobState.Failed, job.State);
        Assert.Contains("Week 81 %", job.Answer);
        Assert.Contains("tell it to go on", job.Answer);
    }

    [Fact]
    public async Task WhatTheUserSaysWhileItFinishes_DoesNotGiveItHoursAgain()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk((_, _, _) => Task.Delay(Timeout.Infinite), finished.SetResult, told: (_, _) => "injected", longest: TimeSpan.FromSeconds(48), plan: () => Plan(Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);
        await Until(() => _started.Count == 1 && _started[0].Sent("_session/steering").Length == 1);
        await Task.Delay(200);
        Assert.Null(await desk.TellAsync("Make it shorter", ["Make it shorter"]));
        Assert.Contains("Week 81 %", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(20))).Answer);
    }

    [Fact]
    public async Task OneThatRestsWhileACommandIsRunning_RestsAtOnce()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddSeconds(4);
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("you rested")) { a.Tell(c, Over("film")); a.Says(c, "Ready.", "9"); return; }
            a.Tell(c, Begun("film", "bash make.sh"));
            a.Says(c, "WAITING", "1");
            a.Tell(c, Begun("autonomous-turn-1", "Halfway", "turn"));
            _ = Task.Run(async () =>
            {
                await Until(() => a.Sent("_session/steering").Length == 1);
                a.Says(c, "RESTING", "2");
                a.Tell(c, Over("autonomous-turn-1"));
            });
            await Task.CompletedTask;
        }, finished.SetResult, told: (_, _) => "injected", plan: () => DateTimeOffset.Now < anew ? Plan(Limit("Hours", 85, anew)) : Plan());
        desk.Begin("Film", "Make a film", []);
        await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
        Assert.Equal("Ready.", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(20))).Answer);
        Assert.True(DateTimeOffset.Now >= anew);
        // It was asked nothing in between, such as whether the command is still needed.
        Assert.Collection(_started.Single().Sent("session/prompt"), p => Assert.Contains("Make a film", TextOf(p)), p => Assert.Contains("you rested", TextOf(p)));
    }

    [Fact]
    public async Task APlanThatGivesNothingMore_IsWaitedForWhenItIsSoon_AndOtherwiseTold()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddSeconds(3);
        await using (var desk = Desk((a, c, _) => { a.Says(c, "Ready."); return Task.CompletedTask; }, finished.SetResult,
            usedUp: () => DateTimeOffset.Now < anew ? new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = anew.ToString("O") } } : null))
        {
            desk.Begin("Film", "Make a film", []);
            await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
            // To say that it can go on now would not be true.
            Assert.DoesNotContain("if you say so", desk.Latest!.Latest);
            Assert.Equal("Ready.", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(15))).Answer);
            Assert.True(DateTimeOffset.Now >= anew);
            // It was tried once, and not again and again.
            Assert.Equal(2, _started.Single().Sent("session/prompt").Length);
        }

        _started.Clear();
        finished = new TaskCompletionSource<Job>();
        await using (var desk = Desk((_, _, _) => Task.CompletedTask, finished.SetResult, usedUp: () => new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = DateTimeOffset.Now.AddDays(2).ToString("O") } }))
        {
            desk.Begin("Film", "Make a film", []);
            var job = await finished.Task.WaitAsync(TimeSpan.FromSeconds(5));
            Assert.Equal(JobState.Failed, job.State);
            Assert.Contains("You've hit your limit", job.Answer);
            Assert.Single(_started.Single().Sent("session/prompt"));
        }
    }

    [Fact]
    public async Task OneThatRests_CanBeStopped_AndGoesOnAfterWindfallWasClosed()
    {
        var plan = () => (JsonNode)Plan(Limit("Hours", 91, DateTimeOffset.Now.AddHours(3)));
        async Task Play(Actor a, string c, JsonObject p)
        {
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "RESTING");
        }
        var ended = 0;
        await using (var desk = Desk(Play, _ => ended++, told: (_, _) => "injected", plan: plan))
        {
            desk.Begin("Film", "Make a film", []);
            await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
            Assert.True(desk.Stop());
            Assert.Equal((JobState.Stopped, false), (desk.Latest!.State, desk.IsWorking));
            await Until(() => !desk.IsResting);
            Assert.True(desk.GoOn());
            Assert.Equal("", desk.Latest!.Latest);
            await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
            Assert.Equal(2, _started.Count);
        }
        Assert.Equal(0, ended);
        await using var after = Desk(Play, told: (_, _) => "injected", plan: plan);
        Assert.Equal("Film", after.Interrupted!.Title);
        // It is told anew, for the plan is as it was.
        Assert.True(after.GoOn());
        Assert.Equal("", after.Latest!.Latest);
        await Until(() => after.Latest!.Latest.StartsWith("Resting until"));
        Assert.Equal(3, _started.Count);
    }

    [Theory]
    [InlineData("default", "Opus weekly 82 %", "Sonnet")]
    [InlineData("sonnet", "Sonnet weekly 99 %", "Opus")]
    public async Task WhatThePlanGivesOfTheModelInUse_IsLeftToo(string model, string told, string other)
    {
        await using var desk = Desk(async (a, c, _) => { await Until(() => a.Sent("_session/steering").Length == 1); a.Says(c, "RESTING"); }, told: (_, _) => "injected", plan: () =>
        {
            var all = Plan(Limit("Week", 20, DateTimeOffset.Now.AddDays(3)));
            foreach (var (name, used) in new[] { ("Sonnet weekly", 99), ("Opus weekly", 82) })
                all["pools"]!.AsArray().Add(new JsonObject { ["label"] = name, ["state"] = "available", ["meters"] = new JsonArray(Limit("Weekly limit", used, DateTimeOffset.Now.AddHours(2))) });
            return all;
        }, models: Models.Replace("\"currentValue\":\"default\"", $"\"currentValue\":\"{model}\""));
        desk.Begin("Film", "Make a film", []);
        await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));
        var said = _started.Single().Sent("_session/steering").Single().ToJsonString();
        Assert.Contains(told, said);
        Assert.DoesNotContain(other, said);
    }

    [Fact]
    public async Task HowMuchIsUsed_IsAskedAnewWhenItIsOld_AndNothingWaitsLongForIt()
    {
        AssistantClient Talker(Task comes, TimeSpan holds, Func<double> used)
        {
            var actor = new Actor((a, p) => { a.Says(p["sessionId"]!.ToString(), "Yes."); return Task.FromResult<JsonNode?>(EndTurn.DeepClone()); }, JsonNode.Parse(Models)) { PlanComes = comes, Plan = () => Plan(Limit("Week", used(), DateTimeOffset.Now.AddDays(3))) };
            _started.Add(actor);
            return new AssistantClient(Someone, "Windfall.Mcp.exe", _folder, start: (_, _) => actor.Line) { PlanHolds = holds };
        }
        string[] Asked(int of) => [.. _started[of].Sent("session/prompt").Select(TextOf)];
        var now = 30.0;
        // A job has used of it since.
        await using (var talker = Talker(Task.CompletedTask, TimeSpan.Zero, () => now))
        {
            await talker.AskAsync(new AssistantRequest("How much?", "Rules", Thought.Quick));
            now = 75;
            await Task.Delay(50);
            await talker.AskAsync(new AssistantRequest("And now?", "Rules", Thought.Quick));
            Assert.Contains("Week 30 %", Asked(0)[0]);
            Assert.Contains("Week 75 %", Asked(0)[1]);
        }
        // One that never says keeps nobody waiting, and what is stopped meanwhile is never asked.
        await using var silent = Talker(new TaskCompletionSource().Task, TimeSpan.FromMinutes(1), () => now);
        using var stop = new CancellationTokenSource();
        var first = silent.AskAsync(new AssistantRequest("Delete it", "Rules", Thought.Quick), stop.Token);
        await Until(() => _started[1].Sent("quota/status").Length == 1);
        stop.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => first);
        Assert.Equal("Yes.", (await silent.AskAsync(new AssistantRequest("Hello", "Rules", Thought.Quick)).WaitAsync(TimeSpan.FromSeconds(5))).Text);
        Assert.Contains("Hello", Assert.Single(Asked(1)));
        Assert.DoesNotContain("Used of", Asked(1)[0]);
    }

    [Fact]
    public async Task HowMuchOfThePlanIsUsed_IsToldToTheOneThatTalks()
    {
        await using var desk = new AssistantDesk("Windfall.Mcp.exe", _folder, () => new AssistantChoice(null, null, null), _ => Worker, (_, _) =>
        {
            var actor = new Actor((a, p) => { a.Says(p["sessionId"]!.ToString(), "Yes."); return Task.FromResult<JsonNode?>(EndTurn.DeepClone()); }, null) { Plan = () => Plan(Limit("Week", 39.4, DateTimeOffset.Now.AddDays(3))) };
            _started.Add(actor);
            return actor.Line;
        });
        Assert.Empty(await desk.PlanAsync());
        // Also the first time, when it has only just been started.
        await desk.AskAsync(() => new AssistantRequest("How much is left?", "Rules", Thought.Quick));
        Assert.Contains("Week 39 %", TextOf(_started[0].Sent("session/prompt")[0]));
        Assert.Equal("Week", Assert.Single(await desk.PlanAsync()).Name);
        // Told by itself when it changes.
        _started[0].Write(new JsonObject { ["jsonrpc"] = "2.0", ["method"] = "quota/status_update", ["params"] = Plan(Limit("Week", 41, DateTimeOffset.Now.AddDays(3))) }.ToJsonString());
        // By the time it has answered once more, that has come.
        await desk.AskAsync(() => new AssistantRequest("Thanks", "Rules", Thought.Quick));
        await desk.AskAsync(() => new AssistantRequest("And now?", "Rules", Thought.Quick));
        Assert.Contains("Week 41 %", TextOf(_started.Single().Sent("session/prompt")[2]));
    }
}
