using System.Diagnostics;
using System.IO.Pipes;
using System.Text;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Ipc;

namespace Windfall.Mcp;

public sealed class WindfallPipeClient
{
    private readonly string? _daemonExePath;
    private readonly string _name;
    private readonly int _connectMs;
    private readonly string? _role;

    /// <param name="role">What the assistant is for, when Windfall started it (<see cref="WindfallTools.RoleVariable"/>).</param>
    public WindfallPipeClient(string? daemonExePath = null, string name = IpcConstants.PipeName, int connectMs = 1200, string? role = null)
    {
        _role = role;
        _name = name;
        _connectMs = connectMs;
        _daemonExePath = daemonExePath ?? FindSiblingDaemonExe();
    }

    public async Task<IpcResponse> CallAsync(string method, JsonNode? parameters = null, CancellationToken ct = default)
    {
        var req = new IpcRequest(Guid.NewGuid().ToString("N")[..8], method, parameters, _role);

        try
        {
            return await SendOnceAsync(req, _connectMs, ct);
        }
        catch (TimeoutException)
        {
            // It is started if it does not run, but not while a new version is being put in its place: then it comes back by itself.
            if (IsBeingUpdated() || TryStartDaemon())
            {
                for (var attempt = 0; attempt < 20; attempt++)
                {
                    await Task.Delay(250, ct);
                    try
                    {
                        return await SendOnceAsync(req, timeoutMs: 1500, ct);
                    }
                    catch (TimeoutException)
                    {
                        // Keep waiting for daemon pipe to come up.
                    }
                }
            }

            return new IpcResponse(req.Id, false, null,
                "Windfall is not running and could not be started. Ask the user to open Windfall from the Start menu.");
        }
        catch (Exception ex)
        {
            return new IpcResponse(req.Id, false, null, $"IPC error: {ex.Message}");
        }
    }

    /// <summary>Tells Windfall something, if it is running: it is not started for that. It may take its time to get there, since nobody waits for it and the computer can be at its slowest.</summary>
    public async Task TellAsync(string method, JsonNode? parameters = null, CancellationToken ct = default)
    {
        try { await SendOnceAsync(new IpcRequest(Guid.NewGuid().ToString("N")[..8], method, parameters, _role), timeoutMs: 30_000, ct); }
        catch { /* Then Windfall does what it does when it hears nothing. */ }
    }

    private async Task<IpcResponse> SendOnceAsync(IpcRequest req, int timeoutMs, CancellationToken ct)
    {
        await using var pipe = new NamedPipeClientStream(".", _name, PipeDirection.InOut, PipeOptions.Asynchronous);
        await pipe.ConnectAsync(timeoutMs, ct);

        using var writer = new StreamWriter(pipe, new UTF8Encoding(false), leaveOpen: true) { AutoFlush = true };
        using var reader = new StreamReader(pipe, Encoding.UTF8, leaveOpen: true);

        await writer.WriteLineAsync(IpcSerializer.Serialize(req));
        var line = await reader.ReadLineAsync(ct);
        if (string.IsNullOrWhiteSpace(line))
            return new IpcResponse(req.Id, false, null, "Daemon closed connection without response.");

        return IpcSerializer.Deserialize<IpcResponse>(line)
               ?? new IpcResponse(req.Id, false, null, "Malformed daemon response JSON.");
    }

    private bool IsBeingUpdated()
    {
        if (Path.GetDirectoryName(Path.GetDirectoryName(_daemonExePath)) is not { Length: > 0 } root) return false;
        return Process.GetProcessesByName("Update").Any(p =>
        {
            try { return Path.Combine(root, "Update.exe").Equals(p.MainModule?.FileName, StringComparison.OrdinalIgnoreCase); }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException) { return false; }
        });
    }

    private bool TryStartDaemon()
    {
        if (string.IsNullOrWhiteSpace(_daemonExePath) || !File.Exists(_daemonExePath))
            return false;

        try
        {
            Process.Start(new ProcessStartInfo
            {
                FileName = _daemonExePath,
                Arguments = "--quietly",
                // Started by Windows and not by this program, so that it does not hold on to this one's pipes and lives on after it.
                UseShellExecute = true,
                WorkingDirectory = Path.GetDirectoryName(_daemonExePath)
            });
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static string? FindSiblingDaemonExe()
    {
        var baseDir = AppContext.BaseDirectory;
        var direct = Path.Combine(baseDir, "Windfall.exe");
        if (File.Exists(direct)) return direct;

        // The copy for other apps lies by itself.
        try { if (File.ReadAllText(Path.Combine(baseDir, ToolsProgram.WhereWindfallIs)).Trim() is { Length: > 0 } told) return told; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }

        var splitDaemon = Path.GetFullPath(Path.Combine(baseDir, "..", "daemon", "Windfall.exe"));
        if (File.Exists(splitDaemon)) return splitDaemon;

        // Dev build fallback: sibling project bin folder.
        var candidate = Path.GetFullPath(Path.Combine(baseDir, "..", "..", "..", "..", "Windfall.Daemon", "bin", "Release", "net10.0-windows", "Windfall.exe"));
        if (File.Exists(candidate)) return candidate;

        var debugCandidate = Path.GetFullPath(Path.Combine(baseDir, "..", "..", "..", "..", "Windfall.Daemon", "bin", "Debug", "net10.0-windows", "Windfall.exe"));
        return File.Exists(debugCandidate) ? debugCandidate : null;
    }
}
