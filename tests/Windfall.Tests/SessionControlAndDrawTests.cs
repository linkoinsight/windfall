using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon;
using Windfall.Mcp;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Xunit;

namespace Windfall.Tests;

public sealed class SessionControlAndDrawTests
{
    [Fact]
    public async Task ToolsList_IncludesSessionControl_Drag_AndDrawPathWithPoints()
    {
        var server = new McpStdioServer(new WindfallPipeClient("windfall-test-unused-pipe"));
        using var input = new StringReader("""{"jsonrpc":"2.0","id":1,"method":"tools/list"}""" + "\n");
        using var output = new StringWriter();

        await server.RunAsync(input, output, CancellationToken.None);

        var root = JsonNode.Parse(output.ToString())!;
        var tools = root["result"]!["tools"]!.AsArray();
        var names = tools.Select(t => t!["name"]!.GetValue<string>()).ToHashSet(StringComparer.Ordinal);

        Assert.Contains("desktop_session_control", WindfallTools.Names);
        Assert.Contains("desktop_session_control", names);

        var sessionSchema = tools.Single(t => t!["name"]!.GetValue<string>() == "desktop_session_control")!["inputSchema"]!;
        var actions = sessionSchema["properties"]!["action"]!["enum"]!.AsArray().Select(n => n!.GetValue<string>()).ToArray();
        Assert.Contains("stop_listening", actions);
        Assert.Contains("start_dictation", actions);
        Assert.Contains("stop_dictation", actions);
        Assert.Contains("sleep", actions);
        Assert.Contains(WindfallTools.OpenSettings, actions);
        Assert.Contains(WindfallTools.ShowMemory, actions);

        var batchSchema = tools.Single(t => t!["name"]!.GetValue<string>() == "desktop_act_batch")!["inputSchema"]!;
        var stepProps = batchSchema["properties"]!["steps"]!["items"]!["properties"]!;
        var kinds = stepProps["kind"]!["enum"]!.AsArray().Select(n => n!.GetValue<string>()).ToArray();
        Assert.Contains("Drag", kinds);
        Assert.Contains("DrawPath", kinds);
        Assert.NotNull(stepProps["points"]);
    }

    [Fact]
    public void AssistantPrompt_DocumentsSessionControl_Drag_AndDrawPath()
    {
        Assert.Contains("desktop_session_control", AssistantPrompt.Rules);
        Assert.Contains("stop_listening", AssistantPrompt.Rules);
        Assert.Contains("start_dictation", AssistantPrompt.Rules);
        Assert.Contains(WindfallTools.OpenSettings, AssistantPrompt.Rules);
        Assert.Contains(WindfallTools.ShowMemory, AssistantPrompt.Rules);
        Assert.Contains("Drag|DrawPath", AssistantPrompt.Rules);
        Assert.Contains("\"points\"", AssistantPrompt.Rules);
    }

    [Theory]
    [InlineData(-1)]
    [InlineData(0)]
    [InlineData(1)]
    [InlineData(65)]
    public async Task DrawPath_RejectsInvalidPointCounts(int count)
    {
        IReadOnlyList<ScreenPoint>? points = count < 0
            ? null
            : Enumerable.Range(0, count).Select(i => new ScreenPoint(100 + i, 100 + i)).ToArray();
        var registry = new ElementRegistry();
        var inspector = new UiTreeInspector(registry);
        var risk = new RiskPolicyEngine();
        var guard = new GlobalInputGuard(900, 16);
        var audit = new AuditLogger(Path.Combine(Path.GetTempPath(), $"windfall-test-{Guid.NewGuid():N}.jsonl"));
        var macros = new MacroStore();
        var executor = new InputExecutor(registry, inspector, risk, guard, audit, macros);

        var result = await executor.ExecuteBatchAsync(
            new ActionBatchRequest([new ActionStep(ActionKind.DrawPath, Points: points)]),
            SafetyMode.TieredLive,
            new WindfallConfig());

        Assert.False(result.Succeeded);
        Assert.Equal("invalid_args", result.Outcomes[0].Status);
    }

    [Fact]
    public void CheckPathSafety_BlocksStrokeWhoseInteriorCrossesProtectedWindow()
    {
        var canvas = new WindowInfo(1, "Untitled - Paint", "mspaint", 10, new ScreenRect(0, 0, 500, 500), true, false, false, false);
        var vault = new WindowInfo(2, "1Password", "1password", 20, new ScreenRect(180, 0, 140, 500), false, false, false, true);
        var admin = new WindowInfo(3, "Admin Console", "mmc", 30, new ScreenRect(180, 0, 140, 500), false, false, true, false);
        var own = new WindowInfo(4, "Windfall", "Windfall", 40, new ScreenRect(180, 0, 140, 500), false, false, false, false);

        ScreenPoint[] line = [new(100, 200), new(400, 200)];
        Assert.True(InputExecutor.InterpolatePath(line).Count() > 2);

        // Endpoints are both inside Paint (safe), interior crosses a protected window.
        Assert.NotNull(InputExecutor.CheckPathSafety(line, (x, y) => x is >= 180 and <= 320 ? vault : canvas, _ => false));
        Assert.NotNull(InputExecutor.CheckPathSafety(line, (x, y) => x is >= 180 and <= 320 ? admin : canvas, _ => false));
        Assert.NotNull(InputExecutor.CheckPathSafety(line, (x, y) => x is >= 180 and <= 320 ? own : canvas, w => w.Handle == 4));

        // Unobstructed canvas stroke is allowed.
        Assert.Null(InputExecutor.CheckPathSafety(line, (_, _) => canvas, _ => false));
    }

    [Fact]
    public async Task SessionControl_HandlesDictationMicStartupAndStaleUiCleanup()
    {
        var voiceActive = false;
        var startMicSucceeds = true;
        var session = new DictationSession();
        var uiResetCount = 0;
        var initialTyped = new List<string>();
        var shownDictating = 0;
        var editTarget = new DictationTarget(100, "1.1", "Edit", "body", "Message");

        Task<IpcResponse> Call(string action, string? initial = null, DictationTarget? target = null)
        {
            var args = new JsonObject { ["action"] = action };
            if (initial is not null) args["initialText"] = initial;
            return App.RunSessionControlAsync(
                "1",
                args,
                isVoiceActive: () => voiceActive,
                startVoiceAsync: () => { if (startMicSucceeds) voiceActive = true; return Task.CompletedTask; },
                stopVoice: () => voiceActive = false,
                keepVoiceAwake: () => { },
                captureTarget: () => target ?? editTarget,
                startDictation: session.Start,
                stopDictation: session.Stop,
                isDictating: () => session.IsActive,
                dictateInitialAsync: text => { initialTyped.Add(text); return Task.CompletedTask; },
                resetUi: () => uiResetCount++,
                showDictationStopped: () => session.Stop(),
                showDictating: () => shownDictating++);
        }

        // start_dictation while voice is inactive and mic fails to start must stop dictation and return Ok=false.
        startMicSucceeds = false;
        var failedMic = await Call("start_dictation");
        Assert.False(failedMic.Ok);
        Assert.False(session.IsActive);

        // start_dictation while voice is inactive and mic succeeds starts both voice and dictation + types initialText.
        startMicSucceeds = true;
        var started = await Call("start_dictation", initial: "Hej!");
        Assert.True(started.Ok);
        Assert.True(voiceActive);
        Assert.True(session.IsActive);
        Assert.Equal(["Hej!"], initialTyped);
        Assert.Equal(1, shownDictating);
        Assert.True(started.Result!["voiceSessionActive"]!.GetValue<bool>());
        Assert.True(started.Result!["dictating"]!.GetValue<bool>());

        // stop_listening / sleep while dictating with inactive voice must clear dictation AND reset stale UI.
        voiceActive = false;
        var slept = await Call("sleep");
        Assert.True(slept.Ok);
        Assert.False(session.IsActive);
        Assert.Equal(1, uiResetCount);

        // stop_dictation exits dictation cleanly without turning off active voice.
        voiceActive = true;
        session.Start(editTarget);
        var stoppedDict = await Call("stop_dictation");
        Assert.True(stoppedDict.Ok);
        Assert.False(session.IsActive);
        Assert.True(voiceActive);

        // Unknown action returns Ok=false.
        Assert.False((await Call("bogus")).Ok);
    }

    [Fact]
    public void MacroStore_DoesNotOfferDrawPathInRoutineUpdates()
    {
        var original = new MacroDefinition(
            "Old", "Old routine", "global", ["old"], [],
            [new ActionStep(ActionKind.ClickSemantic, TargetName: "Open")],
            DateTimeOffset.UtcNow);
        var rescued = new[] { new ActionStep(ActionKind.DrawPath, Points: [new ScreenPoint(10, 10), new ScreenPoint(50, 50)]) };

        Assert.Null(MacroStore.TryBuildUpdatedSteps(original, rescued, recordedBeforeRescue: 0));
    }

    [Theory]
    [InlineData(SafetyMode.DryRun)]
    [InlineData(SafetyMode.TieredLive)]
    [InlineData(SafetyMode.FullLive)]
    public void RiskPolicyEngine_HardBlocksDrawPath_OnPrivacyExcludedWindow(SafetyMode mode)
    {
        var risk = new RiskPolicyEngine();
        var config = new WindfallConfig();
        var privateWindow = new WindowInfo(99, "1Password", "1password", 500, new ScreenRect(0, 0, 800, 600), true, false, false, true);
        var step = new ActionStep(ActionKind.DrawPath, Points: [new ScreenPoint(10, 10), new ScreenPoint(50, 50)]);

        var decision = risk.Evaluate(step, null, privateWindow, mode, config);

        Assert.True(decision.HardBlocked);
        Assert.Equal(RiskTier.Forbidden, decision.Tier);
    }

    [Fact]
    public void PlainWords_FormatsDrawPath_InEnglishAndSwedish()
    {
        var paint = new WindowInfo(10, "Untitled - Paint", "mspaint", 123, new ScreenRect(0, 0, 800, 600), true, false, false, false);
        var step = new ActionStep(ActionKind.DrawPath, Points: [new ScreenPoint(10, 10), new ScreenPoint(80, 80)]);
        var decision = new RiskDecision(RiskTier.Elevated, false, false, true, "This window runs as administrator.");

        var en = PlainWords.Ask(step, null, paint, decision, "en");
        var sv = PlainWords.Ask(step, null, paint, decision, "sv");

        Assert.Equal("Drag and drop in Paint?", en.Text);
        Assert.Equal("Go ahead", en.Yes);
        Assert.Equal("Dra och släpp i Paint?", sv.Text);
        Assert.Equal("Fortsätt", sv.Yes);
    }
}
