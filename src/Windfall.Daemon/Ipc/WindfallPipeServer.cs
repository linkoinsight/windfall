using System.IO;
using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Text.Json.Nodes;
using Windfall.Core.Ipc;

namespace Windfall.Daemon.Ipc;

/// <summary>
/// Concurrent, current-user-ACL-secured Windows Named Pipe RPC server.
/// Allows Windfall.Mcp (and optional CLI clients) to drive the running Daemon
/// with sub-millisecond local IPC and zero exposed TCP ports.
/// </summary>
public sealed class WindfallPipeServer : IDisposable
{
    private readonly Func<IpcRequest, CancellationToken, Task<IpcResponse>> _handler;
    private readonly CancellationTokenSource _cts = new();
    private Task? _acceptLoop;

    public WindfallPipeServer(Func<IpcRequest, CancellationToken, Task<IpcResponse>> handler)
    {
        _handler = handler;
    }

    public void Start()
    {
        _acceptLoop = Task.Run(AcceptLoopAsync);
    }

    private async Task AcceptLoopAsync()
    {
        while (!_cts.IsCancellationRequested)
        {
            NamedPipeServerStream? pipe = null;
            try
            {
                pipe = CreateSecurePipe();
                await pipe.WaitForConnectionAsync(_cts.Token);
                var connectedPipe = pipe;
                pipe = null;
                _ = Task.Run(() => HandleClientAsync(connectedPipe, _cts.Token));
            }
            catch (OperationCanceledException)
            {
                pipe?.Dispose();
                break;
            }
            catch
            {
                pipe?.Dispose();
                await Task.Delay(150, _cts.Token);
            }
        }
    }

    private async Task HandleClientAsync(NamedPipeServerStream pipe, CancellationToken ct)
    {
        await using (pipe)
        using (var reader = new StreamReader(pipe, Encoding.UTF8, leaveOpen: true))
        await using (var writer = new StreamWriter(pipe, new UTF8Encoding(false), leaveOpen: true) { AutoFlush = true })
        {
            while (!ct.IsCancellationRequested && pipe.IsConnected)
            {
                string? line;
                try
                {
                    line = await reader.ReadLineAsync(ct);
                }
                catch
                {
                    break;
                }

                if (line is null)
                    break;
                if (string.IsNullOrWhiteSpace(line))
                    continue;

                IpcResponse resp;
                try
                {
                    var req = IpcSerializer.Deserialize<IpcRequest>(line);
                    if (req is null)
                    {
                        resp = new IpcResponse("0", false, null, "Invalid IPC request JSON.");
                    }
                    else
                    {
                        resp = await _handler(req, ct);
                    }
                }
                catch (Exception ex)
                {
                    resp = new IpcResponse("0", false, null, ex.Message);
                }

                try
                {
                    await writer.WriteLineAsync(IpcSerializer.Serialize(resp));
                }
                catch
                {
                    break;
                }
            }
        }
    }

    private static NamedPipeServerStream CreateSecurePipe()
    {
        var security = new PipeSecurity();
        var currentUser = WindowsIdentity.GetCurrent().User;
        if (currentUser is not null)
        {
            security.AddAccessRule(new PipeAccessRule(
                currentUser,
                PipeAccessRights.FullControl,
                AccessControlType.Allow));
        }

        return NamedPipeServerStreamAcl.Create(
            IpcConstants.PipeName,
            PipeDirection.InOut,
            NamedPipeServerStream.MaxAllowedServerInstances,
            PipeTransmissionMode.Byte,
            PipeOptions.Asynchronous,
            inBufferSize: 65536,
            outBufferSize: 524288,
            pipeSecurity: security);
    }

    public void Dispose()
    {
        _cts.Cancel();
        _cts.Dispose();
    }
}
