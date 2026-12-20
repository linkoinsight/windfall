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
    private readonly string _name;
    private Task? _acceptLoop;

    public WindfallPipeServer(Func<IpcRequest, CancellationToken, Task<IpcResponse>> handler, string name = IpcConstants.PipeName)
    {
        _handler = handler;
        _name = name;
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
            async Task<string?> NextAsync()
            {
                try { return await reader.ReadLineAsync(ct); }
                catch { return null; }
            }

            var next = NextAsync();
            while (!ct.IsCancellationRequested && pipe.IsConnected)
            {
                var line = await next;
                if (line is null)
                    break;
                next = NextAsync();
                if (string.IsNullOrWhiteSpace(line))
                    continue;

                // When the one who asked goes away, so does what was asked for, along with a question that is still on the screen.
                using var asked = CancellationTokenSource.CreateLinkedTokenSource(ct);
                var isAnswered = false;
                _ = next.ContinueWith(said => { if (said.Result is null && !Volatile.Read(ref isAnswered)) asked.Cancel(); }, TaskScheduler.Default);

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
                        resp = await _handler(req, asked.Token);
                    }
                }
                catch (Exception ex)
                {
                    resp = new IpcResponse("0", false, null, ex.Message);
                }
                Volatile.Write(ref isAnswered, true);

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

    private NamedPipeServerStream CreateSecurePipe()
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
            _name,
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
