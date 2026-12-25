using System.Globalization;
using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>One of the limits of the user's plan with their assistant, such as what it gives for a week.</summary>
/// <param name="Name">What the assistant calls it.</param>
/// <param name="Percent">How much of it is used.</param>
/// <param name="FillsUp">When it begins anew, if that is known.</param>
public sealed record PlanLimit(string Name, double Percent, DateTimeOffset? FillsUp)
{
    /// <summary>What an assistant tells of its quota (agentclientprotocol.com). The first pool is the plan itself. Those after it are for one model, or cost money besides.</summary>
    /// <param name="model">What the assistant calls the model in use. A pool that is named after it ("Opus weekly") counts too, and one for another model does not.</param>
    internal static IReadOnlyList<PlanLimit> Read(JsonNode? told, DateTimeOffset now, string model = "") =>
        [.. (told.At("pools") as JsonArray ?? []).Where((p, i) => p.At("state").Text() is not "unavailable" && (i == 0 || IsFor(model, p.At("label").Text())))
            .SelectMany(p => (p.At("meters") as JsonArray ?? []).Select(m => new PlanLimit((p == told.At("pools")!.AsArray()[0] ? m : p).At("label").Text() is { Length: > 0 } name ? name : "Limit", Used(m), At(m.At("resetsAt")))))
            .Where(l => l.Percent >= 0 && !l.IsPast(now))];

    private static bool IsFor(string model, string? pool) =>
        pool?.Split(' ', StringSplitOptions.RemoveEmptyEntries) is [{ Length: > 2 } its, ..] && model.Split(' ').Contains(its, StringComparer.OrdinalIgnoreCase);

    /// <summary>It has begun anew since this was told, and nothing is known about the new one.</summary>
    public bool IsPast(DateTimeOffset now) => FillsUp <= now;

    /// <summary>The same one, before it has begun anew. The time can be told a little differently from one time to the next.</summary>
    internal bool IsSameAs(PlanLimit other) => Name == other.Name && (FillsUp is null ? other.FillsUp is null : other.FillsUp is { } its && (FillsUp.Value - its).Duration() < TimeSpan.FromMinutes(5));

    /// <summary>For the assistant that talks with the user, or null when nothing is known.</summary>
    public static string? InWords(IReadOnlyList<PlanLimit> limits, string assistant, DateTimeOffset now) =>
        limits.Where(l => !l.IsPast(now)).ToArray() is { Length: > 0 } known ? $"Used of the user's plan with {assistant}: {string.Join("; ", known.Select(l => l.ToString()))}" : null;

    public override string ToString() => $"{Name} {Percent.ToString("0", CultureInfo.InvariantCulture)} %{(FillsUp is { } at ? $", begins anew {at.ToLocalTime().ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture)}" : "")}";

    // Less than nothing for one that does not say.
    private static double Used(JsonNode? meter) =>
        meter.At("status").Text() == "exceeded" ? 100 : meter.At("usedPercent") is JsonValue value && value.TryGetValue<double>(out var percent) && double.IsFinite(percent) ? percent : -1;

    internal static DateTimeOffset? At(JsonNode? time) =>
        DateTimeOffset.TryParse(time.Text(), CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var at) ? at : null;
}
