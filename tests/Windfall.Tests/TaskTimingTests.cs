using System.IO;
using Windfall.Core.Audit;
using Windfall.Core.Ipc;
using Xunit;

namespace Windfall.Tests;

public sealed class TaskTimingTests : IDisposable
{
    private readonly string _path = Path.Combine(Path.GetTempPath(), $"windfall-timings-{Guid.NewGuid():N}.jsonl");

    public void Dispose()
    {
        if (File.Exists(_path)) File.Delete(_path);
    }

    private sealed class FakeClock
    {
        // 1,000 ticks per second = 1 ms per tick for clean, exact arithmetic.
        public const long Freq = 1000;
        public long Ticks { get; private set; }
        public DateTimeOffset UtcNow { get; set; } = new(2026, 12, 21, 14, 0, 0, TimeSpan.Zero);

        public void AdvanceMs(long ms) => Ticks += ms;
    }

    [Fact]
    public void AssistantTask_SplitsThinkingActingReadingAndUserConfirmationWithoutDoubleCounting()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow);

        // 300 ms initial stale world refresh before routing to assistant.
        using (var task = tracker.BeginTask("assistant", thoughtGear: "Auto", hasAi: true, initialReading: TimeSpan.FromMilliseconds(300)))
        {
            // Initial Make() prompt + screenshot: 200 ms reading.
            using (tracker.Measure(TaskTimeKind.ReadingScreen))
                clock.AdvanceMs(200);

            // Turn 1: AI thinks 1,800 ms, then calls desktop_inspect (400 ms).
            clock.AdvanceMs(1800);
            using (tracker.TrackIpc(IpcMethods.Inspect))
                clock.AdvanceMs(400);

            // Turn 2: AI thinks 2,200 ms, then calls desktop_act_batch (5,600 ms wall, of which 5,000 ms is user confirmation).
            clock.AdvanceMs(2200);
            using (tracker.TrackIpc(IpcMethods.ActBatch))
            {
                clock.AdvanceMs(250);
                using (tracker.MeasureWaitingForUser())
                    clock.AdvanceMs(5000);
                clock.AdvanceMs(350);
            }

            // Final AI answer: 1,500 ms thinking.
            clock.AdvanceMs(1500);
            task.Complete("answered", succeeded: true, assistant: "Claude Code");
        }

        var entries = logger.ReadEntries();
        var entry = Assert.Single(entries);

        Assert.Equal("assistant", entry.Source);
        Assert.Equal("Claude Code", entry.Assistant);
        Assert.Equal("Auto", entry.ThoughtGear);
        Assert.Equal("answered", entry.Outcome);
        Assert.True(entry.Succeeded);
        // 0.3s initial + 0.2s Make + 0.4s inspect = 0.9s reading
        Assert.Equal(0.9, entry.ReadingScreenSeconds);
        // 0.25s + 0.35s = 0.6s acting (5.0s user confirmation excluded!)
        Assert.Equal(0.6, entry.WindfallActingSeconds);
        // 5.0s waiting for user confirmation
        Assert.Equal(5.0, entry.WaitingForUserSeconds);
        // 1.8s + 2.2s + 1.5s = 5.5s AI thinking
        Assert.Equal(5.5, entry.AiThinkingSeconds);
        // Exact sum: 0.9 + 0.6 + 5.0 + 5.5 = 12.0s
        Assert.Equal(12.0, entry.TotalSeconds);
        Assert.Equal(2, entry.ToolCalls);
        Assert.Equal(1, entry.ReadingCalls);
        Assert.Equal(1, entry.ActingCalls);
        Assert.Contains("AI thinking 5.5s", entry.Summary);
        Assert.Contains("acting 0.6s", entry.Summary);
        Assert.Contains("reading 0.9s", entry.Summary);
        Assert.Contains("waiting for user 5s", entry.Summary);
    }

    [Fact]
    public void ExternalMcpSession_GroupsCallsAndExcludesIdleFlushTimeoutFromThinking()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow, mcpIdleTimeout: TimeSpan.FromSeconds(15));

        // Housekeeping calls before the task must not start a bogus MCP task.
        using (tracker.TrackIpc(IpcMethods.Ping))
            clock.AdvanceMs(5);
        using (tracker.TrackIpc(IpcMethods.SafetyStatus))
            clock.AdvanceMs(5);

        // External client (e.g. Claude Code over MCP) inspects, thinks 2.1s, acts, thinks 1.9s, takes screenshot.
        using (tracker.TrackIpc(IpcMethods.Inspect))
            clock.AdvanceMs(350);

        clock.AdvanceMs(2100);

        using (tracker.TrackIpc(IpcMethods.ActBatch))
            clock.AdvanceMs(450);

        clock.AdvanceMs(1900);

        using (tracker.TrackIpc(IpcMethods.Screenshot))
            clock.AdvanceMs(200);

        // Simulate 20 seconds of idle time after the last MCP call before flushing.
        clock.AdvanceMs(20_000);
        tracker.FlushPending();

        var entry = Assert.Single(logger.ReadEntries());
        Assert.Equal("mcp", entry.Source);
        Assert.Equal("mcp", entry.Assistant);
        Assert.Equal(4.0, entry.AiThinkingSeconds);
        Assert.Equal(0.45, entry.WindfallActingSeconds);
        Assert.Equal(0.55, entry.ReadingScreenSeconds);
        Assert.Equal(0.0, entry.WaitingForUserSeconds);
        Assert.Equal(5.0, entry.TotalSeconds);
        Assert.Equal(3, entry.ToolCalls);
        Assert.Equal(2, entry.ReadingCalls);
        Assert.Equal(1, entry.ActingCalls);
        Assert.DoesNotContain("waiting for user", entry.Summary);
    }

    [Fact]
    public void ExternalMcpSession_AutoFlushesAfterIdleTimeout()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow, mcpIdleTimeout: TimeSpan.FromMilliseconds(40));

        using (tracker.TrackIpc(IpcMethods.Inspect))
            clock.AdvanceMs(120);

        // Wait for the timer callback to flush without calling FlushPending explicitly.
        var deadline = DateTime.UtcNow.AddSeconds(3);
        while (logger.ReadEntries().Count == 0 && DateTime.UtcNow < deadline)
            Thread.Sleep(20);

        var entry = Assert.Single(logger.ReadEntries());
        Assert.Equal("mcp", entry.Source);
        Assert.Equal(0.12, entry.ReadingScreenSeconds);
        Assert.Equal(0.0, entry.AiThinkingSeconds);
        Assert.Equal(0.12, entry.TotalSeconds);
    }

    [Fact]
    public void FastPathTask_HasZeroAiThinking()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow);

        using (var task = tracker.BeginTask("fastpath", hasAi: false, initialReading: TimeSpan.FromMilliseconds(50)))
        {
            clock.AdvanceMs(10); // local routing overhead without AI
            using (tracker.Measure(TaskTimeKind.WindfallActing))
                clock.AdvanceMs(140);
            task.Complete("done", succeeded: true);
        }

        var entry = Assert.Single(logger.ReadEntries());
        Assert.Equal("fastpath", entry.Source);
        Assert.Equal(0.0, entry.AiThinkingSeconds);
        Assert.Equal(0.14, entry.WindfallActingSeconds);
        Assert.Equal(0.05, entry.ReadingScreenSeconds);
        Assert.Equal(0.19, entry.TotalSeconds);
    }

    [Fact]
    public void ExplicitTask_FlushesPendingImplicitMcpSessionWithoutMixingTimes()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow);

        using (tracker.TrackIpc(IpcMethods.GetWorld))
            clock.AdvanceMs(100);

        clock.AdvanceMs(8000);

        using (var voice = tracker.BeginTask("assistant", hasAi: true))
        {
            clock.AdvanceMs(1000);
            voice.Complete("answered", succeeded: true, assistant: "Antigravity");
        }

        var entries = logger.ReadEntries();
        Assert.Equal(2, entries.Count);
        Assert.Equal("mcp", entries[0].Source);
        Assert.Equal(0.1, entries[0].TotalSeconds);
        Assert.Equal(0.0, entries[0].AiThinkingSeconds);
        Assert.Equal("assistant", entries[1].Source);
        Assert.Equal(1.0, entries[1].TotalSeconds);
        Assert.Equal(1.0, entries[1].AiThinkingSeconds);
    }

    [Fact]
    public void Logger_PersistsJsonlCleanlyAndIgnoresCorruptLines()
    {
        var logger = new TaskTimingLogger(_path);
        logger.Log(new TaskTimingEntry(
            new DateTimeOffset(2026, 12, 21, 14, 30, 0, TimeSpan.Zero),
            "assistant", "Antigravity", "Lite", "answered", true,
            3.5, 2.4, 0.7, 0.4, 0.0, 2, 1, 1));
        File.AppendAllText(_path, "{not valid json\n");

        var entries = logger.ReadEntries();
        var entry = Assert.Single(entries);
        Assert.Equal(3.5, entry.TotalSeconds);
        Assert.Equal(2.4, entry.AiThinkingSeconds);
        Assert.Equal(0.7, entry.WindfallActingSeconds);
        Assert.Equal(0.4, entry.ReadingScreenSeconds);

        var raw = logger.ReadLines()[0];
        Assert.Contains("\"aiThinkingSeconds\":2.4", raw);
        Assert.Contains("\"windfallActingSeconds\":0.7", raw);
        Assert.Contains("\"readingScreenSeconds\":0.4", raw);
        Assert.Contains("\"summary\":\"total 3.5s", raw);

        logger.Forget();
        Assert.Empty(logger.ReadEntries());
    }

    [Fact]
    public void NestedReadingInsideActing_CreditsReadingWithoutDoubleCounting()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow);

        using (var task = tracker.BeginTask("assistant", hasAi: true))
        {
            clock.AdvanceMs(1000);
            using (tracker.TrackIpc(IpcMethods.ActBatch))
            {
                clock.AdvanceMs(200);
                using (tracker.Measure(TaskTimeKind.ReadingScreen))
                    clock.AdvanceMs(300);
                clock.AdvanceMs(100);
            }
            task.Complete("answered", succeeded: true, assistant: "Antigravity");
        }

        var entry = Assert.Single(logger.ReadEntries());
        Assert.Equal(1.0, entry.AiThinkingSeconds);
        Assert.Equal(0.3, entry.WindfallActingSeconds);
        Assert.Equal(0.3, entry.ReadingScreenSeconds);
        Assert.Equal(1.6, entry.TotalSeconds);
    }

    [Fact]
    public void SupersededAssistantTask_LateStopDoesNotClearNewerTask()
    {
        var clock = new FakeClock();
        var logger = new TaskTimingLogger(_path);
        using var tracker = new TaskTimingTracker(logger, () => clock.Ticks, FakeClock.Freq, () => clock.UtcNow);

        var first = tracker.BeginTask("assistant", hasAi: true);
        clock.AdvanceMs(500);

        // User asks for something new before the first task's cancellation unwinds.
        var second = tracker.BeginTask("assistant", hasAi: true);
        clock.AdvanceMs(100);
        first.Complete("stopped", succeeded: false);

        using (tracker.TrackIpc(IpcMethods.Inspect))
            clock.AdvanceMs(250);
        clock.AdvanceMs(750);
        second.Complete("answered", succeeded: true, assistant: "Claude Code");

        var entries = logger.ReadEntries();
        Assert.Equal(2, entries.Count);
        Assert.Equal("stopped", entries[0].Outcome);
        Assert.Equal("answered", entries[1].Outcome);
        Assert.Equal(0.25, entries[1].ReadingScreenSeconds);
        Assert.Equal(0.85, entries[1].AiThinkingSeconds);
        Assert.Equal(1.1, entries[1].TotalSeconds);
    }
}
