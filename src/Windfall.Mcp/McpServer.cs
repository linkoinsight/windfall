using System.Collections.Concurrent;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading.Channels;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Mcp;

public sealed class McpStdioServer
{
    private readonly WindfallPipeClient _pipe;
    private static readonly JsonSerializerOptions JsonOut = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = false
    };

    public McpStdioServer(WindfallPipeClient pipe)
    {
        _pipe = pipe;
    }

    public async Task RunAsync(CancellationToken ct = default)
    {
        Console.InputEncoding = Encoding.UTF8;
        Console.OutputEncoding = new UTF8Encoding(false);
        await RunAsync(Console.In, Console.Out, ct);
    }

    internal async Task RunAsync(TextReader from, TextWriter to, CancellationToken ct)
    {
        // Calls are carried out one after the other, as they came. What is said meanwhile is read all the same: that a call is taken back is said while it is being done.
        var calls = Channel.CreateUnbounded<(JsonNode Id, JsonNode? Params, CancellationTokenSource Taken)>();
        var waiting = new ConcurrentDictionary<string, CancellationTokenSource>();
        var writing = new SemaphoreSlim(1, 1);
        // An assistant that goes away closes its end. What it asked for goes with it, and so does a question that is still on the screen.
        using var here = CancellationTokenSource.CreateLinkedTokenSource(ct);
        var working = Task.Run(WorkAsync, CancellationToken.None);

        try { await ReadAsync(); }
        finally
        {
            await here.CancelAsync();
            calls.Writer.Complete();
            await working;
        }

        async Task ReadAsync()
        {
            while (!ct.IsCancellationRequested && await from.ReadLineAsync(ct) is { } line) await HearAsync(line);
        }

        async Task HearAsync(string line)
        {
            if (string.IsNullOrWhiteSpace(line)) return;

            JsonNode? msg;
            try
            {
                msg = JsonNode.Parse(line);
            }
            catch
            {
                return;
            }

            if (msg is not JsonObject) return;
            var id = msg["id"];
            var method = msg["method"] is JsonValue named && named.TryGetValue<string>(out var asked) ? asked : string.Empty;
            var @params = msg["params"];

            // Notifications (no id) require no response.
            if (id is null)
            {
                if (method == "notifications/cancelled" && @params is JsonObject about && about["requestId"] is { } taken && waiting.TryGetValue(taken.ToJsonString(), out var call))
                {
                    try { await call.CancelAsync(); }
                    catch (ObjectDisposedException) { /* It was answered at that very moment. */ }
                }
                return;
            }
            if (method == "tools/call")
            {
                var mine = CancellationTokenSource.CreateLinkedTokenSource(here.Token);
                waiting[id.ToJsonString()] = mine;
                calls.Writer.TryWrite((id, @params, mine));
                return;
            }

            JsonObject response;
            try
            {
                response = method switch
                {
                    "initialize" => BuildResult(id, HandleInitialize(@params)),
                    "ping" => BuildResult(id, new JsonObject()),
                    "tools/list" => BuildResult(id, new JsonObject { ["tools"] = BuildToolSchemas() }),
                    _ => BuildError(id, -32601, $"Method not found: {method}")
                };
            }
            catch (Exception ex)
            {
                response = BuildError(id, -32603, ex.Message);
            }
            await SayAsync(response);
        }

        async Task WorkAsync()
        {
            await foreach (var (id, @params, taken) in calls.Reader.ReadAllAsync(CancellationToken.None))
            {
                JsonObject response;
                try { response = taken.IsCancellationRequested ? [] : BuildResult(id, await HandleToolCallAsync(@params, taken.Token)); }
                catch (Exception ex) { response = BuildError(id, -32603, ex.Message); }
                waiting.TryRemove(id.ToJsonString(), out _);
                // Nobody waits for the answer to a call that was taken back.
                if (!taken.IsCancellationRequested) await SayAsync(response);
                taken.Dispose();
            }
        }

        async Task SayAsync(JsonObject response)
        {
            await writing.WaitAsync(CancellationToken.None);
            try
            {
                await to.WriteLineAsync(response.ToJsonString(JsonOut));
                await to.FlushAsync(CancellationToken.None);
            }
            finally { writing.Release(); }
        }
    }

    private static JsonObject HandleInitialize(JsonNode? @params)
    {
        var requestedVersion = @params?["protocolVersion"]?.GetValue<string>() ?? "2024-11-05";
        return new JsonObject
        {
            ["protocolVersion"] = requestedVersion,
            ["capabilities"] = new JsonObject
            {
                ["tools"] = new JsonObject { ["listChanged"] = false }
            },
            ["serverInfo"] = new JsonObject
            {
                ["name"] = "windfall",
                ["version"] = WindfallPaths.Version
            }
        };
    }

    private async Task<JsonObject> HandleToolCallAsync(JsonNode? @params, CancellationToken ct)
    {
        var toolName = @params?["name"]?.GetValue<string>() ?? string.Empty;
        var args = @params?["arguments"] as JsonObject ?? new JsonObject();

        return toolName switch
        {
            "desktop_get_world" => await ForwardTextAsync(IpcMethods.GetWorld, args, ct),
            "desktop_list_windows" => await ForwardTextAsync(IpcMethods.ListWindows, args, ct),
            "desktop_inspect" => await HandleInspectAsync(args, ct),
            "desktop_screenshot" => await HandleScreenshotAsync(args, ct),
            "desktop_act_batch" => await HandleActBatchAsync(args, ct),
            "desktop_background_browser" => await HandleBesideAsync(args, ct),
            "desktop_overlay_guide" => await ForwardTextAsync(IpcMethods.OverlayGuide, args, ct),
            "desktop_overlay_clear" => await ForwardTextAsync(IpcMethods.OverlayClear, args, ct),
            "desktop_show_card" => await ForwardTextAsync(IpcMethods.ShowHudCard, args, ct),
            "desktop_safety_status" => await ForwardTextAsync(IpcMethods.SafetyStatus, args, ct),
            "desktop_speak" => await ForwardTextAsync(IpcMethods.Speak, args, ct),
            "desktop_session_control" => await ForwardTextAsync(IpcMethods.SessionControl, args, ct),
            "desktop_macro_list" => await ForwardTextAsync(IpcMethods.MacroList, args, ct),
            "desktop_macro_run" => await ForwardTextAsync(IpcMethods.MacroRun, args, ct),
            "desktop_macro_save_last" => await ForwardTextAsync(IpcMethods.MacroSaveLast, args, ct),
            "desktop_memory_list" => await ForwardTextAsync(IpcMethods.MemoryList, args, ct),
            "desktop_memory_remember" => await ForwardTextAsync(IpcMethods.MemoryRemember, args, ct),
            "desktop_memory_forget" => await ForwardTextAsync(IpcMethods.MemoryForget, args, ct),
            _ => ToolError($"Unknown Windfall tool '{toolName}'.")
        };
    }

    private async Task<JsonObject> HandleInspectAsync(JsonObject args, CancellationToken ct)
    {
        var resp = await _pipe.CallAsync(IpcMethods.Inspect, args, ct);
        if (!resp.Ok) return ToolError(resp.Error ?? "Inspect failed.");

        var snap = IpcSerializer.FromNode<UiTreeSnapshot>(resp.Result);
        if (snap is null) return ToolError("Empty UIA snapshot.");

        var compact = UiTreeFormatter.ToCompactText(snap);
        return ToolText(compact);
    }

    private async Task<JsonObject> HandleScreenshotAsync(JsonObject args, CancellationToken ct)
    {
        var resp = await _pipe.CallAsync(IpcMethods.Screenshot, args, ct);
        if (!resp.Ok) return ToolError(resp.Error ?? "Screenshot failed.");

        var result = IpcSerializer.FromNode<ScreenshotResult>(resp.Result);
        if (result is null) return ToolError("Empty screenshot response.");

        if (result.Unchanged || string.IsNullOrEmpty(result.ImageBase64))
        {
            return ToolText(JsonSerializer.Serialize(new
            {
                unchanged = true,
                hash = result.HashHex,
                redactedWindowCount = result.RedactedWindowCount,
                note = "Screen unchanged since last capture (0 image tokens sent). Pass skipIfUnchanged=false to force a fresh frame."
            }, JsonOut));
        }

        var meta = JsonSerializer.Serialize(new
        {
            unchanged = false,
            imageWidth = result.ImageWidth,
            imageHeight = result.ImageHeight,
            sourceBounds = result.SourceBounds,
            scaleX = result.ScaleX,
            scaleY = result.ScaleY,
            annotatedElementCount = result.AnnotatedElementCount,
            redactedWindowCount = result.RedactedWindowCount,
            window = result.TargetWindow?.Title
        }, JsonOut);

        return new JsonObject
        {
            ["content"] = new JsonArray(
                new JsonObject { ["type"] = "text", ["text"] = meta },
                new JsonObject
                {
                    ["type"] = "image",
                    ["data"] = result.ImageBase64,
                    ["mimeType"] = result.MimeType
                }),
            ["isError"] = false
        };
    }

    private async Task<JsonObject> HandleBesideAsync(JsonObject args, CancellationToken ct)
    {
        var resp = await _pipe.CallAsync(IpcMethods.WebBeside, args, ct);
        if (!resp.Ok || IpcSerializer.FromNode<WebResult>(resp.Result) is not { } result) return ToolError(resp.Error ?? "The background browser gave no answer.");
        var content = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = result.Text });
        if (result.PictureBase64 is { Length: > 0 } picture) content.Add(new JsonObject { ["type"] = "image", ["data"] = picture, ["mimeType"] = "image/jpeg" });
        return new JsonObject { ["content"] = content, ["isError"] = !result.Succeeded };
    }

    private async Task<JsonObject> HandleActBatchAsync(JsonObject args, CancellationToken ct)
    {
        var resp = await _pipe.CallAsync(IpcMethods.ActBatch, args, ct);
        return FormatActBatchResponse(resp);
    }

    internal static JsonObject FormatActBatchResponse(IpcResponse resp)
    {
        if (!resp.Ok)
            return ToolError(resp.Error ?? $"Call {IpcMethods.ActBatch} failed.");

        if (resp.Result is JsonObject resultObj &&
            resultObj["screenshot"] is JsonObject shot &&
            shot["imageBase64"]?.GetValue<string>() is { Length: > 0 } imageBase64)
        {
            var mimeType = shot["mimeType"]?.GetValue<string>() ?? "image/jpeg";
            var slim = (JsonObject)resultObj.DeepClone();
            if (slim["screenshot"] is JsonObject slimShot)
                slimShot.Remove("imageBase64");

            return new JsonObject
            {
                ["content"] = new JsonArray(
                    new JsonObject { ["type"] = "text", ["text"] = slim.ToJsonString(JsonOut) },
                    new JsonObject { ["type"] = "image", ["data"] = imageBase64, ["mimeType"] = mimeType }),
                ["isError"] = false
            };
        }

        var text = resp.Result?.ToJsonString(JsonOut) ?? "{}";
        return ToolText(text);
    }

    private async Task<JsonObject> ForwardTextAsync(string ipcMethod, JsonObject args, CancellationToken ct)
    {
        var resp = await _pipe.CallAsync(ipcMethod, args, ct);
        if (!resp.Ok)
            return ToolError(resp.Error ?? $"Call {ipcMethod} failed.");

        var text = resp.Result?.ToJsonString(JsonOut) ?? "{}";
        return ToolText(text);
    }

    private static JsonObject ToolText(string text) => new()
    {
        ["content"] = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = text }),
        ["isError"] = false
    };

    private static JsonObject ToolError(string message) => new()
    {
        ["content"] = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = message }),
        ["isError"] = true
    };

    private static JsonObject BuildResult(JsonNode id, JsonObject result) => new()
    {
        ["jsonrpc"] = "2.0",
        ["id"] = id.DeepClone(),
        ["result"] = result
    };

    private static JsonObject BuildError(JsonNode id, int code, string message) => new()
    {
        ["jsonrpc"] = "2.0",
        ["id"] = id.DeepClone(),
        ["error"] = new JsonObject { ["code"] = code, ["message"] = message }
    };

    internal static JsonArray BuildToolSchemas() => new(
        Tool("desktop_get_world",
            "0ms INSTANT PERCEPTION: Read Windfall's pre-warmed continuous World Model (active window, open windows, live UIA controls, and highlighted selectedText).",
            """{"type":"object","properties":{"forceRefresh":{"type":"boolean","default":false}}}"""),

        Tool("desktop_list_windows",
            "List visible Windows desktop windows with title, process name, HWND handle, bounds, UAC elevation status, and Privacy Shield flag.",
            """{"type":"object","properties":{"workspacePath":{"type":"string","description":"Optional workspace path to load .agents/windfall.json rules."}}}"""),

        Tool("desktop_inspect",
            "LOW-TOKEN PRIMARY PERCEPTION: Walk Windows UI Automation (UIA) for the active or target window and return a compact interactive element tree with numeric IDs (an ID keeps meaning the same control, also after the window is read again), capabilities {inv,val,sel,tog,exp}, and bounding boxes. truncated=True means there is more in the window than is told: raise maxElements, or maxDepth. Always prefer this BEFORE desktop_screenshot.",
            """{"type":"object","properties":{"windowHandle":{"type":"integer","description":"Optional HWND from desktop_list_windows; omit for foreground window."},"maxDepth":{"type":"integer","default":30},"maxElements":{"type":"integer","default":220},"includeText":{"type":"boolean","default":false,"description":"Include text that cannot be pressed, such as the words of a page."},"workspacePath":{"type":"string"}}}"""),

        Tool("desktop_screenshot",
            "Capture a window-cropped (or full_desktop) change-gated JPEG with Privacy Shield redaction and optional Set-of-Mark [id] labels. Use only when UIA is sparse or visual verification is needed.",
            """{"type":"object","properties":{"scope":{"type":"string","enum":["active_window","full_desktop"],"default":"active_window"},"windowHandle":{"type":"integer"},"maxEdge":{"type":"integer","default":1280},"jpegQuality":{"type":"integer","default":75},"annotateSetOfMark":{"type":"boolean","default":true},"skipIfUnchanged":{"type":"boolean","default":true},"workspacePath":{"type":"string"}}}"""),

        Tool("desktop_act_batch",
            "Execute an atomic batch of high-speed Windows UI actions (2ms Direct UIA InvokeOrClickId / ClickSemantic / SetValueOrType without hijacking physical mouse, OpenOrFocusApp, OpenUrl, SnapWindow, KeyCombo, Scroll, Drag, DrawPath) with 60fps AI Virtual Cursor feedback and Tiered Safety. Put all known steps into ONE batch and leave thenLook omitted ('none'). Send targetName along with elementId: if they do not belong together nothing is done. When a later step targets a named control that an earlier step will open (targetName without elementId), set waitMs (up to 5000) so Windfall waits for it, runs the safety check once found, and acts in the same batch. With x and y, set targetName to what the picture shows there. Each outcome has verified (true = read back and right, false = not seen, null = could not be checked); unconfirmed counts the steps whose effect was not seen. When a click or key opens a menu, popup or dialog, after OpenUrl, or when a batch stops early, appeared lists the controls with their [numbers], ready to use without calling desktop_inspect. Set thenLook to 'controls' ONLY after navigating to a new view/dialog whose control IDs you need immediately next; avoid thenLook='screenshot' on routine steps (use desktop_screenshot only when UIA is sparse or visual verification is needed). Windows' Win+R Run box cuts off after 259 characters: use it only for short launches, open PowerShell/Terminal for longer commands, and verify every part of the user's request is done before replying.",
            """{"type":"object","required":["steps"],"properties":{"intentSummary":{"type":"string"},"dryRunOverride":{"type":"boolean","description":"Force preview without executing real input."},"thenLook":{"type":"string","enum":["none","controls","text","screenshot"],"default":"none","description":"Default 'none'. Set 'controls' ONLY after navigating to a new view/dialog whose control IDs you need next. Avoid 'screenshot' on routine steps; use desktop_screenshot only when UIA is sparse or visual verification is needed."},"workspacePath":{"type":"string"},"steps":{"type":"array","items":{"type":"object","required":["kind"],"properties":{"kind":{"type":"string","enum":["ClickId","InvokeOrClickId","ClickSemantic","DoubleClickId","RightClickId","HoverId","ClickXy","DoubleClickXy","RightClickXy","HoverXy","TypeText","SetValueOrType","KeyCombo","Scroll","Drag","DrawPath","FocusWindow","OpenOrFocusApp","OpenUrl","LaunchApp","SnapWindow","WaitMs","WaitUiChange"]},"elementId":{"type":"integer","description":"Number from desktop_inspect or the prompt."},"targetName":{"type":"string","description":"Control label or synonym for ClickSemantic, what the picture shows at x and y for the Xy kinds, or process hint for OpenOrFocusApp."},"controlType":{"type":"string"},"x":{"type":"integer"},"y":{"type":"integer"},"toX":{"type":"integer"},"toY":{"type":"integer"},"points":{"type":"array","items":{"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}},"description":"2 to 64 screen coordinates for DrawPath (smooth multi-point stroke or shape)."},"text":{"type":"string"},"value":{"type":"string"},"url":{"type":"string","description":"URL or domain for OpenUrl (e.g. https://youtube.com)."},"keys":{"type":"string","description":"e.g. Ctrl+S, Alt+Tab, Enter, Win+E"},"scrollDelta":{"type":"integer","description":"Negative scrolls down (e.g. -360)."},"windowHandle":{"type":"integer"},"appOrTitle":{"type":"string"},"snap":{"type":"string","enum":["Left","Right","TopLeft","TopRight","BottomLeft","BottomRight","Maximize","Minimize","Restore","Center"]},"timeoutMs":{"type":"integer","description":"The longest wait. WaitMs ends sooner, once the window has changed and stands still."},"waitMs":{"type":"integer","description":"Up to 5000 ms to wait mid-batch for a named control (targetName without elementId) to appear before checking safety and acting."},"clearFirst":{"type":"boolean"},"openNewTabIfRunning":{"type":"boolean"}}}}}}"""),

        Tool("desktop_background_browser",
            "Use web pages in Windfall's own browser, which is not on the user's screen: they go on working and nothing there moves. Use it when they ask for something to be done in the background or meanwhile, and to read several pages. It is not signed in to the sites they use in their own browser; do a sign_in step when a page needs it, and only the user signs in. Every call gives the page as text with [numbers]: press, type and choose take the number in id, with name as written there. Every step waits for the page by itself. Windfall asks the user itself before paying, sending or deleting. When a page wants to use cookies, decline what can be declined. Say nothing is done unless the page shows it.",
            """{"type":"object","required":["steps"],"properties":{"label":{"type":"string","description":"A few words on what it is about, in the user's language. Shown to them."},"steps":{"type":"array","items":{"type":"object","required":["do"],"properties":{"do":{"type":"string","enum":["open","press","type","choose","key","scroll","back","wait","read","sign_in"]},"url":{"type":"string","description":"For open, and for sign_in when it is another page than the one that is open."},"id":{"type":"integer","description":"Number from the latest description of the page."},"name":{"type":"string","description":"What the control with that number is called."},"text":{"type":"string","description":"What to type, or the choice to take in a list."},"enter":{"type":"boolean","default":false,"description":"Press Enter after typing."},"key":{"type":"string","description":"Enter, Tab, Escape, Space, ArrowDown and the like."},"screens":{"type":"number","default":1,"description":"How far to scroll down. Below zero is up."}}}},"whole":{"type":"boolean","default":false,"description":"Describe the whole page and not only what is in view."},"picture":{"type":"boolean","default":false,"description":"Send a picture of the page too, when how it looks matters."},"workspacePath":{"type":"string"}}}"""),

        Tool("desktop_overlay_guide",
            "AUTO-ADVANCING GUIDE MODE (Read-Only): Draw glowing numbered step rings, boxes, and callouts on screen without moving the mouse. When autoAdvanceSteps=true, Windfall automatically advances from Step 1 to Step 2 as the user clicks!",
            """{"type":"object","required":["annotations"],"properties":{"bannerText":{"type":"string"},"clearExisting":{"type":"boolean","default":true},"autoAdvanceSteps":{"type":"boolean","default":true},"annotations":{"type":"array","items":{"type":"object","required":["kind","bounds"],"properties":{"kind":{"type":"string","enum":["Ring","Box","Arrow","Callout"]},"bounds":{"type":"object","required":["x","y","width","height"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"},"width":{"type":"integer"},"height":{"type":"integer"}}},"label":{"type":"string"},"colorHex":{"type":"string","default":"#38BDF8"},"durationMs":{"type":"integer","default":15000},"stepNumber":{"type":"integer"}}}}}}"""),

        Tool("desktop_overlay_clear",
            "Take away all Guide Mode annotations and any answer that is showing.",
            """{"type":"object","properties":{}}"""),

        Tool("desktop_show_card",
            "Show the user an answer on the screen, in Windfall's capsule at the top (summaries, answers, translations, explanations of an error), without switching apps. Give a short title and plain text: a few sentences, no Markdown tables.",
            """{"type":"object","required":["title","body"],"properties":{"title":{"type":"string"},"body":{"type":"string"},"durationMs":{"type":"integer","default":10000}}}"""),

        Tool("desktop_safety_status",
            "Inspect current Windfall safety mode (DryRun/TieredLive/FullLive), pause/Esc x2 kill-switch latch, voice session state, and foreground UAC elevation.",
            """{"type":"object","properties":{}}"""),

        Tool("desktop_speak",
            "OPT-IN ONLY: Speak aloud via local Windows TTS ONLY when the user explicitly requests reading aloud (set userRequestedAloud=true). Ignored in default Silent Mode.",
            """{"type":"object","required":["text"],"properties":{"text":{"type":"string"},"userRequestedAloud":{"type":"boolean","default":false}}}"""),

        Tool("desktop_session_control",
            "Control Windfall's listening and voice-typing mode when the user expresses that intent in any language or phrasing. Use stop_listening/sleep when the user wraps up or says goodbye; use start_dictation when the user asks to transcribe or type whatever they say next (focus a text field first if needed); use stop_dictation to exit dictation mode.",
            """{"type":"object","required":["action"],"properties":{"action":{"type":"string","enum":["stop_listening","start_dictation","stop_dictation","sleep"]},"initialText":{"type":"string","description":"Optional first sentence to type right away when starting dictation."}}}"""),

        Tool("desktop_macro_list",
            "List the routines the user has saved: what they say to start each, and what it does.",
            """{"type":"object","properties":{}}"""),

        Tool("desktop_macro_run",
            "Run a saved routine by name. It asks before risky steps, like everything else.",
            """{"type":"object","required":["name"],"properties":{"name":{"type":"string"},"args":{"type":"object","additionalProperties":{"type":"string"}},"workspacePath":{"type":"string"}}}"""),

        Tool("desktop_macro_save_last",
            "Save what was just done as a routine the user starts by saying its name. Use it when they ask to save, remember or repeat it. It runs on the computer without a model, checks every step, and hands over to the assistant when a step no longer fits. Give the name in the user's own words and language, also in voiceTriggers. 'requests' is how many of their latest requests it covers: 1 unless they say more.",
            """{"type":"object","required":["name","description"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"voiceTriggers":{"type":"array","items":{"type":"string"}},"requests":{"type":"integer","minimum":1,"maximum":10,"default":1}}}"""),

        Tool("desktop_memory_list",
            "List Windfall's persistent cross-session user memory facts and custom site shortcuts.",
            """{"type":"object","properties":{}}"""),

        Tool("desktop_memory_remember",
            "Save a persistent cross-session fact, preference, or site shortcut into Windfall's long-term memory.json.",
            """{"type":"object","required":["key","value"],"properties":{"key":{"type":"string"},"value":{"type":"string"}}}"""),

        Tool("desktop_memory_forget",
            "Remove a stored key from Windfall's persistent long-term memory.",
            """{"type":"object","required":["key"],"properties":{"key":{"type":"string"}}}""")
    );

    private static JsonObject Tool(string name, string description, string inputSchemaJson) => new()
    {
        ["name"] = name,
        ["description"] = description,
        ["inputSchema"] = JsonNode.Parse(inputSchemaJson)!
    };
}
