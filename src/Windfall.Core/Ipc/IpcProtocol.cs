using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Core.Ipc;

public static class IpcConstants
{
    public const string PipeName = "windfall-desktop-v1";
}

public static class IpcMethods
{
    public const string Ping = "ping";
    public const string ListWindows = "list_windows";
    public const string Inspect = "inspect";
    public const string GetWorld = "get_world";
    public const string Screenshot = "screenshot";
    public const string ActBatch = "act_batch";
    public const string WebBeside = "web_beside";
    public const string OverlayGuide = "overlay_guide";
    public const string OverlayClear = "overlay_clear";
    public const string ShowHudCard = "show_hud_card";
    public const string SafetyStatus = "safety_status";
    public const string SetSafetyMode = "set_safety_mode";
    public const string ResetEmergencyStop = "reset_emergency_stop";
    public const string Speak = "speak";
    public const string VoiceToggle = "voice_toggle";
    public const string SessionControl = "session_control";
    public const string MacroList = "macro_list";
    public const string MacroRun = "macro_run";
    public const string MacroSaveLast = "macro_save_last";
    public const string MemoryList = "memory_list";
    public const string MemoryRemember = "memory_remember";
    public const string MemoryForget = "memory_forget";
    public const string Job = "job";
    public const string Later = "later";
    public const string Keep = "keep";
    public const string Ready = "ready";
}

/// <param name="Role">What the assistant that asks is for, when Windfall started it itself.</param>
public sealed record IpcRequest(
    string Id,
    string Method,
    JsonNode? Params = null,
    string? Role = null);

public sealed record IpcResponse(
    string Id,
    bool Ok,
    JsonNode? Result = null,
    string? Error = null);

public static class IpcSerializer
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        WriteIndented = false
    };

    public static string Serialize<T>(T value) => JsonSerializer.Serialize(value, Options);

    public static T? Deserialize<T>(string json) => JsonSerializer.Deserialize<T>(json, Options);

    public static JsonNode? ToNode<T>(T value) => JsonSerializer.SerializeToNode(value, Options);

    public static T? FromNode<T>(JsonNode? node) =>
        node is null ? default : node.Deserialize<T>(Options);
}
