using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Windfall.Core.Brain;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Daemon.Bridge;

public sealed record VoiceDispatchResult(bool Dispatched, string Channel, string Message);

/// <summary>
/// Windfall v3 Adaptive Antigravity Voice Bridge:
/// - Dynamically routes per-turn model tier (`flash_lite`, `flash` + vision frame, or `pro`).
/// - Auto-rotates threads every 25 turns (and resets legacy pre-v3 sessions cleanly) while carrying
///   persistent WindfallMemoryStore facts forward so Windfall stays fast AND never forgets.
/// </summary>
public sealed class AntigravityVoiceBridge
{
    private const int CurrentSessionSchemaVersion = 5;
    private readonly HttpClient _http = new() { Timeout = TimeSpan.FromSeconds(15) };
    private string? _conversationId;
    private int _turnCount;

    public AntigravityVoiceBridge()
    {
        LoadSessionState();
    }

    public void ResetSession()
    {
        _conversationId = null;
        _turnCount = 0;
        SaveSessionState();
    }

    public async Task<VoiceDispatchResult> SendVoiceCommandAsync(
        string transcript,
        WindowInfo? activeWindow,
        WindfallConfig config,
        BrainRouteDecision route,
        string? preCapturedUiaSummary = null,
        string? openWindowsSummary = null,
        string? selectedText = null,
        string? memoryHeader = null,
        string? liveFramePath = null,
        FocusedInputInfo? focusedInput = null,
        CancellationToken ct = default)
    {
        // Auto-rotate thread after MaxTurnsBeforeAutoRotate turns to keep latency ~1s and quota low!
        if (_turnCount >= Math.Max(8, config.MaxTurnsBeforeAutoRotate))
        {
            _conversationId = null;
            _turnCount = 0;
        }

        var enrichedPrompt = FormatVoicePrompt(
            transcript,
            activeWindow,
            route,
            preCapturedUiaSummary,
            openWindowsSummary,
            selectedText,
            memoryHeader,
            liveFramePath,
            focusedInput);

        var model = route.ModelTier;
        var lastError = string.Empty;

        var runner = ResolveAgentApiRunner();
        if (runner is not null)
        {
            if (!string.IsNullOrWhiteSpace(_conversationId))
            {
                var (okUser, outUser) = await RunAgentApiAsync(
                    runner,
                    ["send-message", "--as-user", $"--model={model}", _conversationId, enrichedPrompt],
                    ct);
                if (okUser)
                {
                    _turnCount++;
                    SaveSessionState();
                    return new VoiceDispatchResult(true, "agentapi", $"{route.GearBadge}");
                }

                var (okMsg, outMsg) = await RunAgentApiAsync(
                    runner,
                    ["send-message", "--title=Windfall Voice", _conversationId, enrichedPrompt],
                    ct);
                if (okMsg)
                {
                    _turnCount++;
                    SaveSessionState();
                    return new VoiceDispatchResult(true, "agentapi", $"{route.GearBadge}");
                }

                lastError = !string.IsNullOrWhiteSpace(outMsg) ? outMsg : outUser;
            }

            var (created, createOut) = await RunAgentApiAsync(
                runner,
                ["new-conversation", $"--model={model}", "--title=Windfall Desktop Voice", enrichedPrompt],
                ct);
            if (created)
            {
                var parsedId = TryExtractConversationId(createOut);
                if (!string.IsNullOrWhiteSpace(parsedId))
                {
                    _conversationId = parsedId;
                    _turnCount = 1;
                    SaveSessionState();
                }
                return new VoiceDispatchResult(true, "agentapi", $"{route.GearBadge}");
            }

            if (!string.IsNullOrWhiteSpace(createOut))
                lastError = createOut.Trim();
        }

        // Secondary fallback: Connect HTTP+JSON ConversationService
        var lsAddress = Environment.GetEnvironmentVariable("ANTIGRAVITY_LS_ADDRESS");
        var csrfToken = Environment.GetEnvironmentVariable("ANTIGRAVITY_CSRF_TOKEN");
        if (!string.IsNullOrWhiteSpace(lsAddress) && !string.IsNullOrWhiteSpace(csrfToken))
        {
            var payload = new JsonObject
            {
                ["title"] = "Windfall Desktop Voice",
                ["model"] = model,
                ["tags"] = new JsonArray("windfall", "voice"),
                ["prompt"] = new JsonArray(new JsonObject { ["text"] = enrichedPrompt })
            };

            var projectId = config.DefaultProjectId ?? Environment.GetEnvironmentVariable("ANTIGRAVITY_PROJECT_ID");
            if (!string.IsNullOrWhiteSpace(projectId))
                payload["projectId"] = projectId;

            using var req = new HttpRequestMessage(
                HttpMethod.Post,
                $"http://{lsAddress}/product.v1.ConversationService/CreateConversation");
            req.Headers.Add("Connect-Protocol-Version", "1");
            req.Headers.Add("x-antigravity-csrf-token", csrfToken);
            req.Content = new StringContent(payload.ToJsonString(), Encoding.UTF8, "application/json");

            try
            {
                using var resp = await _http.SendAsync(req, ct);
                var body = await resp.Content.ReadAsStringAsync(ct);
                if (resp.IsSuccessStatusCode)
                {
                    var id = TryExtractConversationId(body);
                    if (!string.IsNullOrWhiteSpace(id))
                    {
                        _conversationId = id;
                        _turnCount = 1;
                        SaveSessionState();
                    }
                    return new VoiceDispatchResult(true, "conversation_service", route.GearBadge);
                }
                lastError = $"HTTP {(int)resp.StatusCode}: {body}";
            }
            catch (Exception ex)
            {
                lastError = ex.Message;
            }
        }

        var shortErr = string.IsNullOrWhiteSpace(lastError)
            ? "Enable Windfall Sidecar in Antigravity Plugins to connect voice."
            : $"Bridge note: {Truncate(lastError, 90)}";
        return new VoiceDispatchResult(false, "standalone", shortErr);
    }

    public static string FormatVoicePrompt(
        string transcript,
        WindowInfo? activeWindow,
        BrainRouteDecision route,
        string? preCapturedUiaSummary = null,
        string? openWindowsSummary = null,
        string? selectedText = null,
        string? memoryHeader = null,
        string? liveFramePath = null,
        FocusedInputInfo? focusedInput = null) =>
        Windfall.Core.Formatting.UiTreeFormatter.FormatVoicePrompt(
            transcript,
            activeWindow,
            route,
            preCapturedUiaSummary,
            openWindowsSummary,
            selectedText,
            memoryHeader,
            liveFramePath,
            focusedInput);

    private sealed record AgentApiRunner(string Executable, IReadOnlyList<string> PrefixArgs);

    private static AgentApiRunner? ResolveAgentApiRunner()
    {
        var agyExe = Environment.GetEnvironmentVariable("ANTIGRAVITY_AGENTAPI_EXE");
        if (!string.IsNullOrWhiteSpace(agyExe) && File.Exists(agyExe))
            return new AgentApiRunner(agyExe, ["agentapi"]);

        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        var defaultBat = Path.Combine(home, ".gemini", "antigravity", "bin", "agentapi.bat");
        if (File.Exists(defaultBat))
        {
            var extractedExe = TryParseLanguageServerFromBat(defaultBat);
            if (extractedExe is not null)
                return new AgentApiRunner(extractedExe, ["agentapi"]);
            return new AgentApiRunner("cmd.exe", ["/c", defaultBat]);
        }

        foreach (var candidate in new[] { "agentapi.exe", "agentapi.bat", "agentapi.cmd", "agentapi" })
        {
            var found = FindExecutableOnPath(candidate);
            if (found is null) continue;

            if (found.EndsWith(".bat", StringComparison.OrdinalIgnoreCase) ||
                found.EndsWith(".cmd", StringComparison.OrdinalIgnoreCase))
            {
                var extractedExe = TryParseLanguageServerFromBat(found);
                if (extractedExe is not null)
                    return new AgentApiRunner(extractedExe, ["agentapi"]);
                return new AgentApiRunner("cmd.exe", ["/c", found]);
            }
            return new AgentApiRunner(found, []);
        }

        return null;
    }

    private static string? TryParseLanguageServerFromBat(string batPath)
    {
        try
        {
            foreach (var rawLine in File.ReadLines(batPath))
            {
                var line = rawLine.Trim();
                if (!line.Contains("agentapi", StringComparison.OrdinalIgnoreCase)) continue;
                var firstQuote = line.IndexOf('"');
                var secondQuote = firstQuote >= 0 ? line.IndexOf('"', firstQuote + 1) : -1;
                if (firstQuote >= 0 && secondQuote > firstQuote)
                {
                    var exePath = line[(firstQuote + 1)..secondQuote];
                    if (File.Exists(exePath))
                        return exePath;
                }
            }
        }
        catch { }
        return null;
    }

    private static async Task<(bool Ok, string Output)> RunAgentApiAsync(
        AgentApiRunner runner,
        IReadOnlyList<string> args,
        CancellationToken ct)
    {
        try
        {
            var psi = new ProcessStartInfo
            {
                FileName = runner.Executable,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
                CreateNoWindow = true
            };
            foreach (var p in runner.PrefixArgs) psi.ArgumentList.Add(p);
            foreach (var a in args) psi.ArgumentList.Add(a);

            using var proc = Process.Start(psi);
            if (proc is null) return (false, "Failed to start agentapi process.");

            var stdout = await proc.StandardOutput.ReadToEndAsync(ct);
            var stderr = await proc.StandardError.ReadToEndAsync(ct);
            await proc.WaitForExitAsync(ct);
            return (proc.ExitCode == 0, string.IsNullOrWhiteSpace(stdout) ? stderr : stdout);
        }
        catch (Exception ex)
        {
            return (false, ex.Message);
        }
    }

    private static string? TryExtractConversationId(string output)
    {
        try
        {
            var node = JsonNode.Parse(output);
            var id = node?["conversation"]?["id"]?.GetValue<string>()
                     ?? node?["conversationId"]?.GetValue<string>()
                     ?? node?["id"]?.GetValue<string>();
            if (!string.IsNullOrWhiteSpace(id)) return id;
        }
        catch { }

        foreach (var token in output.Split([' ', '\r', '\n', '"', '\'', ':', ','], StringSplitOptions.RemoveEmptyEntries))
        {
            if (Guid.TryParse(token, out _))
                return token;
        }
        return null;
    }

    private static string? FindExecutableOnPath(string fileName)
    {
        var pathVar = Environment.GetEnvironmentVariable("PATH");
        if (string.IsNullOrWhiteSpace(pathVar)) return null;
        foreach (var dir in pathVar.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
        {
            var full = Path.Combine(dir.Trim(), fileName);
            if (File.Exists(full)) return full;
        }
        return null;
    }

    private static string Truncate(string s, int max)
    {
        var clean = s.Replace('\r', ' ').Replace('\n', ' ').Trim();
        return clean.Length <= max ? clean : clean[..(max - 1)] + "…";
    }

    private void LoadSessionState()
    {
        try
        {
            if (!File.Exists(WindfallPaths.SessionStatePath)) return;
            var node = JsonNode.Parse(File.ReadAllText(WindfallPaths.SessionStatePath));
            var schema = node?["schemaVersion"]?.GetValue<int>() ?? 0;
            // Reset legacy pre-v3 threads automatically so old desktop_speak history never leaks!
            if (schema < CurrentSessionSchemaVersion)
            {
                _conversationId = null;
                _turnCount = 0;
                SaveSessionState();
                return;
            }
            _conversationId = node?["conversationId"]?.GetValue<string>();
            _turnCount = node?["turnCount"]?.GetValue<int>() ?? 0;
        }
        catch { }
    }

    private void SaveSessionState()
    {
        try
        {
            WindfallPaths.EnsureDirectories();
            var obj = new JsonObject
            {
                ["schemaVersion"] = CurrentSessionSchemaVersion,
                ["conversationId"] = _conversationId,
                ["turnCount"] = _turnCount
            };
            File.WriteAllText(WindfallPaths.SessionStatePath, obj.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        }
        catch { }
    }
}
