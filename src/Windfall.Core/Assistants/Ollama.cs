using System.Diagnostics;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>A model that is on this computer and can use tools.</summary>
/// <param name="Sees">It can be shown a picture.</param>
/// <param name="Quick">What it is told so that it answers without thinking first. Null for one that never thinks.</param>
/// <param name="Thorough">What it is told so that it does.</param>
/// <param name="Most">How much it can keep in mind, in tokens.</param>
public sealed record ModelHere(string Id, bool Sees, string? Quick = null, string? Thorough = null, int Most = 0);

/// <summary>A tool it wants used, and what with.</summary>
public sealed record ToolUse(string Name, JsonObject Given);

/// <summary>Something said in a conversation with a model.</summary>
/// <param name="Role">system, user, assistant or tool.</param>
public sealed record Spoken(string Role, string Text)
{
    /// <summary>In Base64.</summary>
    public IReadOnlyList<string> Pictures { get; init; } = [];
    public IReadOnlyList<ToolUse> Uses { get; init; } = [];
    /// <summary>Which tool this is the answer of.</summary>
    public string? Tool { get; init; }
    /// <summary>What it thought before it said this. Given back to it for as long as the same request goes on.</summary>
    public string? Thought { get; init; }
}

/// <summary>
/// The models people run on their own computer with Ollama (docs.ollama.com/api, read on 27 December 2026). Its own way of speaking and not the one like OpenAI's, for there
/// it cannot be told how much to keep in mind, and forgets the beginning after 4,096 tokens on most computers.
/// </summary>
public sealed class Ollama : IDisposable
{
    /// <summary>How the program with the conversation is told where Ollama is.</summary>
    public const string PlaceVariable = "WINDFALL_OLLAMA";

    // Enough for what a request takes. Each doubling takes memory from the graphics card that the model itself needs to be quick.
    internal const int Room = 16384;

    private readonly HttpClient _http;
    private readonly Func<Process?> _start;

    /// <param name="program">Ollama itself, which is started when it does not run.</param>
    public Ollama(string? program = null) : this(new HttpClient { BaseAddress = Address(Environment.GetEnvironmentVariable("OLLAMA_HOST")), Timeout = Timeout.InfiniteTimeSpan }, () => Serve(program)) { }

    internal Ollama(HttpClient http, Func<Process?>? start = null) => (_http, _start) = (http, start ?? (() => null));

    /// <summary>Where it answers. Somebody can have moved it, and "0.0.0.0" says who may ask and not where to.</summary>
    internal static Uri Address(string? told)
    {
        var said = told?.Trim() is { Length: > 0 } own ? own : "127.0.0.1:11434";
        if (!Uri.TryCreate(said.Contains("://", StringComparison.Ordinal) ? said : $"http://{said}", UriKind.Absolute, out var at)) return new Uri("http://127.0.0.1:11434/");
        var isWithout = at.IsDefaultPort && !said.EndsWith($":{at.Port}", StringComparison.Ordinal);
        return new UriBuilder(at.Scheme, at.Host is "0.0.0.0" or "[::]" ? "127.0.0.1" : at.Host, isWithout ? 11434 : at.Port).Uri;
    }

    /// <summary>Whether anything has been fetched to it. Without a model it is of no use yet, and is offered like something that is not here.</summary>
    internal static bool HasModels(string? folder = null)
    {
        folder ??= Environment.GetEnvironmentVariable("OLLAMA_MODELS") is { Length: > 0 } own ? own : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".ollama", "models");
        try { return Directory.Exists(Path.Combine(folder, "manifests")) && Directory.EnumerateFiles(Path.Combine(folder, "manifests"), "*", SearchOption.AllDirectories).Any(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return false; }
    }

    /// <summary>
    /// The model to begin with on this computer, and how large it is to fetch in GB. It has to have room on the graphics card, or it takes minutes for what should take seconds.
    /// From ollama.com/library on 27 December 2026: each can use tools and see. Whoever knows a better one fetches it and chooses it in the settings.
    /// </summary>
    public static (string Model, double Size) ToBeginWith(double memoryOfCard) => memoryOfCard >= 20 ? ("qwen3.8:27b", 18) : memoryOfCard >= 7 ? ("qwen3.5:9b", 6.6) : ("qwen3.5:4b", 3.4);

    /// <summary>The memory of the largest graphics card, in GB. 0 when Windows does not tell.</summary>
    public static double MemoryOfCard()
    {
        if (!OperatingSystem.IsWindows()) return 0;
        var most = 0L;
        try
        {
            // Where the driver of each card says what it has. The number of 32 bits beside it stops at 4 GB.
            using var cards = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            foreach (var name in cards?.GetSubKeyNames().Where(n => n.All(char.IsAsciiDigit)) ?? [])
            {
                using var card = cards!.OpenSubKey(name);
                if (card?.GetValue("HardwareInformation.qwMemorySize") is long size) most = Math.Max(most, size);
            }
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or System.Security.SecurityException) { return 0; }
        return most / 1024d / 1024 / 1024;
    }

    private static Process? Serve(string? program)
    {
        if (program is null || !File.Exists(program)) return null;
        try { return Process.Start(new ProcessStartInfo(program, "serve") { UseShellExecute = false, CreateNoWindow = true }); }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException) { return null; }
    }

    /// <summary>Those that can use tools, with the ones that see first and otherwise the newest.</summary>
    /// <exception cref="AcpException">Ollama does not answer.</exception>
    public async Task<IReadOnlyList<ModelHere>> ModelsAsync(CancellationToken ct = default)
    {
        await RunsAsync(ct);
        var all = await SendAsync(HttpMethod.Get, "api/tags", null, ct);
        var names = (all.At("models") as JsonArray ?? []).Select(m => m.At("name").Text()).OfType<string>().Take(40);
        var known = await Task.WhenAll(names.Select(n => AboutAsync(n, ct)));
        return [.. known.OfType<ModelHere>().OrderByDescending(m => m.Sees)];
    }

    private async Task<ModelHere?> AboutAsync(string name, CancellationToken ct)
    {
        JsonNode? about;
        // One that is broken says so, and the others are as good as before.
        try { about = await SendAsync(HttpMethod.Post, "api/show", new JsonObject { ["model"] = name }, ct); }
        catch (AcpException) { return null; }
        var can = (about.At("capabilities") as JsonArray ?? []).Select(c => c.Text()).ToHashSet();
        if (!can.Contains("tools")) return null;
        var most = (about.At("model_info") as JsonObject ?? []).Where(p => p.Key.EndsWith(".context_length", StringComparison.Ordinal)).Select(p => p.Value is JsonValue v && v.TryGetValue<int>(out var n) ? n : 0).FirstOrDefault();
        if (!can.Contains("thinking")) return new ModelHere(name, can.Contains("vision"), Most: most);
        // "true" and "false" for most, and words such as "low" and "high" for some. An older Ollama does not tell which.
        var ways = (about.At("thinking").At("values") as JsonArray ?? []).Select(v => v?.ToJsonString()).OfType<string>().ToArray();
        return new ModelHere(name, can.Contains("vision"), new[] { "false", "\"off\"", "\"low\"" }.FirstOrDefault(ways.Contains) ?? (ways.Length > 0 ? ways[0] : "false"),
            new[] { "true", "\"high\"" }.FirstOrDefault(ways.Contains) ?? (ways.Length > 0 ? ways[^1] : "true"), most);
    }

    /// <summary>Says something to a model and listens to all of its answer.</summary>
    /// <param name="words">Told each bit of the answer as it comes.</param>
    /// <param name="most">How many tokens it may answer with. Null for as many as it takes.</param>
    public async Task<Spoken> SayAsync(ModelHere model, bool isThorough, IEnumerable<Spoken> said, JsonArray tools, Action<string>? words = null, int? most = null, CancellationToken ct = default)
    {
        var options = new JsonObject { ["num_ctx"] = model.Most > 0 ? Math.Min(model.Most, Room) : Room };
        if (most is { } few) options["num_predict"] = few;
        var ask = new JsonObject
        {
            ["model"] = model.Id, ["messages"] = new JsonArray([.. said.Select(s => Written(s, model.Sees))]), ["tools"] = tools.DeepClone(), ["stream"] = true, ["keep_alive"] = "15m", ["options"] = options
        };
        if ((isThorough ? model.Thorough : model.Quick) is { } way) ask["think"] = JsonNode.Parse(way);

        using var request = new HttpRequestMessage(HttpMethod.Post, "api/chat") { Content = Body(ask) };
        using var answer = await Reached(() => _http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct));
        if (!answer.IsSuccessStatusCode) throw Wrong(await answer.Content.ReadAsStringAsync(ct));
        using var lines = new StreamReader(await answer.Content.ReadAsStreamAsync(ct), Encoding.UTF8);
        StringBuilder text = new(), thought = new();
        var uses = new List<ToolUse>();
        while (await Reached(() => lines.ReadLineAsync(ct).AsTask()) is { } line)
        {
            if (line.Length == 0) continue;
            var part = Parsed(line);
            if (part.At("error") is not null) throw Wrong(line);
            var message = part.At("message");
            thought.Append(message.At("thinking").Text());
            if (message.At("content").Text() is { Length: > 0 } bit)
            {
                text.Append(bit);
                words?.Invoke(bit);
            }
            foreach (var call in (message.At("tool_calls") as JsonArray ?? []).Select(c => c.At("function")))
                if (call.At("name").Text() is { } name) uses.Add(new ToolUse(name, Given(call.At("arguments"))));
        }
        return new Spoken("assistant", text.ToString()) { Uses = uses, Thought = thought.Length > 0 ? thought.ToString() : null };
    }

    /// <summary>Fetches a model from Ollama's library.</summary>
    /// <param name="tell">How much of it is here, from 0 to 1.</param>
    public async Task FetchAsync(string model, Action<double> tell, CancellationToken ct)
    {
        await RunsAsync(ct);
        using var request = new HttpRequestMessage(HttpMethod.Post, "api/pull") { Content = Body(new JsonObject { ["model"] = model }) };
        using var answer = await Reached(() => _http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct));
        if (!answer.IsSuccessStatusCode) throw Wrong(await answer.Content.ReadAsStringAsync(ct));
        using var lines = new StreamReader(await answer.Content.ReadAsStreamAsync(ct), Encoding.UTF8);
        while (await Reached(() => lines.ReadLineAsync(ct).AsTask()) is { } line)
        {
            var part = line.Length == 0 ? null : Parsed(line);
            if (part.At("error") is not null) throw Wrong(line);
            // The parts that come beside the model itself are small, and would make it jump from all to nothing.
            if (Number(part.At("total")) is > 100_000_000 and var all) tell((double)Number(part.At("completed")) / all);
        }

        static long Number(JsonNode? node) => node is JsonValue value && value.TryGetValue<long>(out var number) ? number : 0;
    }

    /// <summary>Sees to it that it answers. It usually runs already, since it starts with Windows.</summary>
    private async Task RunsAsync(CancellationToken ct)
    {
        if (await AnswersAsync(ct)) return;
        using var program = _start();
        for (var tries = 0; program is not null && tries < 60; tries++)
        {
            await Task.Delay(250, ct);
            if (await AnswersAsync(ct)) return;
        }
        throw new AcpException(-32603, "Ollama does not answer. Open it, and ask again.");
    }

    private async Task<bool> AnswersAsync(CancellationToken ct)
    {
        using var soon = CancellationTokenSource.CreateLinkedTokenSource(ct);
        soon.CancelAfter(TimeSpan.FromSeconds(3));
        try { using var answer = await _http.GetAsync("api/version", soon.Token); return answer.IsSuccessStatusCode; }
        catch (HttpRequestException) { return false; }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested) { return false; }
    }

    private async Task<JsonNode?> SendAsync(HttpMethod how, string what, JsonObject? body, CancellationToken ct)
    {
        using var request = new HttpRequestMessage(how, what) { Content = body is null ? null : Body(body) };
        using var answer = await Reached(() => _http.SendAsync(request, ct));
        var said = await answer.Content.ReadAsStringAsync(ct);
        return answer.IsSuccessStatusCode ? Parsed(said) : throw Wrong(said);
    }

    private static async Task<T> Reached<T>(Func<Task<T>> ask)
    {
        try { return await ask(); }
        catch (Exception ex) when (ex is HttpRequestException or IOException or SocketException) { throw new AcpException(-32603, "Ollama stopped answering. Ask again."); }
    }

    private static JsonNode? Parsed(string said)
    {
        try { return JsonNode.Parse(said); }
        catch (JsonException) { return null; }
    }

    // {"error":"..."}, in its own words, which say what is wrong: too little memory, for one.
    private static AcpException Wrong(string said) => new(-32603, Parsed(said).At("error") is { } error ? $"Ollama says: {error.Text() ?? error.At("message").Text() ?? "something went wrong"}" : "Ollama could not do it.");

    private static StringContent Body(JsonObject what) => new(what.ToJsonString(), Encoding.UTF8, "application/json");

    // Some models write it as text.
    private static JsonObject Given(JsonNode? given) => given switch
    {
        JsonObject parts => (JsonObject)parts.DeepClone(),
        JsonValue value when value.TryGetValue<string>(out var text) => Parsed(text) as JsonObject ?? [],
        _ => []
    };

    private static JsonNode Written(Spoken said, bool sees)
    {
        var message = new JsonObject { ["role"] = said.Role, ["content"] = said.Text };
        if (sees && said.Pictures.Count > 0) message["images"] = new JsonArray([.. said.Pictures.Select(p => (JsonNode)p)]);
        if (said.Thought is { } thought) message["thinking"] = thought;
        if (said.Tool is { } tool) message["tool_name"] = tool;
        if (said.Uses.Count > 0)
            message["tool_calls"] = new JsonArray([.. said.Uses.Select((u, i) => (JsonNode)new JsonObject { ["type"] = "function", ["function"] = new JsonObject { ["index"] = i, ["name"] = u.Name, ["arguments"] = u.Given.DeepClone() } })]);
        return message;
    }

    public void Dispose() => _http.Dispose();
}
