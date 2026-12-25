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
        Assert.Contains("Weekly limit 1 %, begins anew 2027-01-01", PlanLimit.InWords(PlanLimit.Read(told, now), "Claude Code", now));
        // The week is another one by then.
        Assert.DoesNotContain("Weekly", PlanLimit.InWords(PlanLimit.Read(told, now), "Claude Code", now.AddDays(8)));

        foreach (var other in new[] { "{}", """{"pools":[]}""", """{"pools":7}""", """{"pools":[7]}""", """{"pools":[{"meters":[7,null]}]}""", """{"pools":[{"state":"unavailable","meters":[{"usedPercent":90}]}]}""" })
            Assert.Empty(PlanLimit.Read(JsonNode.Parse(other), now));
        Assert.Empty(PlanLimit.Read(null, now));
        Assert.Null(PlanLimit.InWords([], "Claude Code", now));
    }

    [Theory]
    [InlineData("RESTING", true, "")]
    [InlineData("Notes are written.\n\n**RESTING**", true, "Notes are written.")]
    [InlineData("The film about resting birds is ready.", false, "The film about resting birds is ready.")]
    [InlineData("RESTING is what the title says now.", false, "RESTING is what the title says now.")]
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
        }, finished.SetResult, told: (_, _) => "injected", heard: heard, plan: () => DateTimeOffset.Now < anew ? Plan(Limit("Week", 85, DateTimeOffset.Now.AddSeconds(1)), Limit("Hours", 80, anew)) : Plan(Limit("Hours", 1, anew.AddHours(5))));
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
        // The same conversation, and enough to go on with if that should be gone.
        Assert.Single(_started);
        var again = TextOf(_started[0].Sent("session/prompt")[1]);
        Assert.Contains("\"Make us a film\"", again);
        Assert.Contains(job.Folder, again);
    }

    [Fact]
    public async Task OneThatRests_GoesOnAtOnceWhenTheUserSaysSo_AndIsNotToldToRestAgain()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddHours(3);
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("you rested")) { await Task.Delay(500); a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "RESTING");
        }, finished.SetResult, told: (_, _) => "injected", plan: () => Plan(Limit("Hours", 91, anew)));
        desk.Begin("Film", "Make a film", []);
        await Until(() => desk.Latest!.Latest.StartsWith("Resting until"));

        Assert.Null(await desk.TellAsync("Go on now", ["Go on now, it is fine"]));
        Assert.Equal(JobState.Done, (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).State);
        Assert.Contains("Go on now, it is fine", TextOf(_started[0].Sent("session/prompt")[1]));
        Assert.Contains("Go on now, it is fine", desk.Latest!.Said!);
        Assert.Single(_started[0].Sent("_session/steering"));
        Assert.True(_started[0].Sent("quota/status").Length > 2);
    }

    [Fact]
    public async Task AJobThatHasUsedMostOfTheWeek_LeavesTheRest_AndGoesOnOnlyWhenTheUserSaysSo()
    {
        var finished = new TaskCompletionSource<Job>();
        await using var desk = Desk(async (a, c, p) =>
        {
            if (TextOf(p).Contains("Go on")) { await Task.Delay(500); a.Says(c, "Ready."); return; }
            await Until(() => a.Sent("_session/steering").Length == 1);
            a.Says(c, "Half of it is done. Say so if I shall go on.");
        }, job => finished.TrySetResult(job), told: (_, _) => "injected", plan: () => Plan(Limit("Hours", 95, DateTimeOffset.Now.AddHours(1)), Limit("Week", 81, DateTimeOffset.Now.AddDays(3))));
        desk.Begin("Film", "Make a film", []);

        Assert.StartsWith("Half of it", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).Answer);
        var said = _started[0].Sent("_session/steering").Single().ToJsonString();
        Assert.Contains("Week 81 %", said);
        Assert.Contains("NOTES.md", said);

        finished = new TaskCompletionSource<Job>();
        Assert.Null(await desk.TellAsync("Go on", ["Go on"]));
        Assert.Equal("Ready.", (await finished.Task.WaitAsync(TimeSpan.FromSeconds(10))).Answer);
        // They have let it go beyond what the week gives, and have said nothing of the hours.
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
    public async Task APlanThatGivesNothingMore_IsWaitedForWhenItIsSoon_AndOtherwiseTold()
    {
        var finished = new TaskCompletionSource<Job>();
        var anew = DateTimeOffset.Now.AddSeconds(3);
        await using (var desk = Desk((a, c, _) => { a.Says(c, "Ready."); return Task.CompletedTask; }, finished.SetResult,
            usedUp: () => DateTimeOffset.Now < anew ? new JsonObject { ["usedUp"] = new JsonObject { ["resetsAt"] = anew.ToString("O") } } : null))
        {
            desk.Begin("Film", "Make a film", []);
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
            Assert.True(desk.GoOn());
            await Until(() => desk.Latest!.Latest.StartsWith("Resting until") && _started.Count == 2);
        }
        Assert.Equal(0, ended);
        await using var after = Desk(Play);
        Assert.Equal("Film", after.Interrupted!.Title);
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
        Assert.Null(desk.PlanInWords());
        Assert.Empty(await desk.PlanAsync());
        await desk.ModelsAsync();
        await Until(() => desk.PlanInWords() is not null);
        Assert.Contains("Week 39 %", desk.PlanInWords());
        Assert.Contains("Week 39 %", AssistantPrompt.Request("How much is left?", new WorldSnapshot(DateTimeOffset.UtcNow, null, [], null, null, []), plan: desk.PlanInWords()));
        // Told by itself when it changes.
        _started[0].Write(new JsonObject { ["jsonrpc"] = "2.0", ["method"] = "quota/status_update", ["params"] = Plan(Limit("Week", 41, DateTimeOffset.Now.AddDays(3))) }.ToJsonString());
        await Until(() => desk.PlanInWords()!.Contains("41 %"));
    }
}
