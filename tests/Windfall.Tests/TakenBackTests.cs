using System.Collections.Concurrent;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Text.Json.Nodes;
using Windfall.Core.Ipc;
using Windfall.Daemon.Ipc;
using Windfall.Mcp;
using Xunit;

namespace Windfall.Tests;

/// <summary>What an assistant takes back, by stopping or by going away, is not done and not asked about any more.</summary>
public sealed class TakenBackTests
{
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(20);

    private static string Call(int id, string tool) => $$$"""{"jsonrpc":"2.0","id":{{{id}}},"method":"tools/call","params":{"name":"{{{tool}}}","arguments":{} } }""";

    /// <summary>Windfall as an assistant sees it, where "desktop_act_batch" waits for an answer from the user that never comes.</summary>
    private sealed class Rig : IDisposable
    {
        private readonly string _name = "windfall-test-" + Guid.NewGuid().ToString("N");
        private readonly AnonymousPipeServerStream _said = new(PipeDirection.Out), _told = new(PipeDirection.In);
        private readonly WindfallPipeServer _server;
        private readonly Task _running;

        public Rig(string? role = null, string? conversation = null)
        {
            _server = new WindfallPipeServer(async (request, ct) =>
            {
                Asked.Enqueue(request);
                if (request.Method != IpcMethods.ActBatch) return new IpcResponse(request.Id, true, new JsonObject { ["method"] = request.Method });
                Batches++;
                Asking.TrySetResult();
                try { await Task.Delay(Timeout.Infinite, ct); }
                catch (OperationCanceledException) { TakenAway.TrySetResult(); }
                return new IpcResponse(request.Id, false, null, "Stopped.");
            }, _name);
            _server.Start();
            Say = new StreamWriter(_said) { AutoFlush = true };
            Told = new StreamReader(_told);
            var from = new StreamReader(new AnonymousPipeClientStream(PipeDirection.In, _said.ClientSafePipeHandle));
            var to = new StreamWriter(new AnonymousPipeClientStream(PipeDirection.Out, _told.ClientSafePipeHandle));
            _running = new McpStdioServer(new WindfallPipeClient("", _name, connectMs: (int)Patience.TotalMilliseconds, role), role, conversation).RunAsync(from, to, CancellationToken.None);
        }

        public TaskCompletionSource Asking { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public TaskCompletionSource TakenAway { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public int Batches { get; private set; }
        public ConcurrentQueue<IpcRequest> Asked { get; } = new();
        public StreamWriter Say { get; }
        public StreamReader Told { get; }
        public string Name => _name;
        public Task Running => _running;

        public async Task<string> NextAsync() => await Told.ReadLineAsync().WaitAsync(Patience) ?? "";

        public void Dispose()
        {
            Say.Dispose();
            _running.Wait(Patience);
            _server.Dispose();
        }
    }

    /// <summary>What the person has asked for can be waiting for this. An app that Windfall did not start has nothing to tell.</summary>
    [Theory]
    [InlineData("Talk", "one", 1)]
    [InlineData("Work", "two", 1)]
    [InlineData(null, null, 0)]
    public async Task WhenTheAssistantHasTheTools_WindfallIsToldOnce(string? role, string? conversation, int times)
    {
        using var rig = new Rig(role, conversation);
        await rig.Say.WriteLineAsync("""{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}""");
        await rig.NextAsync();
        await Task.Delay(100);
        Assert.Empty(rig.Asked);

        for (var id = 2; id < 4; id++)
        {
            await rig.Say.WriteLineAsync($$"""{"jsonrpc":"2.0","id":{{id}},"method":"tools/list"}""");
            Assert.NotEmpty(JsonNode.Parse(await rig.NextAsync())!["result"]!["tools"]!.AsArray());
        }
        for (var i = 0; i < 1000 && rig.Asked.Count < times; i++) await Task.Delay(5);
        await Task.Delay(200);
        Assert.Equal(Enumerable.Repeat((IpcMethods.Ready, role, conversation), times), rig.Asked.Select(r => (r.Method, r.Role, r.Params?["conversation"]?.ToString())));
    }

    /// <summary>The step that is about to change something waits for this, and it is asked beside whatever else goes on.</summary>
    [Fact]
    public async Task WhatIsToBeKept_DoesNotStandInLine()
    {
        using var rig = new Rig();
        await rig.Say.WriteLineAsync(Call(1, "desktop_act_batch"));
        await rig.Asking.Task.WaitAsync(Patience);
        await rig.Say.WriteLineAsync(Call(2, WindfallTools.Keep));
        var answer = JsonNode.Parse(await rig.NextAsync())!;
        Assert.Equal((2, "{}"), ((int)answer["id"]!, answer["result"]!["content"]![0]!["text"]!.ToString()));
        Assert.Equal(1, rig.Batches);
    }

    [Fact]
    public async Task AStopInTheAssistant_TakesTheQuestionAway_AndTheNextCallIsAnswered()
    {
        using var rig = new Rig();
        await rig.Say.WriteLineAsync(Call(1, "desktop_act_batch"));
        await rig.Asking.Task.WaitAsync(Patience);

        // While the question is open the assistant can still hear that Windfall is there.
        await rig.Say.WriteLineAsync("""{"jsonrpc":"2.0","id":"p","method":"ping"}""");
        Assert.Contains("\"p\"", await rig.NextAsync());

        await rig.Say.WriteLineAsync("""{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1,"reason":"stopped"}}""");
        await rig.TakenAway.Task.WaitAsync(Patience);
        await rig.Say.WriteLineAsync(Call(2, "desktop_safety_status"));
        var answer = JsonNode.Parse(await rig.NextAsync())!;
        Assert.Equal(2, (int)answer["id"]!);
    }

    [Fact]
    public async Task ACallThatIsTakenBackBeforeItsTurn_IsNeverMade()
    {
        using var rig = new Rig();
        static string Taken(int id) => $$$"""{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":{{{id}}} }}""";
        await rig.Say.WriteLineAsync(Call(1, "desktop_act_batch"));
        await rig.Asking.Task.WaitAsync(Patience);
        await rig.Say.WriteLineAsync(Call(2, "desktop_act_batch"));
        await rig.Say.WriteLineAsync(Taken(2));
        await rig.Say.WriteLineAsync(Taken(1));
        await rig.Say.WriteLineAsync(Call(3, "desktop_safety_status"));
        Assert.Equal(3, (int)JsonNode.Parse(await rig.NextAsync())!["id"]!);
        Assert.Equal(1, rig.Batches);
    }

    [Fact]
    public async Task AnAssistantThatCloses_TakesItsQuestionWithIt_AndWhatWaitedIsNeverDone()
    {
        using var rig = new Rig();
        await rig.Say.WriteLineAsync(Call(1, "desktop_act_batch"));
        await rig.Asking.Task.WaitAsync(Patience);
        await rig.Say.WriteLineAsync(Call(2, "desktop_act_batch"));
        rig.Say.Dispose();
        await rig.TakenAway.Task.WaitAsync(Patience);
        await rig.Running.WaitAsync(Patience);
        Assert.Equal(1, rig.Batches);
    }

    [Fact]
    public async Task APipeThatBreaks_TakesItsQuestionWithIt()
    {
        using var rig = new Rig();
        await using (var pipe = new NamedPipeClientStream(".", rig.Name, PipeDirection.InOut, PipeOptions.Asynchronous))
        {
            await pipe.ConnectAsync((int)Patience.TotalMilliseconds);
            await pipe.WriteAsync(Encoding.UTF8.GetBytes(IpcSerializer.Serialize(new IpcRequest("x", IpcMethods.ActBatch, new JsonObject())) + "\n"));
            await rig.Asking.Task.WaitAsync(Patience);
            Assert.False(rig.TakenAway.Task.IsCompleted);
        }
        await rig.TakenAway.Task.WaitAsync(Patience);
    }
}
