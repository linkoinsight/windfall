using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Models;

namespace Windfall.Core.Assistants;

/// <summary>Decides how much thought a request gets. Most are small, and answering those quickly is what makes the rest feel quick.</summary>
public static partial class ThoughtSwitch
{
    // A long request is seldom a small one, whatever language it is in.
    private const int LongRequest = 45;

    public static Thought For(string said, BrainGear chosen) => chosen switch
    {
        BrainGear.Lite => Thought.Quick,
        BrainGear.Pro => Thought.Thorough,
        _ => Questions.NeedsThought(said) || Letters.Words(said).Count >= LongRequest ? Thought.Thorough : Thought.Quick
    };

    /// <summary>"Switch to thorough mode" and the like.</summary>
    public static bool TryMatch(string? said, out BrainGear chosen)
    {
        var match = Sentence().Match((said ?? string.Empty).Trim().TrimEnd('.', '!', '?'));
        chosen = match.Groups["gear"].Value.ToLowerInvariant() switch
        {
            "pro" or "deep" or "smart" or "thorough" => BrainGear.Pro,
            "lite" or "fast" or "quick" => BrainGear.Lite,
            _ => BrainGear.Auto
        };
        return match.Success;
    }

    [GeneratedRegex(@"^(?:(?:okay|ok|hey|please|can\s+you|could\s+you|let's)[,\s]+)*(?:switch\s+to|use|set|enable)\s+(?<gear>auto|automatic|lite|fast|quick|pro|deep|smart|thorough)(?:\s+(?:mode|model|gear|thinking))?$", RegexOptions.IgnoreCase)]
    private static partial Regex Sentence();
}
