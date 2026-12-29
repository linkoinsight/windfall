using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>
/// An assistant for a model that has no program around it, such as one on the user's own computer. It speaks the same protocol as every other assistant
/// (agentclientprotocol.com), so that the rest of Windfall does not have to know the difference. It uses Windfall's own tools, which have their own questions, and commands, each of which the user is shown and asked about first.
/// </summary>
public sealed class OwnModel : IDisposable
{
    /// <summary>Said by Windfall when the user has begun to speak. The protocol has no such word, so it says itself that it knows it.</summary>
    internal const string Soon = "_session/soon";

    /// <summary>What Windfall.Mcp.exe is told to be this, and not only the tools.</summary>
    public const string Think = "think";

    // Each one more is more to read before the first word, which takes a while on a computer of one's own, and one more to choose wrongly among. A small model (29 December 2026)
    // looked for "dark mode" in the background browser and stopped listening when it was asked for the volume, and did neither once those two were gone.
    private static readonly HashSet<string> Useful = ["desktop_inspect", "desktop_screenshot", "desktop_act_batch", "desktop_overlay_guide", "desktop_speak"];

    /// <summary>The other assistants bring their own. Making a folder takes a small model one command, and more steps on the screen than it can keep track of.</summary>
    internal const string Command = "run_command";

    private static readonly JsonObject CommandTool = (JsonObject)JsonNode.Parse("""
        {"type":"function","function":{"name":"run_command","description":"Runs a command in Windows PowerShell on this computer and gives what it answers. The surest way to make, find, move and read files and folders, to find out something about the computer, and to change a setting of Windows. The user sees the command and is asked first.",
        "parameters":{"type":"object","properties":{"command":{"type":"string","description":"as it is typed at the prompt of PowerShell, without powershell -Command before it"},"why":{"type":"string","description":"what it does, in a few words, in the language they asked in"}},"required":["command","why"]}}}
        """)!;

    private const string Picture = "desktop_screenshot";
    private const int MostSteps = 40, MostAlike = 3;

    private readonly Ollama _ollama;
    private readonly JsonArray _tools;
    private readonly Func<string, JsonObject, CancellationToken, Task<JsonObject>> _use;
    private readonly AcpConnection _line;

    private readonly Lock _gate = new();
    private readonly List<string> _heard = [];
    private readonly CancellationTokenSource _gone = new();
    private CancellationTokenSource? _stop, _warming;

    // Only looked at by the one request that goes on.
    private readonly List<Spoken> _said = [];
    // Where each request begins in it.
    private readonly List<int> _requests = [];
    private IReadOnlyList<ModelHere> _models = [];
    private ModelHere? _model;
    private Task _warm = Task.CompletedTask;
    private bool _isThorough;
    private string _conversation = "", _rules = "";
    private int _uses, _words;

    /// <param name="tools">What Windfall can do, as it tells other assistants.</param>
    /// <param name="use">Uses one of them, and gives what it answers.</param>
    public OwnModel(Stream to, Stream from, Ollama ollama, JsonArray tools, Func<string, JsonObject, CancellationToken, Task<JsonObject>> use)
    {
        (_ollama, _use) = (ollama, use);
        _tools = new JsonArray([CommandTool.DeepClone(), .. tools.Where(t => Useful.Contains(t.At("name").Text() ?? "")).Select(t => (JsonNode)new JsonObject
        {
            ["type"] = "function", ["function"] = new JsonObject { ["name"] = t.At("name")!.DeepClone(), ["description"] = t.At("description")?.DeepClone(), ["parameters"] = t.At("inputSchema")?.DeepClone() }
        })]);
        _line = new AcpConnection(to, from) { Asked = AskedAsync, Told = (method, _) => { if (method == "session/cancel") Stop(); else if (method == Soon) Warm(); } };
    }

    /// <summary>Goes on until there is nobody to talk to.</summary>
    public async Task RunAsync()
    {
        _line.Open();
        await _line.Closed;
        await _gone.CancelAsync();
        Stop();
    }

    private async Task<JsonNode?> AskedAsync(string method, JsonObject asked) => method switch
    {
        "initialize" => JsonNode.Parse("""{"protocolVersion":1,"agentCapabilities":{"promptCapabilities":{"image":true},"sessionCapabilities":{"systemPrompt":{"mode":{"override":{}}}}},"_meta":{"steering":{"supported":true},"soon":{"supported":true}}}"""),
        "session/new" => await OpenAsync(asked),
        "session/set_config_option" => Choose(asked),
        "session/prompt" => await AnswerAsync(asked["prompt"] as JsonArray ?? []),
        "_session/steering" => Hear(asked["prompt"] as JsonArray ?? []),
        _ => null
    };

    private async Task<JsonNode?> OpenAsync(JsonObject asked)
    {
        _models = await _ollama.ModelsAsync(_gone.Token);
        if (_models.Count == 0) throw new AcpException(-32603, "None of the models in Ollama can use tools. Get one that can, such as qwen3.5, and ask again.");
        _model = _models.FirstOrDefault(m => m.Id == _model?.Id) ?? _models[0];
        lock (_gate) _warming?.Cancel();
        _said.Clear();
        _requests.Clear();
        _rules = string.Concat((asked["systemPrompt"].At("content") as JsonArray ?? []).Select(c => c.At("text").Text()));
        _said.Add(new Spoken("system", Fitting(_rules, _model.Sees)));
        _conversation = Guid.NewGuid().ToString("n");
        return new JsonObject { ["sessionId"] = _conversation, ["configOptions"] = Options() };
    }

    /// <summary>What is said about tools it has not got would only lead it astray.</summary>
    internal static string Fitting(string rules, bool sees) =>
        string.Join('\n', rules.Split('\n').Where(line => !Ipc.WindfallTools.Names.Any(tool => !Useful.Contains(tool) && line.Contains(tool, StringComparison.Ordinal)) && (sees || !line.StartsWith($"- {Picture} ", StringComparison.Ordinal)))).Trim();

    /// <summary>
    /// Has it read the rules while the user is still speaking. What it has read it does not have to read again, and that is most of what a request holds: ten seconds and more on an ordinary computer.
    /// </summary>
    private void Warm()
    {
        // It is in the middle of a talk, and has read all but the newest already.
        if (_model is not { } model || _said.Count > 1 || !_warm.IsCompleted) return;
        var (said, tools, warming) = (_said.ToArray(), ToolsFor(model), CancellationTokenSource.CreateLinkedTokenSource(_gone.Token));
        lock (_gate) _warming = warming;
        _warm = Task.Run(async () =>
        {
            try { await _ollama.SayAsync(model, false, [.. said, new Spoken("user", "Hello")], tools, most: 1, ct: warming.Token); }
            catch (Exception ex) when (ex is AcpException or OperationCanceledException) { /* Told when something is asked. */ }
            finally
            {
                lock (_gate) if (_warming == warming) _warming = null;
                warming.Dispose();
            }
        });
    }

    private JsonArray ToolsFor(ModelHere model) => model.Sees ? _tools : new JsonArray([.. _tools.Where(t => t.At("function").At("name").Text() != Picture).Select(t => t!.DeepClone())]);

    private JsonArray Options()
    {
        var options = new JsonArray(Option("model", "Model", "model", _model!.Id, _models.Select(m => m.Id)));
        if (_model.Thorough is not null) options.Add(Option("thought", "Thinking", "thought_level", _isThorough ? "high" : "none", ["none", "high"]));
        return options;

        static JsonNode Option(string id, string name, string category, string now, IEnumerable<string> all) => new JsonObject
        {
            ["id"] = id, ["name"] = name, ["category"] = category, ["type"] = "select", ["currentValue"] = now, ["options"] = new JsonArray([.. all.Select(v => (JsonNode)new JsonObject { ["value"] = v, ["name"] = v })])
        };
    }

    private JsonNode? Choose(JsonObject asked)
    {
        var value = asked["value"].Text();
        if (asked["configId"].Text() == "thought") _isThorough = value == "high";
        else if (_models.FirstOrDefault(m => m.Id == value) is { } model && model != _model)
        {
            // What the one before was reading is of no use to this one.
            lock (_gate) _warming?.Cancel();
            _model = model;
            _said[0] = new Spoken("system", Fitting(_rules, model.Sees));
        }
        return new JsonObject { ["configOptions"] = Options() };
    }

    private async Task<JsonNode?> AnswerAsync(JsonArray prompt)
    {
        if (_model is not { } model) return null;
        using var stop = CancellationTokenSource.CreateLinkedTokenSource(_gone.Token);
        lock (_gate)
        {
            _stop = stop;
            _heard.Clear();
        }
        try
        {
            // What it thought about something else is over and done with.
            for (var i = 0; i < _said.Count; i++) if (_said[i].Thought is not null || _said[i].Pictures.Count > 0) _said[i] = _said[i] with { Thought = null, Pictures = [] };
            string[] pictures = [.. prompt.Where(p => p.At("type").Text() == "image").Select(p => p.At("data").Text()).OfType<string>()];
            _requests.Add(_said.Count);
            _said.Add(new Spoken("user", Text(prompt) + (pictures.Length > 0 && !model.Sees ? "\n\n(You cannot see pictures, so none has come with this. Go by the controls.)" : "")) { Pictures = model.Sees ? pictures : [] });
            await _warm.WaitAsync(stop.Token);
            string? last = null;
            for (int step = 0, alike = 0; ; step++)
            {
                MakeRoom(model);
                // One that goes on and on is asked to round off, and has nothing more to do it with.
                var isEnd = step >= MostSteps || alike >= MostAlike;
                if (isEnd) _said.Add(new Spoken("user", "Stop here. Tell the user in one or two sentences, in the language they asked in, what is done and what is not."));
                _words++;
                var answer = await _ollama.SayAsync(model, _isThorough, _said, isEnd ? [] : ToolsFor(model), Say, ct: stop.Token);
                _said.Add(answer);
                if (answer.Uses.Count > 0 && !isEnd)
                {
                    await UseAsync(answer.Uses, model.Sees, stop.Token);
                    var now = string.Join('\n', answer.Uses.Select(u => $"{u.Name} {u.Given.ToJsonString()}"));
                    alike = now == last ? alike + 1 : 0;
                    last = now;
                }
                var more = Heard();
                if (more is not null) _said.Add(new Spoken("user", more));
                if (more is null && (answer.Uses.Count == 0 || isEnd)) return End("end_turn");
            }
        }
        catch (OperationCanceledException)
        {
            // Or the next request would look like something more to do besides this one.
            _said.Add(new Spoken("assistant", "(Stopped by the user. This is not to be done any more.)"));
            return End("cancelled");
        }
        finally { lock (_gate) _stop = null; }

        static JsonObject End(string why) => new() { ["stopReason"] = why };
    }

    private async Task UseAsync(IReadOnlyList<ToolUse> uses, bool sees, CancellationToken ct)
    {
        var pictures = new List<string>();
        var done = 0;
        try
        {
            foreach (var use in uses)
            {
                var id = $"use{++_uses}";
                if (use.Name == Command)
                {
                    _said.Add(new Spoken("tool", await RunAsync(id, use.Given, ct)) { Tool = use.Name });
                    done++;
                    continue;
                }
                await UpdateAsync(new JsonObject
                {
                    ["sessionUpdate"] = "tool_call", ["toolCallId"] = id, ["name"] = $"windfall_{use.Name}", ["title"] = use.Name, ["kind"] = "other", ["status"] = "in_progress", ["rawInput"] = use.Given.DeepClone()
                });
                var answer = Useful.Contains(use.Name) ? await _use(use.Name, use.Given, ct) : null;
                var parts = (answer.At("content") as JsonArray ?? []).ToArray();
                pictures.AddRange(parts.Where(p => p.At("type").Text() == "image").Select(p => p.At("data").Text()).OfType<string>());
                var told = answer is null ? $"There is no tool called {use.Name}." : string.Join('\n', parts.Select(p => p.At("text").Text()).OfType<string>());
                if (IsUnseen(told)) told += await LookAsync(ct);
                _said.Add(new Spoken("tool", told) { Tool = use.Name });
                done++;
                await UpdateAsync(new JsonObject { ["sessionUpdate"] = "tool_call_update", ["toolCallId"] = id, ["status"] = answer is null || answer["isError"]?.ToString() == "true" ? "failed" : "completed" });
            }
            // Not all of them look at what comes with a tool's answer.
            if (pictures.Count > 0 && sees) _said.Add(new Spoken("user", "The picture:") { Pictures = pictures });
        }
        finally
        {
            // A question without an answer would be there for ever, and some are thrown by that.
            foreach (var use in uses.Skip(done)) _said.Add(new Spoken("tool", "The user stopped this.") { Tool = use.Name });
        }
    }

    /// <summary>
    /// It did something on the screen that nobody has seen the effect of. A small model takes that for done and says so, even when it is told to look first: "Trips" had been
    /// typed in a search field, and "the folder has been created" (29 December 2026). So it is shown what is there now, without being asked.
    /// </summary>
    private static bool IsUnseen(string told)
    {
        try
        {
            return told.StartsWith('{') && JsonNode.Parse(told) is JsonObject { Count: > 0 } came && came["outcomes"] is JsonArray { Count: > 0 } outcomes && came["appeared"].Text() is null &&
                (came["succeeded"]?.ToString() != "true" || outcomes[^1].At("verified")?.ToString() != "true");
        }
        catch (JsonException) { return false; }
    }

    private async Task<string> LookAsync(CancellationToken ct)
    {
        var seen = await _use("desktop_inspect", new JsonObject { ["maxElements"] = 60 }, ct);
        var text = string.Join('\n', (seen["content"] as JsonArray ?? []).Select(p => p.At("text").Text()).OfType<string>());
        return text.Length == 0 ? "" : $"\nTHE SCREEN NOW. Only what can be seen here is done:\n{text}";
    }

    /// <summary>Whether it may be run is asked in the way every assistant asks, and answered by Windfall's other half, which the model has no way to.</summary>
    private async Task<string> RunAsync(string id, JsonObject given, CancellationToken ct)
    {
        if (CommandRun.Plain(given["command"].Text() ?? "") is not { Length: > 0 } command) return "Nothing was run: there was no command in it.";
        var call = new JsonObject { ["toolCallId"] = id, ["name"] = Command, ["title"] = given["why"].Text() is { Length: > 0 } why ? why : command, ["kind"] = "execute", ["status"] = "pending", ["rawInput"] = new JsonObject { ["command"] = command } };
        await UpdateAsync(With("tool_call", "pending"));
        var isDone = false;
        try
        {
            var answer = await _line.CallAsync("session/request_permission", new JsonObject
            {
                ["sessionId"] = _conversation, ["toolCall"] = call.DeepClone(),
                ["options"] = new JsonArray(new JsonObject { ["optionId"] = "yes", ["name"] = "Run it", ["kind"] = "allow_once" }, new JsonObject { ["optionId"] = "no", ["name"] = "Do not", ["kind"] = "reject_once" })
            }, ct);
            if (answer.At("outcome").At("optionId").Text() != "yes") return "It was not run: the user did not say yes. Do not try to do the same in another way. Say what is not done.";
            await UpdateAsync(With("tool_call_update", "in_progress"));
            var said = await CommandRun.RunAsync(command, Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ct);
            isDone = true;
            return said;
        }
        finally { await UpdateAsync(With("tool_call_update", isDone ? "completed" : "failed")); }

        JsonObject With(string what, string status)
        {
            var update = (JsonObject)call.DeepClone();
            (update["sessionUpdate"], update["status"]) = (what, status);
            return update;
        }
    }

    /// <summary>
    /// What it was shown a while ago is of no more use: the screen has changed since. When there is too much of it, the beginning would be forgotten first, and that is the rules and what was asked.
    /// </summary>
    private void MakeRoom(ModelHere model)
    {
        var most = (model.Most > 0 ? Math.Min(model.Most, Ollama.Room) : Ollama.Room) * 7 / 10 - _tools.ToJsonString().Length / 4;
        if (Size() <= most) return;
        for (var i = 1; i < _said.Count - 3 && Size() > most / 2; i++)
            _said[i] = _said[i] with { Pictures = [], Thought = null, Text = i == _requests[^1] ? _said[i].Text : Cut(_said[i]) };
        // Then whole requests, from the oldest. The one that goes on is never among them.
        while (Size() > most && _requests.Count > 1)
        {
            var gone = _requests[1] - _requests[0];
            _said.RemoveRange(_requests[0], gone);
            _requests.RemoveAt(0);
            for (var i = 0; i < _requests.Count; i++) _requests[i] -= gone;
        }

        int Size() => _said.Sum(s => s.Text.Length / 3 + (s.Thought?.Length ?? 0) / 3 + s.Pictures.Count * 1500 + s.Uses.Sum(u => u.Given.ToJsonString().Length / 3));

        static string Cut(Spoken said) => said.Text.Length <= 400 || said.Role is "assistant" ? said.Text : said.Text[..300] + "\n(The rest is left out here. Look again if it is needed.)";
    }

    private JsonNode? Hear(JsonArray prompt)
    {
        lock (_gate)
        {
            if (_stop is null) return new JsonObject { ["outcome"] = "idle" };
            _heard.Add(Text(prompt));
            return new JsonObject { ["outcome"] = "injected" };
        }
    }

    private string? Heard()
    {
        lock (_gate)
        {
            if (_heard.Count == 0) return null;
            var all = string.Join("\n\n", _heard);
            _heard.Clear();
            return all;
        }
    }

    private void Stop()
    {
        lock (_gate)
            try
            {
                _stop?.Cancel();
                _warming?.Cancel();
            }
            catch (ObjectDisposedException) { /* It had just finished. */ }
    }

    private static string Text(JsonArray prompt) => string.Join("\n\n", prompt.Where(p => p.At("type").Text() == "text").Select(p => p.At("text").Text()));

    // Waited for, so that the words come in the order they were said, and all of them before the end.
    private void Say(string words) => UpdateAsync(new JsonObject { ["sessionUpdate"] = "agent_message_chunk", ["messageId"] = $"m{_words}", ["content"] = new JsonObject { ["type"] = "text", ["text"] = words } }).GetAwaiter().GetResult();

    private async Task UpdateAsync(JsonObject update)
    {
        try { await _line.TellAsync("session/update", new JsonObject { ["sessionId"] = _conversation, ["update"] = update }); }
        catch (IOException) { /* Nobody listens any more, and then this ends too. */ }
    }

    public void Dispose()
    {
        _gone.Cancel();
        _line.Dispose();
        _ollama.Dispose();
        _gone.Dispose();
    }
}
