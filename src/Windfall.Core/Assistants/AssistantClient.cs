using System.Diagnostics;
using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace Windfall.Core.Assistants;

/// <summary>How much thought a request is worth.</summary>
public enum Thought { Quick, Thorough }

/// <param name="Text">What the user said and what is on the screen.</param>
/// <param name="Rules">What the assistant has to know before the first request of a conversation.</param>
/// <param name="Picture">The window as a JPEG picture, when the question is about how something looks.</param>
public sealed record AssistantRequest(string Text, string Rules, Thought Thought, byte[]? Picture = null);

/// <param name="Text">What the assistant wrote last, after everything it did.</param>
/// <param name="Acted">True when it used Windfall's tools to do something.</param>
/// <param name="ShowedAnswer">True when it has already shown its answer with the tool for that.</param>
public sealed record AssistantReply(string Text, bool Acted, bool ShowedAnswer);

/// <summary>Something the assistant wants to do by other means than Windfall's own tools.</summary>
/// <param name="What">The command, file or address, in full.</param>
public sealed record OutsideStep(string Kind, string What);

public sealed record AssistantModel(string Id, string Name);

/// <summary>Why the assistant could not be asked, in words for the user.</summary>
public sealed class AssistantProblem(string message, Assistant? signInTo = null, Exception? inner = null) : Exception(message, inner)
{
    /// <summary>The assistant that has to be signed in to first, when that is what is wrong.</summary>
    public Assistant? SignInTo { get; } = signInTo;

    /// <summary>True when there is no assistant on the computer.</summary>
    public bool NothingInstalled { get; init; }
}

/// <summary>
/// Windfall's side of the conversation with the user's own assistant. The program is started when it is first needed and kept, since
/// starting it takes a second or two and an answer should not have to wait for that.
/// </summary>
public sealed partial class AssistantClient : IAsyncDisposable
{
    /// <summary>The two ends of the conversation, and the program behind them.</summary>
    public sealed record Line(Stream To, Stream From, IDisposable Program);

    // Quick enough for "press Save", in the order they were measured on 19 December 2026. Other assistants choose for themselves.
    private static readonly string[] Quickest = ["gemini-helium", "gemini-4-hydrogen"];

    private readonly Assistant _assistant;
    private readonly string _toolsFile, _folder, _version;
    private readonly string? _model;
    private readonly int _requestsPerConversation;
    private readonly Func<Assistant, string, Line> _start;
    private readonly SemaphoreSlim _one = new(1, 1);

    private Line? _line;
    private AcpConnection? _connection;
    private string? _conversation;
    private int _asked;
    private volatile bool _startOver;
    private bool _seesPictures;
    private JsonArray _options = [];
    private string? _ownModel;
    private Turn? _turn;

    /// <param name="toolsFile">Windfall.Mcp.exe, which gives the assistant its hands.</param>
    /// <param name="folder">The folder the assistant works in. Not one with the user's own files.</param>
    /// <param name="model">The model the user has chosen, or null to let Windfall choose.</param>
    public AssistantClient(Assistant assistant, string toolsFile, string folder, string? model = null, int requestsPerConversation = 25, Func<Assistant, string, Line>? start = null)
    {
        (_assistant, _toolsFile, _folder, _model, _start) = (assistant, toolsFile, folder, model, start ?? Start);
        _requestsPerConversation = Math.Max(1, requestsPerConversation);
        _version = typeof(AssistantClient).Assembly.GetName().Version?.ToString(3) ?? "0";
    }

    public string Name => _assistant.Name;

    public Assistant Assistant => _assistant;

    /// <summary>Asked before the assistant does something by itself, such as running a command. Windfall's own tools have their own questions.</summary>
    public Func<OutsideStep, CancellationToken, Task<bool>>? MayDo { get; set; }

    /// <summary>What the assistant is doing by itself just now, in its own words.</summary>
    public event Action<string>? Doing;

    /// <summary>The answer so far, while it is being written.</summary>
    public event Action<string>? Writing;

    /// <summary>The models the assistant offers. Empty until it has been started.</summary>
    public IReadOnlyList<AssistantModel> Models { get; private set; } = [];

    /// <summary>Gets everything ready, so that the first request does not have to wait for it.</summary>
    public async Task PrepareAsync(CancellationToken ct = default)
    {
        await OneAtATimeAsync(async () =>
        {
            await OpenConversationAsync(ct);
            return true;
        }, ct);
    }

    /// <summary>The next request begins a new conversation.</summary>
    public void StartOver() => _startOver = true;

    public Task<AssistantReply> AskAsync(AssistantRequest request, CancellationToken ct = default)
    {
        return OneAtATimeAsync(async () =>
        {
            await OpenConversationAsync(ct);
            await SetThoughtAsync(request.Thought, ct);

            var content = new JsonArray { Text(_asked == 0 ? $"{request.Rules}\n\n{request.Text}" : request.Text) };
            if (request.Picture is { } picture && _seesPictures)
                content.Add(new JsonObject { ["type"] = "image", ["mimeType"] = "image/jpeg", ["data"] = Convert.ToBase64String(picture) });

            var turn = new Turn(_assistant.Id == "codex", ct);
            _turn = turn;
            _asked++;
            var answer = _connection!.CallAsync("session/prompt", new JsonObject { ["sessionId"] = _conversation, ["prompt"] = content }, CancellationToken.None);
            try { await answer.WaitAsync(ct); }
            catch (OperationCanceledException)
            {
                await CancelAsync();
                // It has a moment to stop by itself. One that does not is started afresh, or the next request would have to wait for this one.
                if (await Task.WhenAny(answer, Task.Delay(4000)) != answer) Close();
                else _ = answer.Exception;
                throw;
            }
            finally { _turn = null; }
            return turn.Reply();
        }, ct);

        static JsonObject Text(string text) => new() { ["type"] = "text", ["text"] = text };
    }

    private async Task<T> OneAtATimeAsync<T>(Func<Task<T>> work, CancellationToken ct)
    {
        await _one.WaitAsync(ct);
        try { return await work(); }
        catch (Exception ex) when (ex is IOException or AcpException or TimeoutException)
        {
            // Whatever went wrong, the next request gets a program that has just been started.
            Close();
            throw ex switch
            {
                AcpException { Code: AcpException.SignInNeeded } => new AssistantProblem($"Sign in to {Name} once, and ask again.", _assistant, ex),
                TimeoutException => new AssistantProblem($"{Name} took too long to start. Try again.", inner: ex),
                _ => new AssistantProblem($"{Name} could not answer. {ex.Message}", inner: ex)
            };
        }
        finally { _one.Release(); }
    }

    private async Task CancelAsync()
    {
        try { if (_connection is { } c && _conversation is { } id) await c.TellAsync("session/cancel", new JsonObject { ["sessionId"] = id }); }
        catch (IOException) { /* It has closed, which is a way of stopping too. */ }
    }

    private async Task OpenConversationAsync(CancellationToken ct)
    {
        if (_connection is { Closed.IsCompleted: true }) Close();
        if (_connection is null)
        {
            try { _line = _start(_assistant, _folder); }
            catch (System.ComponentModel.Win32Exception ex) { throw new IOException(ex.Message, ex); }
            _seesPictures = false;
            _connection = new AcpConnection(_line.To, _line.From) { Told = OnTold, Asked = OnAskedAsync };
            _connection.Open();
            // The first start can include fetching the program itself.
            var hello = await _connection.CallAsync("initialize", new JsonObject
            {
                ["protocolVersion"] = 1,
                ["clientCapabilities"] = new JsonObject { ["fs"] = new JsonObject { ["readTextFile"] = false, ["writeTextFile"] = false }, ["terminal"] = false },
                ["clientInfo"] = new JsonObject { ["name"] = "windfall", ["title"] = "Windfall", ["version"] = _version }
            }, ct).WaitAsync(TimeSpan.FromSeconds(90), ct);
            _seesPictures = hello?["agentCapabilities"]?["promptCapabilities"]?["image"]?.GetValue<bool>() == true;
        }

        if (_conversation is not null && !_startOver && _asked < _requestsPerConversation) return;
        _startOver = false;
        Directory.CreateDirectory(_folder);
        var opened = await _connection.CallAsync("session/new", new JsonObject
        {
            ["cwd"] = _folder,
            ["mcpServers"] = new JsonArray(new JsonObject { ["name"] = "windfall", ["command"] = _toolsFile, ["args"] = new JsonArray(), ["env"] = new JsonArray() })
        }, ct).WaitAsync(TimeSpan.FromSeconds(45), ct);
        _conversation = opened?["sessionId"]?.GetValue<string>() ?? throw new IOException("it did not open a conversation.");
        _asked = 0;
        KeepOptions(opened?["configOptions"] as JsonArray);
        _ownModel = Option("model")?["currentValue"]?.GetValue<string>();
        Models = [.. Values(Option("model")).Select(v => new AssistantModel(v.Id, v.Name))];
    }

    // Assistants describe what can be chosen with the same few categories, whatever they call them.
    private JsonObject? Option(string category) => _options.OfType<JsonObject>().FirstOrDefault(o => o["category"]?.GetValue<string>() == category && o["type"]?.GetValue<string>() == "select");

    private static IEnumerable<(string Id, string Name)> Values(JsonObject? option) =>
        (option?["options"] as JsonArray ?? []).OfType<JsonObject>()
            .SelectMany(v => v["options"] is JsonArray group ? group.OfType<JsonObject>() : [v])
            .Where(v => v["value"] is not null)
            .Select(v => (v["value"]!.GetValue<string>(), v["name"]?.GetValue<string>() ?? v["value"]!.GetValue<string>()));

    private async Task SetThoughtAsync(Thought thought, CancellationToken ct)
    {
        var models = Values(Option("model")).Select(v => v.Id).ToArray();
        var model = _model is not null && models.Contains(_model) ? _model
            : thought == Thought.Quick ? Quickest.FirstOrDefault(models.Contains) ?? _ownModel
            : _ownModel;
        await ChooseAsync("model", model, ct);

        // Read again: another model can have other levels.
        var levels = Values(Option("thought_level")).Select(v => v.Id).ToArray();
        string[] wanted = thought == Thought.Quick ? ["low", "minimal", "none", "off", "medium"] : ["high", "xhigh", "max", "medium"];
        await ChooseAsync("thought_level", wanted.FirstOrDefault(w => levels.Contains(w, StringComparer.OrdinalIgnoreCase)), ct);
    }

    private async Task ChooseAsync(string category, string? value, CancellationToken ct)
    {
        if (value is null || Option(category) is not { } option || option["currentValue"]?.GetValue<string>() == value) return;
        try
        {
            var now = await _connection!.CallAsync("session/set_config_option", new JsonObject { ["sessionId"] = _conversation, ["configId"] = option["id"]!.GetValue<string>(), ["value"] = value }, ct)
                .WaitAsync(TimeSpan.FromSeconds(10), ct);
            KeepOptions(now?["configOptions"] as JsonArray);
        }
        catch (AcpException) { /* The plan does not include it, perhaps. It answers all the same. */ }
    }

    private void KeepOptions(JsonArray? options)
    {
        if (options is not null) _options = (JsonArray)options.DeepClone();
    }

    private void OnTold(string method, JsonObject parameters)
    {
        if (method != "session/update" || parameters["update"] is not JsonObject update || parameters["sessionId"]?.GetValue<string>() != _conversation) return;
        var turn = _turn;
        switch (update["sessionUpdate"]?.GetValue<string>())
        {
            case "agent_message_chunk":
                var words = update["content"]?["text"]?.GetValue<string>();
                if (turn is null || string.IsNullOrEmpty(words)) break;
                var soFar = turn.Add(words);
                Writing?.Invoke(soFar);
                break;
            case "tool_call" or "tool_call_update":
                if (turn?.Add(update) is { } outside) Doing?.Invoke(outside);
                break;
            case "config_option_update":
                KeepOptions(update["configOptions"] as JsonArray);
                break;
        }
    }

    private async Task<JsonNode?> OnAskedAsync(string method, JsonObject parameters)
    {
        if (method != "session/request_permission") return null;
        var turn = _turn;
        var options = (parameters["options"] as JsonArray ?? []).OfType<JsonObject>().ToArray();
        if (turn is null || turn.Stopped.IsCancellationRequested) return Outcome(null);

        var step = turn.Find(parameters["toolCall"] as JsonObject ?? []);
        var allowed = step.IsWindfalls;
        if (!allowed && MayDo is { } ask)
        {
            try { allowed = await ask(step.Outside(), turn.Stopped); }
            catch (OperationCanceledException) { return Outcome(null); }
        }
        if (turn.Stopped.IsCancellationRequested) return Outcome(null);

        // "Always" is the user's to say and not Windfall's, so only this once is ever answered.
        var kind = allowed ? "allow_once" : "reject_once";
        return Outcome(options.FirstOrDefault(o => o["kind"]?.GetValue<string>() == kind)?["optionId"]?.GetValue<string>());

        static JsonObject Outcome(string? option) => new()
        {
            ["outcome"] = option is null ? new JsonObject { ["outcome"] = "cancelled" } : new JsonObject { ["outcome"] = "selected", ["optionId"] = option }
        };
    }

    /// <summary>One request and what came of it.</summary>
    private sealed class Turn(bool isCodex, CancellationToken stopped)
    {
        private readonly Dictionary<string, Step> _steps = [];
        private readonly StringBuilder _all = new(), _last = new();
        private readonly Lock _gate = new();

        public CancellationToken Stopped { get; } = stopped;

        public string Add(string words)
        {
            lock (_gate)
            {
                _all.Append(words);
                return _last.Append(words).ToString();
            }
        }

        /// <returns>What to show, when the assistant has begun on something that is not one of Windfall's tools.</returns>
        public string? Add(JsonObject update)
        {
            lock (_gate)
            {
                var isNew = !_steps.ContainsKey(update["toolCallId"]?.GetValue<string>() ?? string.Empty);
                var step = Keep(update);
                if (!isNew) return null;
                // "I'll open it now" was said before the work and is not the answer.
                _last.Clear();
                // Its own housekeeping is nothing to show.
                return step.IsWindfalls || step.Title.Length == 0 || step.Kind is "other" or "think" ? null : step.Title;
            }
        }

        public Step Find(JsonObject call) { lock (_gate) return Keep(call); }

        private Step Keep(JsonObject call)
        {
            var id = call["toolCallId"]?.GetValue<string>() ?? string.Empty;
            return _steps[id] = (_steps.GetValueOrDefault(id) ?? new Step(isCodex)).With(call);
        }

        public AssistantReply Reply()
        {
            lock (_gate)
            {
                var tools = _steps.Values.Select(s => s.Tool).OfType<string>().ToArray();
                var text = _last.Length > 0 ? _last : tools.Length == 0 ? _all : new StringBuilder();
                return new AssistantReply(text.ToString().Trim(), tools.Any(t => t is "desktop_act_batch" or "desktop_macro_run" or "desktop_overlay_guide"), tools.Contains("desktop_show_card"));
            }
        }
    }

    /// <summary>A tool the assistant uses. What is known about it arrives bit by bit.</summary>
    private sealed partial record Step(bool IsCodex, string Name = "", string Title = "", string Kind = "other", JsonObject? Input = null, string Place = "")
    {
        /// <summary>The name of the Windfall tool this is, or null when it is something else. The title is the assistant's own text and proves nothing.</summary>
        public string? Tool =>
            // Codex gives no name, and wraps what every such tool is given in the same three. From others it would be the model's own words.
            IsCodex && Name.Length == 0 && Input is { Count: 3 } codex && codex["server"]?.ToString() == "windfall" && codex.ContainsKey("arguments") ? codex["tool"]?.ToString() ?? string.Empty
            : Name == "call_mcp_tool" && Input?["ServerName"]?.ToString() is "windfall" or "windfall_windfall" ? Input["ToolName"]?.ToString() ?? string.Empty
            : Prefixed().Match(Name) is { Success: true } match ? match.Groups["tool"].Value
            : null;

        public bool IsWindfalls => Tool is not null;

        // mcp__windfall__desktop_inspect (Claude, Codex), windfall-desktop_inspect (Copilot), windfall_desktop_inspect (OpenCode), windfall__desktop_inspect (Goose)
        [GeneratedRegex(@"^(?:mcp_+)?windfall[-_./:]+(?<tool>desktop_[a-z_]+)$")]
        private static partial Regex Prefixed();

        public Step With(JsonObject call) => this with
        {
            Name = call["_meta"]?["claudeCode"]?["toolName"]?.ToString() ?? call["name"]?.ToString() ?? Name,
            Title = call["title"]?.ToString() ?? Title,
            Kind = call["kind"]?.ToString() ?? Kind,
            Input = call["rawInput"] as JsonObject is { Count: > 0 } input ? (JsonObject)input.DeepClone() : Input,
            Place = (call["locations"] as JsonArray)?.OfType<JsonObject>().FirstOrDefault()?["path"]?.ToString() ?? Place
        };

        public OutsideStep Outside()
        {
            string? Given(params string[] names) => names.Select(n => Input?[n]?.ToString()).FirstOrDefault(v => !string.IsNullOrWhiteSpace(v));
            var what = Kind switch
            {
                "execute" => Given("CommandLine", "command", "cmd"),
                "fetch" => Given("url", "Url", "URL"),
                "edit" or "delete" or "move" or "read" => Place.Length > 0 ? Place : Given("file_path", "path", "Path", "TargetFile"),
                _ => null
            };
            return new OutsideStep(Kind, what ?? (Title.Length > 0 ? Title : Name));
        }
    }

    private void Close()
    {
        _connection?.Dispose();
        _line?.Program.Dispose();
        (_connection, _line, _conversation) = (null, null, null);
    }

    public async ValueTask DisposeAsync()
    {
        await CancelAsync();
        Close();
    }

    private static Line Start(Assistant assistant, string folder)
    {
        Directory.CreateDirectory(folder);
        var start = new ProcessStartInfo(assistant.File)
        {
            WorkingDirectory = folder, UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
        };
        foreach (var argument in assistant.Arguments) start.ArgumentList.Add(argument);
        var process = Process.Start(start) ?? throw new IOException("Windows did not start it.");
        // What it writes to its log has to go somewhere, or it stops when the pipe is full.
        process.ErrorDataReceived += (_, _) => { };
        process.BeginErrorReadLine();
        return new Line(process.StandardInput.BaseStream, process.StandardOutput.BaseStream, new Running(process));
    }

    private sealed class Running(Process process) : IDisposable
    {
        public void Dispose()
        {
            // Npx and its kind start the real program as a child of their own.
            try { if (!process.HasExited) process.Kill(entireProcessTree: true); }
            catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception or AggregateException) { /* It ended by itself just now. */ }
            process.Dispose();
        }
    }
}
