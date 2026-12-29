using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Ipc;
using Windfall.Mcp;

// Run by Gemini's program before a step, which waits until this has ended and then does what is answered.
if (args is [BeforeAStep.Word, var whose])
{
    Console.InputEncoding = Encoding.UTF8;
    JsonNode? told = null;
    try { told = JsonNode.Parse(await Console.In.ReadToEndAsync()); }
    catch (JsonException) { /* Then nothing is known of it. */ }
    // It is only run by what Windfall has started. When Windfall is gone, nothing is to bring it back.
    var answer = BeforeAStep.Answer(told);
    if (BeforeAStep.Step(told) is { } step)
        await Task.WhenAny(new WindfallPipeClient("", role: whose).CallAsync(IpcMethods.Keep, new JsonObject { ["id"] = step.Id, ["given"] = step.Given }), Task.Delay(BeforeAStep.Keeps));
    Console.Write(answer);
    return;
}

var role = Environment.GetEnvironmentVariable(WindfallTools.RoleVariable);
var pipeClient = new WindfallPipeClient(role: role);
var server = new McpStdioServer(pipeClient, role);
using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) =>
{
    e.Cancel = true;
    cts.Cancel();
};

await server.RunAsync(cts.Token);
