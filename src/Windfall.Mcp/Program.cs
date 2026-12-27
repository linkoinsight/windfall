using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Ipc;
using Windfall.Mcp;

// Told to think, it is the whole assistant and not only the tools of one: the one that talks with the user, since it has nothing to do larger work with.
var isWhole = args is [OwnModel.Think];
var role = isWhole ? nameof(AssistantRole.Talk) : Environment.GetEnvironmentVariable(WindfallTools.RoleVariable);
var pipeClient = new WindfallPipeClient(role: role);
var server = new McpStdioServer(pipeClient, role);
using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) =>
{
    e.Cancel = true;
    cts.Cancel();
};

// A model of the user's own does the thinking, and the tools are here already.
if (isWhole)
{
    using var model = new OwnModel(Console.OpenStandardOutput(), Console.OpenStandardInput(), new Ollama(Environment.GetEnvironmentVariable(Ollama.PlaceVariable)), McpStdioServer.BuildToolSchemas(role), async (tool, given, ct) =>
    {
        // Said to the model, which can try something else. It is what it is told when it uses them from another program too.
        try { return await server.UseAsync(tool, given, ct); }
        catch (Exception ex) when (ex is not OperationCanceledException) { return new JsonObject { ["content"] = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = ex.Message }), ["isError"] = true }; }
    });
    await model.RunAsync();
    return;
}

await server.RunAsync(cts.Token);
