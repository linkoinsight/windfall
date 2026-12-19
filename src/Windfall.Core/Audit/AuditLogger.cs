using System.Text.Json;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.Audit;

public sealed class AuditLogger
{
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
            }
        }
        catch
        {
            // Audit logging must never crash desktop actions.
        }
    }
}
