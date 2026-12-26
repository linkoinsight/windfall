using System.Text.Json;
using System.Text.RegularExpressions;
using Windfall.Core.Formatting;
using Windfall.Core.Models;

namespace Windfall.Core.Audit;

public enum ActivityKind { Done, Failed, Stopped, Refused, Declined }

/// <summary>One line of what Windfall has done, for the user to read.</summary>
/// <param name="Said">What the user said, when that is what it came from.</param>
/// <param name="More">What else there is to know, such as why it went wrong.</param>
/// <param name="IsCode">True for a command, an address or a file, which is shown letter by letter.</param>
public sealed partial record Activity(DateTimeOffset At, ActivityKind Kind, string What, string? Said = null, string? More = null, bool IsCode = false)
{
    private static readonly JsonSerializerOptions Names = new() { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };

    /// <summary>The newest first. Lines that cannot be read, and those that are of no interest to anybody but a programmer, are passed over.</summary>
    public static IReadOnlyList<Activity> From(IEnumerable<string> lines, int most = 200) => [.. lines.Reverse().Select(Read).OfType<Activity>().Take(most)];

    private static Activity? Read(string line)
    {
        try { return JsonSerializer.Deserialize<AuditEntry>(line, Names) is { EventType: not null, Summary: not null } entry ? Tell(entry) : null; }
        catch (JsonException) { return null; }
    }

    internal static Activity? Tell(AuditEntry entry)
    {
        var at = entry.TimestampUtc.ToLocalTime();
        // "1200ms: …" is for whoever looks for what is slow.
        var detail = entry.Detail is { } text && text.IndexOf("ms: ", StringComparison.Ordinal) is > 0 and < 9 and var end ? text[(end + 4)..] : entry.Detail;
        if (detail is not null) detail = Plain(detail);
        var onlyTold = entry is { Succeeded: true, Mode: nameof(SafetyMode.DryRun) };
        switch (entry.EventType)
        {
            case "voice_tier1_fastpath" when entry.Summary.LastIndexOf(" -> ", StringComparison.Ordinal) is > 0 and var arrow:
                var (said, command) = (entry.Summary[..arrow], entry.Summary[(arrow + 4)..]);
                return onlyTold ? new Activity(at, ActivityKind.Declined, PlainWords.Would(command), said, NothingDone)
                    : entry.Succeeded ? new Activity(at, ActivityKind.Done, PlainWords.Done(command), said) : new Activity(at, ActivityKind.Failed, command, said, detail);
            case "routine_run" when onlyTold:
                return new Activity(at, ActivityKind.Declined, entry.Summary, More: $"Your routine. {NothingDone}");
            case "routine_run":
                return new Activity(at, entry.Succeeded ? ActivityKind.Done : ActivityKind.Failed, entry.Summary, More: entry.Succeeded ? "Your routine" : detail);
            case "routine_saved":
                return new Activity(at, ActivityKind.Done, entry.Summary, More: "Saved as a routine");
            case "routine_updated":
                return new Activity(at, ActivityKind.Done, entry.Summary, More: "Updated routine");
            case "assistant_answered" when detail?.EndsWith(OnlyTold, StringComparison.Ordinal) == true:
                return new Activity(at, ActivityKind.Declined, entry.Summary, More: $"{detail!.Split(',')[0]} told what it would do. {NothingDone}");
            case "assistant_answered":
                return new Activity(at, ActivityKind.Done, entry.Summary, More: detail is null ? null : $"{detail.Split(',')[0]} took care of it");
            case "assistant_stopped":
                return new Activity(at, ActivityKind.Stopped, entry.Summary, More: "Stopped");
            case "assistant_failed":
                return new Activity(at, ActivityKind.Failed, entry.Summary, More: detail);
            case "assistant_step_allowed" or "assistant_step_denied":
                var what = entry.Summary[(entry.Summary.IndexOf(": ", StringComparison.Ordinal) + 2)..];
                return new Activity(at, entry.Succeeded ? ActivityKind.Done : ActivityKind.Declined, what, IsCode: true,
                    More: !entry.Succeeded ? $"{entry.ProcessName} asked, and it was cancelled" : detail == "the user said yes" ? $"{entry.ProcessName} asked, and you said yes" : $"{entry.ProcessName} did this without asking");
            case "action_executed":
                return new Activity(at, ActivityKind.Done, PlainWords.Done(entry.Summary));
            case "action_failed" or "action_unconfirmed" or "action_refused":
                return new Activity(at, ActivityKind.Failed, entry.Summary, More: detail);
            case "action_blocked":
                return new Activity(at, ActivityKind.Refused, entry.Summary, More: detail);
            case "undone":
                return new Activity(at, entry.Succeeded ? ActivityKind.Done : ActivityKind.Failed, "Undone", More: $"{entry.Summary}, {detail}");
            case "confirmation_denied":
                return new Activity(at, ActivityKind.Declined, entry.Summary, More: "Cancelled");
            case "emergency_stop":
                return new Activity(at, ActivityKind.Stopped, "Everything stopped");
            case "human_interrupt":
                return new Activity(at, ActivityKind.Stopped, "Stopped because you took over");
            default:
                return null;
        }
    }

    private const string NothingDone = "Nothing was done";

    /// <summary>How the entry of an answer ends when something was to be done, and Windfall is set to just tell.</summary>
    public const string OnlyTold = ", only told";

    /// <summary>With the quotation marks of the rest of the window, and no full stop after a single sentence.</summary>
    private static string Plain(string text)
    {
        text = Quoted().Replace(text, "“$1”");
        return text.EndsWith('.') && !text.EndsWith("..") && text.IndexOf(". ", StringComparison.Ordinal) < 0 ? text[..^1] : text;
    }

    [GeneratedRegex(@"(?<!\w)'([^'\n]+)'(?!\w)")]
    private static partial Regex Quoted();
}
