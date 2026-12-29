using Windfall.Core.Ipc;
using Windfall.Mcp;

var role = Environment.GetEnvironmentVariable(WindfallTools.RoleVariable);
var pipeClient = new WindfallPipeClient(role: role);
var server = new McpStdioServer(pipeClient, role, Environment.GetEnvironmentVariable(WindfallTools.ConversationVariable));
using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) =>
{
    e.Cancel = true;
    cts.Cancel();
};

await server.RunAsync(cts.Token);
