using Windfall.Mcp;

var pipeClient = new WindfallPipeClient();
var server = new McpStdioServer(pipeClient);
using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) =>
{
    e.Cancel = true;
    cts.Cancel();
};

await server.RunAsync(cts.Token);
