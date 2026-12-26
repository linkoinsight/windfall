using System.Globalization;
using System.Text.RegularExpressions;
using System.Windows.Automation;
using Windfall.Core.FastPath;
using Windfall.Core.Models;

namespace Windfall.Native.Uia;

/// <summary>
/// Fields that hold a choice or a date, and no text of their own. What is pasted into them is ignored, and when their value is set from outside a browser answers "done" and
/// changes nothing. They are set the way a person sets them: the list is opened and one of the choices taken, and the parts of a date are typed one by one.
/// </summary>
internal static partial class FieldsWithoutText
{
    /// <summary>A drop-down list that nobody can write in.</summary>
    public static bool IsChoice(AutomationElement field) => LiveElementReader.Bounded(() =>
        field.Current.ControlType == ControlType.ComboBox && !field.TryGetCurrentPattern(TextPattern.Pattern, out _) &&
        field.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out var list) && ((ExpandCollapsePattern)list).Current.ExpandCollapseState != ExpandCollapseState.LeafNode &&
        field.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit)) is null && !SaysItCanBeWrittenIn(field) ? "" : null) is not null;

    // A browser says so of every list, but there a field for text has more to tell. The lists of Windows itself have the field one can write in inside them.
    private static bool SaysItCanBeWrittenIn(AutomationElement field) => field.Current.FrameworkId is not ("Chrome" or "Gecko" or "Win32" or "WinForm") &&
        field.TryGetCurrentPattern(ValuePattern.Pattern, out var value) && !((ValuePattern)value).Current.IsReadOnly;

    private sealed record Item(string Name, AutomationElement Handle, string Key);

    /// <summary>Takes one of the choices in a drop-down list, and reads back what the field says then.</summary>
    /// <param name="mayTake">False for a choice that has to be asked about. Then the list is left open.</param>
    /// <returns>Whether the field says so now, null when nothing was chosen, and what to say about it. Nothing at all when the program does not tell what is in the list, and it may be one to write in.</returns>
    public static (bool? Stands, string Say)? Choose(AutomationElement field, string wanted, nint window, Func<UiElementNode, bool> mayTake, Func<bool> isStopped)
    {
        var before = Says(field);
        if (LocalIntentRouter.IsCalled(before, wanted)) return (true, $"already says '{before}'.");
        if (!field.Current.IsEnabled) return (null, "is switched off.");
        var list = (ExpandCollapsePattern)field.GetCurrentPattern(ExpandCollapsePattern.Pattern);
        bool IsOpen() { try { return list.Current.ExpandCollapseState == ExpandCollapseState.Expanded; } catch (ElementNotAvailableException) { return false; } }
        void Close() { if (IsOpen()) ElementRegistry.Carefully("ExpandCollapsePattern", list.Collapse, () => null); }

        // Some say only a part of it when they are closed: +46 for "Sweden (+46)".
        bool IsSaid(string choice) => Says(field) is { Length: > 0 } says && (LocalIntentRouter.IsCalled(says, choice) || (says != before && choice.Contains(says, StringComparison.OrdinalIgnoreCase)));

        var wasOpen = IsOpen();
        if (ElementRegistry.IsOfWindows(field) && new nint(field.Current.NativeWindowHandle) is var old && OldControls.ChoicesIn(old) is { } names)
        {
            var which = Meant(names, wanted);
            if (which < 0 && !wasOpen)
            {
                // Some are only filled when they are opened.
                ElementRegistry.Carefully("ExpandCollapsePattern", list.Expand, () => null);
                Thread.Sleep(100);
                which = Meant(names = OldControls.ChoicesIn(old) ?? names, wanted);
                Close();
            }
            if (which < 0) return (null, NotAmong(names, wanted));
            if (!mayTake(new UiElementNode(0, "ListItem", names[which], null, null, default, true, true, false, false, 0, null))) { ElementRegistry.Carefully("ExpandCollapsePattern", list.Expand, () => null); return (null, HasToBeAsked(names[which])); }
            if (isStopped()) return (null, "was not set: stopped.");
            OldControls.TakeChoice(old, which);
            ElementRegistry.WaitFor(() => IsSaid(names[which]), 500);
            return Now(names[which]);
        }

        // The choices of a list a web page has made itself are somewhere else in the page. They are the ones that were not there before.
        if (wasOpen && ItemsIn(field).Count == 0) { Close(); wasOpen = false; }
        var page = wasOpen || window == nint.Zero ? null : AutomationElement.FromHandle(window);
        var others = page is null ? [] : ItemsIn(page).Select(i => i.Key).ToHashSet();
        if (isStopped()) return (null, "was not set: stopped.");
        if (!wasOpen && ElementRegistry.Carefully("ExpandCollapsePattern", list.Expand, () => null) is { Outcome: InvokeOutcome.Refused } refused) return (null, $"could not be opened. {refused.Detail}");

        IReadOnlyList<Item> choices = [];
        Item? choice = null;
        var (count, since) = (0, 0L);
        for (var until = Environment.TickCount64 + 1500; ; Thread.Sleep(40))
        {
            choices = ItemsIn(field);
            if (choices.Count == 0 && page is not null) choices = [.. ItemsIn(page).Where(i => !others.Contains(i.Key))];
            choice = Meant([.. choices.Select(i => i.Name)], wanted) is >= 0 and var which ? choices[which] : null;
            if (choices.Count != count) (count, since) = (choices.Count, Environment.TickCount64);
            // A page can fetch them first, and say so in a line of its own.
            if (choice is not null || isStopped() || Environment.TickCount64 >= until || (count > 0 && Environment.TickCount64 - since > 400)) break;
        }
        if (isStopped()) return (null, "was not set: stopped.");
        if (choices.Count == 0)
        {
            // In a browser it is certain that nothing can be written in it.
            if (field.Current.FrameworkId is "Chrome" or "Gecko") return (null, "is open now, but the page does not tell what is in it. Look at it, and click what is meant.");
            Close();
            return null;
        }
        if (choice is null)
        {
            if (!wasOpen) Close();
            return (null, NotAmong([.. choices.Select(i => i.Name)], wanted));
        }
        var node = LiveElementReader.ReadNode(choice.Handle);
        if (!node.IsEnabled) { if (!wasOpen) Close(); return (null, $"has '{choice.Name}', but it cannot be chosen now."); }
        if (!mayTake(node)) return (null, HasToBeAsked(choice.Name));
        if (isStopped()) return (null, "was not set: stopped.");

        var taken = ElementRegistry.Carefully("SelectionItemPattern", ((SelectionItemPattern)choice.Handle.GetCurrentPattern(SelectionItemPattern.Pattern)).Select, () => ElementRegistry.WaitFor(() => IsSaid(choice.Name), 500));
        // Some only mark it, and take it when it is pressed.
        if (taken.Confirmed != true && !isStopped() && IsOpen() && choice.Handle.TryGetCurrentPattern(InvokePattern.Pattern, out var press))
            ElementRegistry.Carefully("InvokePattern", ((InvokePattern)press).Invoke, () => ElementRegistry.WaitFor(() => IsSaid(choice.Name), 500));
        Close();
        ElementRegistry.WaitFor(() => IsSaid(choice.Name), 200);
        return Now(choice.Name);

        (bool?, string)? Now(string chosen) => Says(field) is var says && IsSaid(chosen) ? (true, $"now says '{says}'.")
            : says.Length == 0 ? (false, $"was set to '{chosen}', but the program does not tell what it says now.")
            : (false, $"was set to '{chosen}', but says '{says}'. Look at it.");
    }

    private static string HasToBeAsked(string choice) => $"is open now. '{choice}' has to be asked about: click it by that name.";

    private static string NotAmong(IReadOnlyList<string> names, string wanted)
    {
        var shown = names.Where(n => n.Length > 0).Take(60).Select(n => n.Length > 60 ? n[..60] + "…" : n).ToArray();
        return $"has no '{wanted}'. It has: {string.Join(", ", shown)}{(names.Count > shown.Length ? $" and {names.Count - shown.Length} more" : "")}.";
    }

    /// <summary>The one that is called just that, or else the only one that begins with it: "Sweden" is "Sweden (+46)", and "4" is not "4.5" or "4-5 days".</summary>
    /// <returns>Which of them, or -1.</returns>
    private static int Meant(IReadOnlyList<string> names, string wanted)
    {
        for (var i = 0; i < names.Count; i++) if (LocalIntentRouter.IsCalled(names[i], wanted)) return i;
        var begins = Enumerable.Range(0, names.Count).Where(i => BeginsWith(names[i], wanted)).Take(2).ToArray();
        return begins.Length == 1 ? begins[0] : -1;
    }

    internal static bool BeginsWith(string name, string wanted) => wanted.Trim() is { Length: > 0 } start &&
        Regex.IsMatch(name, @"^\s*" + Regex.Escape(start) + @"(?![\p{L}\p{N}]|\s*[.,:/–-]\s*\d)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    private static readonly CacheRequest NameAndKey = Told(AutomationElement.NameProperty, AutomationElement.RuntimeIdProperty);

    private static CacheRequest Told(params AutomationProperty[] what)
    {
        var all = new CacheRequest();
        foreach (var one in what) all.Add(one);
        return all;
    }

    private static readonly Condition Choices = new AndCondition(
        new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ListItem), new PropertyCondition(AutomationElement.IsSelectionItemPatternAvailableProperty, true));

    private static IReadOnlyList<Item> ItemsIn(AutomationElement root)
    {
        using (NameAndKey.Activate())
            return [.. root.FindAll(TreeScope.Descendants, Choices).Cast<AutomationElement>().Select(e => new Item((e.Cached.Name ?? "").Trim(), e, LiveElementReader.ToldKey(e) ?? ""))];
    }

    /// <summary>What a drop-down list says when it is closed.</summary>
    private static string Says(AutomationElement field)
    {
        try
        {
            if (field.TryGetCurrentPattern(ValuePattern.Pattern, out var value) && ((ValuePattern)value).Current.Value is { Length: > 0 } text) return text.Trim();
            if (field.TryGetCurrentPattern(SelectionPattern.Pattern, out var chosen) && ((SelectionPattern)chosen).Current.GetSelection() is { Length: > 0 } items) return items[0].Current.Name?.Trim() ?? "";
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { }
        return "";
    }

    /// <param name="Keys">What to type in it.</param>
    /// <param name="Number">The number it says when that is done, or null when it does not say one.</param>
    public sealed record Part(AutomationElement Handle, string Keys, int? Number);

    /// <param name="Parts">Those the text says something about. Empty when it is not one that can be written there.</param>
    /// <param name="IsAll">Whether that is all that was asked for: every part of the field, or the one part.</param>
    /// <param name="Takes">What can be written in it.</param>
    public sealed record Parted(IReadOnlyList<Part> Parts, bool IsAll, string Takes);

    private sealed record Place(AutomationElement Handle, string Name, int Least, int Most);

    /// <summary>
    /// What to type where, in a date or a time that a browser shows in parts. Every country has its own order between them, and the year takes six digits before the cursor goes
    /// on by itself, so each part is written for itself.
    /// </summary>
    /// <param name="field">The whole field, or one of its parts.</param>
    /// <returns>Null when it is another kind of field.</returns>
    public static Parted? InParts(AutomationElement field, string text) => LiveElementReader.Bounded(() =>
    {
        text = text.Trim();
        var what = field.Current;
        if (what.FrameworkId is not ("Chrome" or "Gecko") || field.TryGetCurrentPattern(TextPattern.Pattern, out _)) return null;
        var isPart = what.ControlType == ControlType.Spinner;
        if (!isPart && what.ControlType != ControlType.Edit && what.ControlType != ControlType.Group && what.ControlType != ControlType.Custom) return null;
        if (isPart && !field.TryGetCurrentPattern(RangeValuePattern.Pattern, out _)) return null;

        var (whole, parts) = (field, PartsIn(field));
        // From one of its parts, the whole field is some steps further out, and says a value of its own.
        for (var i = 0; isPart && (parts.Count < 2 || !whole.TryGetCurrentPattern(ValuePattern.Pattern, out _)); i++)
        {
            if (i == 4 || TreeWalker.RawViewWalker.GetParent(whole) is not { } around || around.Current.ControlType == ControlType.Document) { return null; }
            (whole, parts) = (around, PartsIn(around));
        }

        if (parts.Count < 2) return null;
        var from = isPart ? Math.Max(0, parts.ToList().FindIndex(p => p.Handle == field)) : 0;
        var limits = parts.Select(p => (p.Least, p.Most)).ToArray();
        // Digits with nothing between them go on from the part the cursor is in.
        var keys = Shared(text, limits) ?? (InARow(text, limits[from..]) is { } row ? [.. Enumerable.Repeat<string?>(null, from), .. row] : null);
        var takes = $"takes a date as 1998-04-23 and a time as 14:30. Its parts: {string.Join(", ", parts.Select(p => $"{p.Name} ({p.Least} to {p.Most})"))}.";
        if (keys is not null) return new Parted([.. parts.Zip(keys, (p, k) => k is null ? null : NewPart(p.Handle, k)).OfType<Part>()], IsAll: !keys.Contains(null), takes);
        // Of two days or months in the same field, only the one that was meant.
        return isPart && NewPart(field, text) is { Number: { } n } one && n >= limits[from].Least && n <= limits[from].Most && (IsHalf(limits[from]) || one.Keys is not ("a" or "p")) ? new Parted([one], IsAll: true, takes) : new Parted([], IsAll: false, takes);

        static Part NewPart(AutomationElement part, string keys) =>
            int.TryParse(keys, CultureInfo.InvariantCulture, out var number) ? new(part, keys, number)
            : Regex.Match(keys, @"^([ap])\.?m?\.?$", RegexOptions.IgnoreCase) is { Success: true } half ? new(part, half.Groups[1].Value.ToLowerInvariant(), half.Groups[1].Value is "a" or "A" ? 1 : 2)
            : new(part, keys, null);
    });

    private static IReadOnlyList<Place> PartsIn(AutomationElement field)
    {
        var found = field.FindAll(TreeScope.Descendants, new AndCondition(
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Spinner), new PropertyCondition(AutomationElement.IsRangeValuePatternAvailableProperty, true)));
        return [.. found.Cast<AutomationElement>().Select(p => (Part: p, Range: ((RangeValuePattern)p.GetCurrentPattern(RangeValuePattern.Pattern)).Current)).Select(p => new Place(p.Part, p.Part.Current.Name ?? "", (int)p.Range.Minimum, (int)p.Range.Maximum))];
    }

    private static bool IsHalf((int Least, int Most) part) => part is { Least: >= 1, Most: <= 2 };

    /// <summary>A date or a time as it is written to a computer.</summary>
    [GeneratedRegex(@"^(?:(?<y>\d{4})-(?:W(?<w>\d{1,2})|(?<m>\d{1,2})(?:-(?<d>\d{1,2}))?))?(?:(?:^|[T ,]+)(?<h>\d{1,2})[:.](?<min>\d{2})(?:[:.](?<s>\d{2})(?:\.0+)?)?\s*(?<half>[ap]\.?m\.?)?)?$", RegexOptions.IgnoreCase)]
    private static partial Regex Moment();

    private static readonly string[] WithTheMonthInWords = ["d MMMM yyyy", "d MMM yyyy", "MMMM d, yyyy", "MMM d, yyyy", "MMMM d yyyy", "MMM d yyyy"];

    /// <param name="parts">The least and the most each part can be, in the order they are shown. A page can allow only some days or months.</param>
    /// <returns>What to type in each part, null for one the text says nothing about, or null altogether when not all of the text has a place, or it is not certain which.</returns>
    internal static string?[]? Shared(string text, IReadOnlyList<(int Least, int Most)> parts)
    {
        text = text.Trim();
        if (DateTime.TryParseExact(text, WithTheMonthInWords, CultureInfo.InvariantCulture, DateTimeStyles.AllowWhiteSpaces, out var named)) text = named.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);
        if (Moment().Match(text) is not { Success: true, Length: > 0 } said) return null;
        int? Of(string name) => said.Groups[name] is { Success: true } g ? int.Parse(g.Value, CultureInfo.InvariantCulture) : null;
        var keys = new string?[parts.Count];
        bool Fits(int at, int? number) => at >= 0 && at < parts.Count && number >= parts[at].Least && number <= parts[at].Most;
        bool Put(int at, int? number, int digits = 2)
        {
            if (!Fits(at, number)) return false;
            keys[at] = number!.Value.ToString("D" + digits, CultureInfo.InvariantCulture);
            return true;
        }

        // The date comes first, and there is no country where the day stands between the month and the year with the year first.
        var yearAt = parts.ToList().FindIndex(p => p.Most >= 1000);
        var ofDate = yearAt < 0 ? 0 : yearAt == 2 || parts.Count > 2 ? 3 : 2;
        var (month, day, week) = (Of("m"), Of("d"), Of("w"));
        if (Of("y") is { } year)
        {
            if (ofDate == 0 || yearAt > 2 || !Put(yearAt, year, 4)) return null;
            if (ofDate == 2)
            {
                // A month or a week.
                if (day is not null || (week is not null) != (parts[1 - yearAt].Most > 12) || week > ISOWeek.GetWeeksInYear(Math.Max(1, year)) || !Put(1 - yearAt, week ?? month)) return null;
            }
            else
            {
                if (day is null || yearAt == 1 || year < 1 || month is not (>= 1 and <= 12) || day > DateTime.DaysInMonth(year, month.Value)) return null;
                bool Goes(int m, int d) => parts[m].Most <= 12 && Fits(m, month) && Fits(d, day);
                var monthFirst = yearAt == 0 ? Goes(1, 2) : Goes(0, 1);
                var dayFirst = yearAt != 0 && Goes(1, 0);
                // Where only a few days in one month can be chosen, both can be possible.
                if (monthFirst == dayFirst && month != day) return null;
                var from = yearAt == 0 ? 1 : 0;
                if (!Put(monthFirst ? from : from + 1, month) || !Put(monthFirst ? from + 1 : from, day)) return null;
            }
        }
        if (Of("h") is { } hour)
        {
            var isHalf = said.Groups["half"].Success;
            if (hour > 23 || (isHalf && hour is 0 or > 12)) return null;
            if (isHalf) hour = hour % 12 + (said.Groups["half"].Value[0] is 'p' or 'P' ? 12 : 0);
            var rest = Enumerable.Range(ofDate, parts.Count - ofDate).ToList();
            // Before or after noon stands last, or first in East Asia. An hour or a second can be limited to the same numbers: then all minutes come after it, or the one before it is the only one.
            var halfAt = rest.Count < 3 ? -1 : IsHalf(parts[rest[^1]]) && parts[rest[^2]].Least < parts[rest[^2]].Most ? rest[^1] : parts[rest[0]] is { Least: 1, Most: 2 } && parts[rest[1]].Most <= 12 ? rest[0] : -1;
            if (halfAt >= 0)
            {
                if (!Fits(halfAt, hour < 12 ? 1 : 2)) return null;
                keys[halfAt] = hour < 12 ? "a" : "p";
                rest.Remove(halfAt);
                hour = hour % 12 == 0 && parts[rest[0]].Least > 0 ? 12 : hour % 12;
            }
            var second = Of("s");
            if (rest.Count < 2 || (rest.Count == 2 && second > 0) || !Put(rest[0], hour) || !Put(rest[1], Of("min"))) return null;
            if (rest.Count > 2 && !Put(rest[2], second ?? 0)) return null;
            if (rest.Count > 3 && !Put(rest[3], 0, 3)) return null;
        }
        return keys;
    }

    /// <summary>"04231998" where the month comes first, as whoever goes by the cursor types it.</summary>
    internal static string?[]? InARow(string text, IReadOnlyList<(int Least, int Most)> parts)
    {
        var widths = parts.Select(p => p.Most >= 1000 ? 4 : 2).ToArray();
        if (!text.All(char.IsAsciiDigit) || parts.Any(IsHalf) || widths.Sum() != text.Length) return null;
        var (keys, start) = (new string?[parts.Count], 0);
        for (var i = 0; i < parts.Count; start += widths[i++])
        {
            keys[i] = text.Substring(start, widths[i]);
            if (int.Parse(keys[i]!, CultureInfo.InvariantCulture) is var n && (n < parts[i].Least || n > parts[i].Most)) return null;
        }
        return keys;
    }

    /// <summary>Whether a part stands at a number, and shows it too: that comes a moment later.</summary>
    public static bool StandsAt(AutomationElement part, int number)
    {
        try
        {
            return part.TryGetCurrentPattern(RangeValuePattern.Pattern, out var range) && (int)((RangeValuePattern)range).Current.Value == number &&
                (!int.TryParse(LiveElementReader.ReadText(part, 32, out _), CultureInfo.InvariantCulture, out var shown) || shown == number);
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return false; }
    }
}
