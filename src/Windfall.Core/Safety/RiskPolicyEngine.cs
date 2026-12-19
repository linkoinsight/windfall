using System.Text.RegularExpressions;
using Windfall.Core.Models;

namespace Windfall.Core.Safety;

public sealed partial class RiskPolicyEngine
{
    private static readonly Regex DestructiveControlRegex = CreateDestructiveControlRegex();
    private static readonly Regex ElevatedControlRegex = CreateElevatedControlRegex();
    private static readonly Regex DangerousCommandTextRegex = CreateDangerousCommandTextRegex();

    private static readonly HashSet<string> DangerousKeyCombos = new(StringComparer.OrdinalIgnoreCase)
    {
        "shift+delete",
        "shift+del",
        "ctrl+alt+delete",
        "ctrl+alt+del",
        "alt+f4",
        "win+r",
        "win+l",
        "win+x"
    };

    private static readonly HashSet<string> PasswordControlHints = new(StringComparer.OrdinalIgnoreCase)
    {
        "password",
        "passcode",
        "pin",
        "secret",
        "api key",
        "token",
        "cvv",
        "security code"
    };

    public RiskDecision Evaluate(
        ActionStep step,
        UiElementNode? targetElement,
        WindowInfo? targetWindow,
        SafetyMode mode,
        WindfallConfig config)
    {
        // 1. Read-only / wait steps are always safe.
        if (step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.HoverId or ActionKind.HoverXy)
        {
            return new RiskDecision(RiskTier.ReadOnly, true, false, false, "Non-mutating observation/wait step.");
        }

        // 2. Hard block: password / credential fields are NEVER touched regardless of safety mode.
        if (targetElement is not null && IsPasswordTarget(targetElement))
        {
            return new RiskDecision(
                RiskTier.Forbidden,
                AllowedWithoutConfirm: false,
                HardBlocked: true,
                RequiresConfirmation: false,
                Reason: $"Hard-blocked: target element [{targetElement.Id}] '{targetElement.Name}' is a password or secret field.");
        }

        // 3. Hard block: privacy-excluded windows (password managers, credential dialogs).
        if (targetWindow is not null &&
            (targetWindow.IsPrivacyExcluded || ConfigLoader.IsWindowPrivacyExcluded(targetWindow.ProcessName, targetWindow.Title, config)))
        {
            return new RiskDecision(
                RiskTier.Forbidden,
                AllowedWithoutConfirm: false,
                HardBlocked: true,
                RequiresConfirmation: false,
                Reason: $"Hard-blocked: window '{targetWindow.Title}' ({targetWindow.ProcessName}) is protected by Privacy Shield.");
        }

        // 4. Classify mutation risk tier.
        var (tier, reason) = ClassifyMutation(step, targetElement, targetWindow, config);

        // 5. Apply active SafetyMode policy.
        return mode switch
        {
            SafetyMode.DryRun => new RiskDecision(
                tier,
                AllowedWithoutConfirm: false,
                HardBlocked: false,
                RequiresConfirmation: false,
                Reason: $"DryRun mode active ({tier}): {reason}"),

            SafetyMode.TieredLive => tier switch
            {
                RiskTier.ReadOnly or RiskTier.Benign =>
                    new RiskDecision(tier, AllowedWithoutConfirm: true, HardBlocked: false, RequiresConfirmation: false, Reason: reason),
                RiskTier.Elevated or RiskTier.Destructive =>
                    new RiskDecision(tier, AllowedWithoutConfirm: false, HardBlocked: false, RequiresConfirmation: true, Reason: reason),
                _ =>
                    new RiskDecision(RiskTier.Forbidden, false, true, false, reason)
            },

            SafetyMode.FullLive => tier switch
            {
                RiskTier.Destructive =>
                    new RiskDecision(tier, AllowedWithoutConfirm: false, HardBlocked: false, RequiresConfirmation: true, Reason: $"Destructive safeguard: {reason}"),
                RiskTier.Forbidden =>
                    new RiskDecision(RiskTier.Forbidden, false, true, false, reason),
                _ =>
                    new RiskDecision(tier, AllowedWithoutConfirm: true, HardBlocked: false, RequiresConfirmation: false, Reason: reason)
            },

            _ => new RiskDecision(RiskTier.Forbidden, false, true, false, "Unknown safety mode.")
        };
    }

    public static bool IsPasswordTarget(UiElementNode element)
    {
        if (element.IsPassword)
            return true;

        if (!element.ControlType.Equals("Edit", StringComparison.OrdinalIgnoreCase) &&
            !element.ControlType.Equals("Document", StringComparison.OrdinalIgnoreCase))
            return false;

        var combined = $"{element.Name} {element.AutomationId}";
        return PasswordControlHints.Any(h => combined.Contains(h, StringComparison.OrdinalIgnoreCase));
    }

    private static (RiskTier Tier, string Reason) ClassifyMutation(
        ActionStep step,
        UiElementNode? targetElement,
        WindowInfo? targetWindow,
        WindfallConfig config)
    {
        var label = targetElement?.Name ?? step.TargetName ?? string.Empty;
        var autoId = targetElement?.AutomationId ?? string.Empty;
        var combinedLabel = $"{label} {autoId}".Trim();
        var windowTitle = targetWindow?.Title ?? string.Empty;

        // Project-declared protected controls always require confirmation.
        foreach (var pattern in config.ProtectedControlPatterns)
        {
            if (!string.IsNullOrWhiteSpace(pattern) &&
                (combinedLabel.Contains(pattern, StringComparison.OrdinalIgnoreCase) ||
                 windowTitle.Contains(pattern, StringComparison.OrdinalIgnoreCase)))
            {
                return (RiskTier.Destructive, $"Matches project protected control '{pattern}'.");
            }
        }

        if (step.Kind == ActionKind.KeyCombo && !string.IsNullOrWhiteSpace(step.Keys))
        {
            var norm = NormalizeKeyCombo(step.Keys);
            if (DangerousKeyCombos.Contains(norm))
                return (RiskTier.Destructive, $"High-impact keyboard shortcut '{step.Keys}'.");
        }

        if (step.Kind is ActionKind.LaunchApp or ActionKind.OpenOrFocusApp && !string.IsNullOrWhiteSpace(step.AppOrTitle))
        {
            var app = step.AppOrTitle.Trim();
            if (app.Contains("powershell", StringComparison.OrdinalIgnoreCase) ||
                app.Contains("cmd", StringComparison.OrdinalIgnoreCase) ||
                app.Contains("regedit", StringComparison.OrdinalIgnoreCase) ||
                app.Contains("diskpart", StringComparison.OrdinalIgnoreCase))
            {
                return (RiskTier.Elevated, $"Launching system/shell executable '{app}'.");
            }
            return (RiskTier.Benign, $"Opening or focusing application '{app}'.");
        }

        if (step.Kind == ActionKind.OpenUrl)
        {
            var url = step.EffectiveText;
            return (RiskTier.Benign, $"Navigating browser to '{url}'.");
        }

        if (step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType && !string.IsNullOrWhiteSpace(step.EffectiveText))
        {
            if (DangerousCommandTextRegex.IsMatch(step.EffectiveText))
                return (RiskTier.Destructive, "Typed text contains potentially destructive shell/SQL command.");
        }

        if (!string.IsNullOrEmpty(combinedLabel))
        {
            if (DestructiveControlRegex.IsMatch(combinedLabel))
                return (RiskTier.Destructive, $"Control '{label}' looks destructive, financial, or irreversible.");

            if (ElevatedControlRegex.IsMatch(combinedLabel))
                return (RiskTier.Elevated, $"Control '{label}' sends external communication or submits data.");
        }

        if (targetWindow is { IsElevated: true })
        {
            return (RiskTier.Elevated, $"Target window '{targetWindow.Title}' is running elevated (Administrator).");
        }

        return (RiskTier.Benign, "Standard UI interaction.");
    }

    public static string NormalizeKeyCombo(string keys)
    {
        var parts = keys.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(p => p.ToLowerInvariant() switch
            {
                "control" => "ctrl",
                "windows" or "meta" or "super" => "win",
                "escape" => "esc",
                "return" => "enter",
                var other => other
            });
        return string.Join('+', parts);
    }

    [GeneratedRegex(@"\b(delete|remove permanently|empty recycle|format|wipe|erase|destroy|drop database|drop table|uninstall|factory reset|shut down|shutdown|restart|reboot|pay now|place order|confirm payment|purchase|checkout|wire transfer|transfer funds|revoke|terminate|deploy to prod|publish live|force push)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex CreateDestructiveControlRegex();

    [GeneratedRegex(@"\b(send|send email|send message|post comment|tweet|publish|submit|approve|merge pull request|grant access|share publicly|allow access)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex CreateElevatedControlRegex();

    [GeneratedRegex(@"(rm\s+-rf|del\s+/[fsq]|format\s+[a-z]:|remove-item\s+.*-recurse|drop\s+(table|database)|shutdown\s+/|reg\s+delete)", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex CreateDangerousCommandTextRegex();
}
