using System.Text.RegularExpressions;
using Windfall.Core.Models;

namespace Windfall.Core.Brain;

public sealed record BrainRouteDecision(
    string ModelTier,
    bool AttachScreenshot,
    string GearBadge,
    string Reason);

/// <summary>
/// Adaptive 3-Gear Model Router:
/// - Auto-escalates visual questions ("what do you see on screen/homepage?") to multimodal `flash` + 25ms window JPEG!
/// - Auto-escalates complex reasoning, architecture, debugging, or coding tasks to frontier `pro` (Neon/Carbon)!
/// - Keeps routine UI operations on blazing-fast, quota-friendly `flash_lite` (~1.0s)!
/// - Respects manual `Lite` or `Pro` gear selection from the Windfall Glass Pill or voice switch commands.
/// </summary>
public static partial class AdaptiveBrainClassifier
{
    public static bool TryMatchGearSwitchVoiceCommand(string rawTranscript, out BrainGear newGear)
    {
        newGear = BrainGear.Auto;
        if (string.IsNullOrWhiteSpace(rawTranscript))
            return false;

        var m = GearSwitchRegex().Match(rawTranscript.Trim().TrimEnd('.', '!', '?'));
        if (!m.Success)
            return false;

        var mode = m.Groups["gear"].Value.ToLowerInvariant();
        newGear = mode switch
        {
            "pro" or "deep" or "neon" or "carbon" or "smart" => BrainGear.Pro,
            "lite" or "fast" or "flash lite" => BrainGear.Lite,
            _ => BrainGear.Auto
        };
        return true;
    }

    public static BrainRouteDecision Classify(
        string transcript,
        BrainGear selectedGear,
        UiTreeSnapshot? activeUiTree = null)
    {
        var isVisual = VisualQueryRegex().IsMatch(transcript);
        var isSparseCanvas = activeUiTree is { Elements.Count: < 6 };

        if (selectedGear == BrainGear.Pro)
        {
            return new BrainRouteDecision(
                ModelTier: "pro",
                AttachScreenshot: isVisual || isSparseCanvas,
                GearBadge: isVisual ? "PRO · VISION" : "PRO · DEEP",
                Reason: "Pinned to Pro gear.");
        }

        if (selectedGear == BrainGear.Lite)
        {
            return new BrainRouteDecision(
                ModelTier: isVisual ? "flash" : "flash_lite",
                AttachScreenshot: isVisual,
                GearBadge: isVisual ? "FLASH · VISION" : "LITE · FAST",
                Reason: "Pinned to Lite gear (upgraded to Flash only for vision image).");
        }

        // BrainGear.Auto: smart dynamic escalation!
        if (DeepReasoningRegex().IsMatch(transcript))
        {
            return new BrainRouteDecision(
                ModelTier: "pro",
                AttachScreenshot: isVisual,
                GearBadge: "AUTO -> PRO",
                Reason: "Complex reasoning, debugging, or coding task auto-escalated to Pro.");
        }

        if (isVisual)
        {
            return new BrainRouteDecision(
                ModelTier: "flash",
                AttachScreenshot: true,
                GearBadge: "AUTO -> VISION",
                Reason: "Visual inspection query auto-attached live window screenshot.");
        }

        return new BrainRouteDecision(
            ModelTier: "flash_lite",
            AttachScreenshot: false,
            GearBadge: "AUTO · LITE",
            Reason: "Fast UI action routed to Flash-Lite.");
    }

    [GeneratedRegex(@"^(?:(?:okay|ok|hey|please|can\s+you|could\s+you|let's|taking)[,\s]+)*(?:switch\s+to|use|set|enable)\s+(?<gear>auto|automatic|lite|fast|flash\s+lite|pro|deep|smart|neon|carbon)(?:\s+(?:mode|model|gear|tier))?$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex GearSwitchRegex();

    [GeneratedRegex(@"\b(what\s+do\s+you\s+see|what\s+is\s+on|what's\s+on|look\s+at|describe\s+(?:the|this|my)|on\s+(?:the\s+|my\s+)?(?:screen|page|homepage|window|image|chart|diagram|video)|can\s+you\s+see|read\s+(?:the|this)\s+(?:screen|page|image)|visually)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex VisualQueryRegex();

    [GeneratedRegex(@"\b(analyze|architect|architecture|debug|refactor|fix\s+(?:the|this)\s+(?:bug|code|error|exception)|write\s+(?:a\s+)?(?:script|code|function|class)|compare\s+and\s+contrast|explain\s+why|think\s+deeply|use\s+pro|step\s+by\s+step\s+plan|complex)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex DeepReasoningRegex();
}
