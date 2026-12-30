using System.Text.Json;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.Audit;

public sealed class AuditLogger
{
    // Some months of it. More than that is of no use to anybody.
    private const long Largest = 4_000_000;

    private readonly string _logPath;
    private readonly object _gate = new();

    public AuditLogger(string? logPath = null)
    {
        _logPath = logPath ?? WindfallPaths.AuditLogPath;
    }

    public void Log(AuditEntry entry)
    {
        try
        {
            var dir = Path.GetDirectoryName(_logPath);
            if (!string.IsNullOrEmpty(dir))
                Directory.CreateDirectory(dir);

            var line = JsonSerializer.Serialize(entry, new JsonSerializerOptions
            {
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase
            });

            lock (_gate)
            {
                File.AppendAllText(_logPath, line + Environment.NewLine);
                if (new FileInfo(_logPath) is { Length: > Largest })
                {
                    var lines = File.ReadAllLines(_logPath);
                    File.WriteAllLines(_logPath, lines[(lines.Length / 2)..]);
                }
            }
        }
        catch
        {
            // Audit logging must never crash desktop actions.
        }
    }

    /// <summary>When something was last asked for or done. Long ago when nothing has been.</summary>
    public DateTime LastWritten => File.GetLastWriteTimeUtc(_logPath);

    public string[] ReadLines()
    {
        lock (_gate)
        {
            try { return File.ReadAllLines(_logPath); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return []; }
        }
    }

    public void Forget()
    {
        lock (_gate)
        {
            try { File.Delete(_logPath); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* In use. It is there to try again. */ }
        }
    }
}
