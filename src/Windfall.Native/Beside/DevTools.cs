using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Native.Beside;

/// <summary>The browser did not do what it was asked to, in its own words.</summary>
internal sealed class DevToolsProblem(string message, bool isLate = false) : Exception(message)
{
    /// <summary>True when there was no answer at all, as from a page that is busy for ever.</summary>
    public bool IsLate => isLate;
}

/// <summary>Talks with a browser over two pipes that only the two of them have. There is no port that another program could connect to.</summary>
internal sealed class DevTools : IDisposable
{
    private const int MostBytes = 64 * 1024 * 1024;

    private readonly PipeStream _to, _from;
    private readonly Dictionary<int, TaskCompletionSource<JsonObject>> _waiting = [];
    private readonly Lock _gate = new();
    private readonly SemaphoreSlim _writing = new(1, 1);
    private int _last;
    private bool _isOver;

    public DevTools(PipeStream to, PipeStream from)
    {
        (_to, _from) = (to, from);
        new Thread(Read) { IsBackground = true, Name = "Windfall.Beside" }.Start();
    }

    /// <summary>What has happened in the browser, with the part of it where it happened. Called in order, and has to be quick.</summary>
    public Action<string, JsonObject, string?>? Happened { get; set; }

    public bool IsOver { get { lock (_gate) return _isOver; } }

    public async Task<JsonObject> CallAsync(string method, JsonObject? with = null, string? session = null, CancellationToken ct = default, int patienceMs = 15_000)
    {
        var answer = new TaskCompletionSource<JsonObject>(TaskCreationOptions.RunContinuationsAsynchronously);
        int id;
        lock (_gate)
        {
            if (_isOver) throw new DevToolsProblem("The browser has closed.");
            id = ++_last;
            _waiting[id] = answer;
        }
        var message = new JsonObject { ["id"] = id, ["method"] = method, ["params"] = with ?? [] };
        if (session is not null) message["sessionId"] = session;
        try
        {
            var bytes = Encoding.UTF8.GetBytes(message.ToJsonString() + "\0");
            await _writing.WaitAsync(ct);
            try { await _to.WriteAsync(bytes, CancellationToken.None); }
            finally { _writing.Release(); }
            return await answer.Task.WaitAsync(TimeSpan.FromMilliseconds(patienceMs), ct);
        }
        catch (Exception ex) when (ex is IOException or ObjectDisposedException) { throw new DevToolsProblem("The browser has closed."); }
        catch (TimeoutException) { throw new DevToolsProblem("The page did not answer in time.", isLate: true); }
        finally { lock (_gate) _waiting.Remove(id); }
    }

    private void Read()
    {
        try
        {
            var part = new byte[1 << 16];
            var whole = new MemoryStream();
            for (int read; (read = _from.Read(part, 0, part.Length)) > 0;)
            {
                var start = 0;
                for (int end; (end = Array.IndexOf(part, (byte)0, start, read - start)) >= 0; start = end + 1)
                {
                    whole.Write(part, start, end - start);
                    Take(whole);
                    whole.SetLength(0);
                }
                whole.Write(part, start, read - start);
                if (whole.Length > MostBytes) break;
            }
        }
        catch (Exception ex) when (ex is IOException or ObjectDisposedException) { }
        finally
        {
            TaskCompletionSource<JsonObject>[] left;
            lock (_gate) { _isOver = true; left = [.. _waiting.Values]; }
            foreach (var one in left) one.TrySetException(new DevToolsProblem("The browser has closed."));
        }
    }

    private void Take(MemoryStream whole)
    {
        JsonObject? message;
        try { message = JsonNode.Parse(whole.GetBuffer().AsSpan(0, (int)whole.Length)) as JsonObject; }
        catch (JsonException) { return; }
        if (message is null) return;

        if (message["id"] is { } id)
        {
            TaskCompletionSource<JsonObject>? one;
            lock (_gate) _waiting.Remove((int)id, out one);
            if (message["error"] is JsonObject error) one?.TrySetException(new DevToolsProblem((string?)error["message"] ?? "It could not be done."));
            else one?.TrySetResult(message["result"] as JsonObject ?? []);
        }
        else if ((string?)message["method"] is { } method) Happened?.Invoke(method, message["params"] as JsonObject ?? [], (string?)message["sessionId"]);
    }

    public void Dispose()
    {
        _to.Dispose();
        _from.Dispose();
    }
}
