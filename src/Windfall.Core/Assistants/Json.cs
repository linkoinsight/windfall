using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>Reads what another program has written, which is not always what the protocol says.</summary>
internal static class Json
{
    public static JsonNode? At(this JsonNode? node, string name) => (node as JsonObject)?[name];

    public static string? Text(this JsonNode? node) => node is JsonValue value && value.TryGetValue<string>(out var text) ? text : null;
}
