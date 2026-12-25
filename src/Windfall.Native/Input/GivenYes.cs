using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Native.Input;

/// <summary>
/// What the user has said yes to a moment ago, so that nobody has to say the same yes twice: when the program itself asks "Are you sure?" right after, when it is the same switch
/// again, and for the rest of the same thing once the user has said that it goes for all. Only for taking something away. Money, commands and access are asked about every time.
/// </summary>
/// <param name="look">What there is just before the press, so that a question that comes up after the yes can be told from one that was there.</param>
public sealed class GivenYes(Func<DateTimeOffset>? clock = null, Func<long, GivenYes.Before>? look = null)
{
    /// <param name="Windows">The windows that are open.</param>
    /// <param name="Words">All that is written in the one with the button. Null when it could not be read.</param>
    public sealed record Before(IReadOnlySet<long> Windows, string? Words);

    /// <param name="What">The word on the button, or the key.</param>
    /// <param name="Label">All that stands on it.</param>
    /// <param name="Around">What stood around it. Null when that could not be read, or when it was a key.</param>
    /// <param name="IsForGood">Whether the user was told that it may not come back.</param>
    public sealed record Yes(bool ForWork, string Program, string Window, long Handle, string What, string Label, string? Around, bool IsKey, bool IsSwitch, bool IsForGood, bool ForAll, Before? Was = null);

    private static readonly TimeSpan Lately = TimeSpan.FromMinutes(10), AtMost = TimeSpan.FromMinutes(30), RightAfter = TimeSpan.FromSeconds(90);

    private readonly Lock _lock = new();
    private readonly List<(Yes Yes, DateTimeOffset Since, DateTimeOffset At)> _given = [];
    private (Yes Yes, DateTimeOffset At)? _last;

    private DateTimeOffset Now => clock?.Invoke() ?? DateTimeOffset.UtcNow;

    /// <summary>The yes that this is part of, or null when the user has to be asked.</summary>
    public Yes? For(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, ActionContext context, bool forWork)
    {
        if (Read(step, element, window, decision, context, forWork) is not { } now) return null;
        lock (_lock)
        {
            var at = Now;
            _given.RemoveAll(y => at - y.At > Lately || at - y.Since > AtMost);
            if (_last is { } last && at - last.At <= RightAfter && IsAskedAgain(last.Yes, now)) return last.Yes with { ForAll = false, What = "" };

            var i = _given.FindLastIndex(y => IsSame(y.Yes, now) && (y.Yes.ForAll || (y.Yes.IsSwitch && now.IsSwitch)));
            if (i < 0) return null;
            _given[i] = _given[i] with { At = at };
        }
        return now with { Was = look?.Invoke(now.Handle) };
    }

    /// <summary>Whether the user has said yes to the same kind of thing in the same window before, so that "Yes to all" means something.</summary>
    public bool CanGoForAll(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, ActionContext context, bool forWork)
    {
        // What a key takes away is whatever is selected, which can be everything, and "OK" means something else every time.
        if (Read(step, element, window, decision, context, forWork) is not { } now || now.IsKey || RiskLexicon.IsPlainYes(now.Label)) return false;
        lock (_lock) return _given.Any(y => Now - y.At <= Lately && IsSame(y.Yes, now));
    }

    /// <summary>The user said yes.</summary>
    public Yes? Said(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, ActionContext context, bool forWork, bool forAll)
    {
        if (Read(step, element, window, decision, context, forWork) is not { } now) return null;
        now = now with { ForAll = forAll, Was = look?.Invoke(now.Handle) };
        lock (_lock) _given.Add((now, Now, Now));
        return now;
    }

    /// <summary>A step was done.</summary>
    /// <param name="yes">The yes it was done with, or null when it needed none.</param>
    public void Did(ActionStep step, Yes? yes)
    {
        // Looking around changes nothing.
        if (step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.HoverId or ActionKind.HoverXy or ActionKind.Scroll) return;
        lock (_lock) _last = yes is { What.Length: > 0 } ? (yes, Now) : null;
    }

    /// <summary>A new request, or a no: what was said yes to before has nothing to do with it.</summary>
    public void Forget(bool forWork)
    {
        lock (_lock)
        {
            _given.RemoveAll(y => y.Yes.ForWork == forWork);
            if (_last?.Yes.ForWork == forWork) _last = null;
        }
    }

    /// <summary>Everything is forgotten: the user has stopped it all.</summary>
    public void Forget()
    {
        Forget(false);
        Forget(true);
    }

    private static Yes? Read(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, ActionContext context, bool forWork)
    {
        // Where two things lie at one place it is not certain which of them it is about.
        if (window is null || context.AlsoThere is not null || !RiskPolicyEngine.IsAboutLosing(decision)) return null;
        var pressed = element;
        if (step.Kind == ActionKind.KeyCombo)
        {
            var keys = RiskPolicyEngine.NormalizeKeyCombo(step.Keys ?? "");
            if (keys is not ("enter" or "space")) return new Yes(forWork, window.ProcessName, window.Title, window.Handle, keys, keys, null, IsKey: true, IsSwitch: false, IsForGood: keys == "shift+delete", ForAll: false);
            pressed = context.Focused;
        }
        else if (RiskPolicyEngine.UsesKeyboard(step)) return null;
        if (RiskLexicon.Normalize(pressed?.Name is { Length: > 0 } name ? name : step.TargetName) is not { Length: > 0 } label) return null;
        var word = (RiskLexicon.MatchLabel(label, anywhereWhenLong: true)?.Word ?? label).Trim().ToLowerInvariant();
        return new Yes(forWork, window.ProcessName, window.Title, window.Handle, word, label.ToLowerInvariant(), RiskLexicon.Normalize(context.NearbyText ?? context.Around) is { Length: > 0 } around ? around : null, IsKey: false,
            IsSwitch: pressed?.ControlType is "RadioButton" or "CheckBox", IsForGood: decision.Reason == RiskLexicon.Consequence("delete"), ForAll: false);
    }

    // All that stands on the button has to be the same: "Delete account" is not "Delete".
    private static bool IsSame(Yes one, Yes other) => one.ForWork == other.ForWork && !one.IsKey && !other.IsKey && one.Label == other.Label && one.Program.Equals(other.Program, StringComparison.OrdinalIgnoreCase) && InputExecutor.SameTitle(one.Window, other.Window);

    /// <summary>"Delete displayed data", and then the program: "Delete site data displayed? You'll be signed out." The question is about the same, and was not there before.</summary>
    private static bool IsAskedAgain(Yes last, Yes now) =>
        last.ForWork == now.ForWork && last.Program.Equals(now.Program, StringComparison.OrdinalIgnoreCase) && !now.IsKey && !now.IsSwitch &&
        // "OK", or the same word and nothing more, or the very same button.
        (RiskLexicon.IsPlainYes(now.Label) || now.Label == now.What && (last.IsKey || now.What == last.What) || now.Label == last.Label) &&
        now.Around is { } text && RiskLexicon.QuestionAboutLosing(text) is { } question &&
        // In a window that has come up since. Or in the same one, where it stood nowhere before: a page can have another "Delete", with a question of its own, further down.
        last.Was is { } was && (now.Handle != last.Handle ? !was.Windows.Contains(now.Handle)
            : was.Words is { } words && !RiskLexicon.Normalize(words).Contains(question, StringComparison.OrdinalIgnoreCase) && !RiskLexicon.SaysForGood(text)) &&
        // Into the Recycle Bin was what the user said yes to, and for good is something else.
        (last.IsForGood || !RiskLexicon.SaysForGood(text));
}
