using System.Collections.Concurrent;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>The assistant answered with an error of its own.</summary>
public sealed class AcpException(int code, string message, JsonNode? details = null) : Exception(message)
{
    public const int SignInNeeded = -32000, PlanUsedUp = -32003;
    public int Code { get; } = code;
    public JsonNode? Details { get; } = details;
}

/// <summary>
/// One line of JSON at a time with a program that speaks the Agent Client Protocol (agentclientprotocol.com), the open standard
/// that editors use to talk to assistants. Knows nothing of what is said; see <see cref="AssistantClient"/>.
/// </summary>
public sealed class AcpConnection : IDisposable
{
    // Long enough for a busy computer. A program that has not read a line by then has stopped reading.
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(10);

    private readonly Stream _to;
    private readonly StreamReader _from;
    private readonly SemaphoreSlim _writing = new(1, 1);
    private readonly ConcurrentDictionary<long, TaskCompletionSource<JsonNode?>> _waiting = new();
    private readonly TaskCompletionSource _closed = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private long _lastId;

    public AcpConnection(Stream toAssistant, Stream fromAssistant)
    {
        _to = toAssistant;
        _from = new StreamReader(fromAssistant, new UTF8Encoding(false));
    }

    /// <summary>Something the assistant tells without waiting for an answer.</summary>
    public Action<string, JsonObject>? Told { get; init; }

    /// <summary>Something the assistant asks. Null says that Windfall does not do that.</summary>
    public Func<string, JsonObject, Task<JsonNode?>>? Asked { get; init; }

    public Task Closed => _closed.Task;

    /// <summary>Begins to read. Called once, when the handlers are in place.</summary>
    public void Open() => _ = Task.Run(ReadAsync);

    public async Task<JsonNode?> CallAsync(string method, JsonObject parameters, CancellationToken ct = default)
    {
        var id = Interlocked.Increment(ref _lastId);
        var answer = new TaskCompletionSource<JsonNode?>(TaskCreationOptions.RunContinuationsAsynchronously);
        _waiting[id] = answer;
        try
        {
            if (_closed.Task.IsCompleted) throw new IOException("The assistant has closed.");
            await WriteAsync(new JsonObject { ["jsonrpc"] = "2.0", ["id"] = id, ["method"] = method, ["params"] = parameters });
            return await answer.Task.WaitAsync(ct);
        }
        finally { _waiting.TryRemove(id, out _); }
    }

    public Task TellAsync(string method, JsonObject parameters) =>
        WriteAsync(new JsonObject { ["jsonrpc"] = "2.0", ["method"] = method, ["params"] = parameters });

    private async Task WriteAsync(JsonObject message)
    {
        var line = Encoding.UTF8.GetBytes(message.ToJsonString() + "\n");
        if (_closed.Task.IsCompleted) throw new IOException("The assistant has closed.");
        if (!await _writing.WaitAsync(Patience)) throw new IOException("The assistant has stopped reading.");
        var writing = Task.Run(WriteOutAsync);
        try { await writing.WaitAsync(Patience); }
        catch (ObjectDisposedException ex) { throw new IOException("The assistant has closed.", ex); }
        catch (TimeoutException ex)
        {
            // Half a line may have been written. Nothing can be said after that.
            _ = writing.ContinueWith(t => _ = t.Exception, CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted, TaskScheduler.Default);
            IsGone("The assistant has stopped reading.");
            throw new IOException("The assistant has stopped reading.", ex);
        }
        // While half a line is on its way there is no room for another.
        finally { if (writing.IsCompleted) _writing.Release(); }

        async Task WriteOutAsync()
        {
            await _to.WriteAsync(line);
            await _to.FlushAsync();
        }
    }

    private async Task ReadAsync()
    {
        try
        {
            while (await _from.ReadLineAsync() is { } line)
            {
                JsonObject? message;
                // Some programs write a greeting or a warning among the messages.
                try { message = JsonNode.Parse(line) as JsonObject; }
                catch (JsonException) { continue; }
                // One message that makes no sense is not the end of the conversation.
                try { if (message is not null) Receive(message); }
                catch (Exception ex) when (ex is not (OutOfMemoryException or IOException or ObjectDisposedException)) { }
            }
        }
        catch (Exception ex) when (ex is IOException or ObjectDisposedException) { /* It has gone; those waiting are told below. */ }
        finally { IsGone("The assistant closed before it had answered."); }
    }

    private void IsGone(string why)
    {
        _closed.TrySetResult();
        foreach (var waiting in _waiting.Values) waiting.TrySetException(new IOException(why));
    }

    private void Receive(JsonObject message)
    {
        var id = message["id"];
        if (message["method"].Text() is { } method)
        {
            var parameters = message["params"] as JsonObject ?? [];
            if (id is null) Told?.Invoke(method, parameters);
            else _ = ReplyAsync(id.DeepClone(), method, parameters);
            return;
        }

        if (id is not JsonValue value || !value.TryGetValue<long>(out var number) || !_waiting.TryGetValue(number, out var answer)) return;
        if (message["error"] is JsonObject error)
            answer.TrySetException(new AcpException(error["code"] is JsonValue code && code.TryGetValue<int>(out var known) ? known : 0, error["message"].Text() ?? "The assistant reported an error.", error["data"]?.DeepClone()));
        else
            answer.TrySetResult(message["result"]?.DeepClone());
    }

    private async Task ReplyAsync(JsonNode id, string method, JsonObject parameters)
    {
        JsonNode? result = null;
        AcpException? wrong = null;
        try { result = Asked is null ? null : await Asked(method, parameters); }
        catch (AcpException ex) { wrong = ex; }
        catch (Exception ex) when (ex is not OutOfMemoryException) { /* An unanswered question would leave the assistant waiting for ever. */ }

        var reply = new JsonObject { ["jsonrpc"] = "2.0", ["id"] = id };
        if (result is not null) reply["result"] = result;
        else if (wrong is not null) reply["error"] = new JsonObject { ["code"] = wrong.Code, ["message"] = wrong.Message };
        else reply["error"] = new JsonObject { ["code"] = -32601, ["message"] = $"Windfall does not do {method}." };
        try { await WriteAsync(reply); }
        catch (IOException) { /* It has closed meanwhile. */ }
    }

    public void Dispose()
    {
        _to.Dispose();
        _from.Dispose();
    }
}
