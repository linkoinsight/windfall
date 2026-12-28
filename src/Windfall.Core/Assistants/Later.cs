using System.Globalization;
using System.Text.Json;
using System.Text.RegularExpressions;
using Windfall.Core.Formatting;

namespace Windfall.Core.Assistants;

/// <summary>Something the user has asked for at a time to come, once or again and again.</summary>
/// <param name="IsWork">True for something that is to be done then, false for words they are to hear.</param>
/// <param name="First">The first time, by the clock on their wall. What comes again is counted from it, so that neither summer time nor a short month moves it.</param>
/// <param name="Every">How often it comes again, such as "day", "weekday" or "20 minutes". Null for once.</param>
/// <param name="Of">The one it is once more, when it is (<see cref="LaterStore.Again"/>). 0 when it never was for later: they asked for it at once, and were away when it took their yes.</param>
/// <param name="Said">What they said when they asked for it, word for word. That is what they have asked for, and <paramref name="Text"/> is how it was understood.</param>
public sealed record Arranged(int Id, bool IsWork, string Text, DateTime First, DateTime Next, string? Every, IReadOnlyList<string> Said, DateTime AskedFor, int? Of = null)
{
    /// <summary>What they asked for in their own words, for telling them what came of it.</summary>
    [System.Text.Json.Serialization.JsonIgnore] public string Asked => Said is { Count: > 0 } ? Said[^1] : Text;

    /// <summary>What they asked for at once and could not be ended without them, for when they are back.</summary>
    public static Arranged ForWhenTheyAreBack(IReadOnlyList<string> said, DateTime now) => new(0, true, said[^1], now, now, null, said, now, Of: 0);

    /// <summary>Whether it was asked for at once, and only waits for them.</summary>
    [System.Text.Json.Serialization.JsonIgnore] public bool IsLeft => Of == 0;

    /// <summary>When it was to be, in a few words.</summary>
    public string Was(DateTime now) => Next.ToString(Next.Date == now.Date ? "HH:mm" : "d MMM HH:mm", CultureInfo.InvariantCulture);

    /// <summary>When it comes next, in a few words.</summary>
    public string When(DateTime now)
    {
        var clock = Next.ToString("HH:mm", CultureInfo.InvariantCulture);
        return Every switch
        {
            "day" => $"Every day {clock}",
            "weekday" => $"Every weekday {clock}",
            { } every => $"Every {every}, next {(Next.Date == now.Date ? "" : Next.ToString("d MMM ", CultureInfo.InvariantCulture))}{clock}",
            null when Next.Date == now.Date => $"Today {clock}",
            null when Next.Date == now.Date.AddDays(1) => $"Tomorrow {clock}",
            null => Next.ToString("ddd d MMM HH:mm", CultureInfo.InvariantCulture)
        };
    }
}

/// <summary>What came of something that was arranged, until somebody has been told.</summary>
/// <param name="Rest">What there is still to do when they are there. Null when there is nothing.</param>
/// <param name="IsBegun">True when some of that has been done already.</param>
public sealed record Untold(DateTime At, string Title, string Text, Arranged? Rest = null, bool IsBegun = false);

/// <summary>What the user has asked for at times to come. It is written down, so that it is still there when the computer has been off.</summary>
public sealed partial class LaterStore(string path)
{
    /// <summary>The most there can be, and the longest that something can be: all of it is shown to the user, and nobody reads more than that.</summary>
    public const int Most = 50, Longest = 1000;
    private const int MostUntold = 20;
    private static readonly TimeSpan BetweenWork = TimeSpan.FromMinutes(30);
    private static readonly JsonSerializerOptions Plain = new() { WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private readonly Lock _gate = new();
    private Kept? _kept;
    private int _last;

    private sealed record Kept(List<Arranged> Arranged, List<Untold> Untold);

    /// <summary>All of it, what comes first first.</summary>
    public IReadOnlyList<Arranged> All { get { lock (_gate) return [.. Known().OrderBy(a => a.Next)]; } }

    /// <summary>What it is time for now, also when the time came while the computer was off. It stays until <see cref="Done"/> is told, so that nothing is lost in between.</summary>
    public IReadOnlyList<Arranged> Due(DateTime now)
    {
        lock (_gate)
        {
            var all = Known();
            if (!all.Exists(a => a.Next <= now)) return [];
            // After a day off it is this morning that counts, and not the one that was missed.
            for (var i = 0; i < all.Count; i++)
                if (all[i] is { Every: { } every } a && a.Next <= now && Around(a.First, every, now).Last is { } last && last > a.Next) all[i] = a with { Next = last };
            return [.. all.Where(a => a.Next <= now).OrderBy(a => a.Next)];
        }
    }

    /// <param name="at">A date and a time on their clock, or how long from now, such as "+10 minutes".</param>
    /// <returns>What was arranged, or what was wrong, in words for the assistant.</returns>
    public (Arranged? Made, string? Problem) Set(bool isWork, string? text, string? at, string? every, IReadOnlyList<string> said, DateTime now)
    {
        text = AnswerLinks.WithoutMarks(text ?? "");
        if (string.IsNullOrWhiteSpace(text)) return (null, "text is missing: what they are to hear, or what you are to do then.");
        if (text.Trim().Length > Longest) return (null, "text is too long to be shown to them. Say it in a few sentences.");
        if (ReadEvery(every) is not { } again) return (null, "every is left out for once, or is hour, day, weekday, week, month, year or a number of them, such as \"20 minutes\".");
        if (isWork && again.Unit == "minute" && again.Count < BetweenWork.TotalMinutes) return (null, "Work can be done every 30 minutes at the most, or it uses up their plan.");
        DateTime first;
        if (at is not null && FromNow().Match(at) is { Success: true } m && int.TryParse(m.Groups[1].Value, out var count) && count <= (m.Groups[2].Value.StartsWith("month", StringComparison.OrdinalIgnoreCase) ? 120 : 100_000)) first = Step(now, count, m.Groups[2].Value.ToLowerInvariant());
        else if (DateTime.TryParse(at, CultureInfo.InvariantCulture, DateTimeStyles.None, out var written)) first = written;
        else return (null, $"at is a date and a time on their clock, such as 2026-12-26T08:00, or how long from now, such as +10 minutes. It is {now:yyyy-MM-dd HH:mm} now.");
        first = DateTime.SpecifyKind(first, DateTimeKind.Unspecified);
        if (first > now.AddYears(10)) return (null, "That is more than ten years from now.");
        var how = again.Unit.Length == 0 ? null : again.Count == 1 ? again.Unit : $"{again.Count} {again.Unit}s";
        if (how is null && first < now.AddMinutes(-1)) return (null, $"That time has passed. It is {now:dddd yyyy-MM-dd HH:mm} now.");
        var next = how is not null && (first < now || !Fits(first, again.Unit)) ? After(first, how, now) : first;

        lock (_gate)
        {
            // Said once and arranged twice, when the answer to the first did not come.
            if (Known().Find(a => a.IsWork == isWork && a.Text == text.Trim() && a.Next == next && a.Every == how) is { } same) return (same, null);
            if (Known().Count >= Most) return (null, $"There are {Most} already. Ask them which can go.");
            var made = new Arranged(NewId(), isWork, text.Trim(), first, next, how, [.. said], now);
            Known().Add(made);
            return Save() ? (made, null) : (made, "It could not be written down, so it is forgotten when Windfall is closed. Tell them so.");
        }
    }

    public Arranged? Remove(int id)
    {
        lock (_gate)
        {
            if (Known().Find(a => a.Id == id) is not { } gone) return null;
            Known().Remove(gone);
            Save();
            return gone;
        }
    }

    /// <summary>The same once more, at another time.</summary>
    public Arranged Again(Arranged what, DateTime at)
    {
        lock (_gate)
        {
            var again = what with { Id = NewId(), First = at, Next = at, Every = null, Of = what.Of ?? what.Id };
            Known().Add(again);
            Save();
            return again;
        }
    }

    /// <summary>Puts back what was removed.</summary>
    public void PutBack(Arranged what)
    {
        lock (_gate)
        {
            if (Known().Exists(a => a.Id == what.Id)) return;
            Known().Add(what);
            Save();
        }
    }

    /// <summary>It has been told or done. What comes again waits for its next time, and the times that passed meanwhile are not made up for.</summary>
    public void Done(Arranged what, DateTime now)
    {
        lock (_gate)
        {
            // Removed or arranged another way since.
            var i = Known().FindIndex(a => a.Id == what.Id && a.Next == what.Next);
            if (i < 0) return;
            if (what.Every is { } every) Known()[i] = what with { Next = After(what.First, every, now) };
            else Known().RemoveAt(i);
            Save();
        }
    }

    /// <summary>What nobody has been told yet, the oldest first. Work that was done in the night is still to be told in the morning, also when Windows has started again meanwhile.</summary>
    public IReadOnlyList<Untold> Untold { get { lock (_gate) return [.. Read().Untold]; } }

    public void Keep(Untold what)
    {
        lock (_gate)
        {
            Read().Untold.Add(what);
            if (Read().Untold.Count > MostUntold) Read().Untold.RemoveAt(0);
            Save();
        }
    }

    public void Told(Untold what) { lock (_gate) if (Read().Untold.Remove(what)) Save(); }

    /// <summary>The first time after now for something that comes again.</summary>
    internal static DateTime After(DateTime first, string every, DateTime now) => Around(first, every, now).Next;

    /// <summary>The last time that has come, if one has, and the first that has not.</summary>
    private static (DateTime? Last, DateTime Next) Around(DateTime first, string every, DateTime now)
    {
        var (count, unit) = ReadEvery(every)!.Value;
        DateTime? last = null;
        if (unit == "weekday")
        {
            // From before the weekend.
            for (var day = first > now.AddDays(-3) ? first : now.Date.AddDays(-3) + first.TimeOfDay; ; day = day.AddDays(1))
            {
                if (!Fits(day, unit)) continue;
                if (day > now) return (last, day);
                last = day;
            }
        }
        // Counted from the first time and not from the last, or the 31st would be the 28th for good after February.
        long passed = unit switch
        {
            "month" => ((now.Year - first.Year) * 12 + now.Month - first.Month) / count,
            "year" => (now.Year - first.Year) / count,
            _ => (now - first).Ticks / (Step(first, count, unit) - first).Ticks
        };
        for (var k = Math.Max(0, passed - 1); ; k++)
        {
            var time = Step(first, checked((int)(k * count)), unit);
            if (time > now) return (last, time);
            last = time;
        }
    }

    private static bool Fits(DateTime day, string unit) => unit != "weekday" || day.DayOfWeek is not (DayOfWeek.Saturday or DayOfWeek.Sunday);

    private static DateTime Step(DateTime from, int count, string unit) => unit switch
    {
        "second" => from.AddSeconds(count),
        "minute" => from.AddMinutes(count),
        "hour" => from.AddHours(count),
        "week" => from.AddDays(7L * count),
        "month" => from.AddMonths(count),
        "year" => from.AddYears(count),
        _ => from.AddDays(count)
    };

    /// <returns>How many of what, with no unit for once. Null when it cannot be read.</returns>
    private static (int Count, string Unit)? ReadEvery(string? every)
    {
        if (string.IsNullOrWhiteSpace(every) || every.Trim().Equals("once", StringComparison.OrdinalIgnoreCase)) return (1, "");
        if (Often().Match(every) is not { Success: true } m) return null;
        var unit = m.Groups[2].Value.ToLowerInvariant();
        var count = m.Groups[1].Length == 0 ? 1 : int.TryParse(m.Groups[1].Value, out var n) ? n : 0;
        return count is < 1 or > 1000 || (unit == "weekday" && count > 1) ? null : (count, unit);
    }

    [GeneratedRegex(@"^\s*(?:every\s+)?(\d{0,4})\s*(minute|hour|day|weekday|week|month|year)s?\s*$", RegexOptions.IgnoreCase)]
    private static partial Regex Often();

    [GeneratedRegex(@"^\s*(?:\+|in\s)\s*(\d{1,6})\s*(second|minute|hour|day|week|month)s?\s*$", RegexOptions.IgnoreCase)]
    private static partial Regex FromNow();

    // Called with the gate held. A number is never used twice, or what was removed could be taken for what came after it.
    private int NewId() => _last = Math.Max(_last, Known().Select(a => a.Id).DefaultIfEmpty().Max()) + 1;

    // Called with the gate held.
    private List<Arranged> Known() => Read().Arranged;

    // Called with the gate held.
    private Kept Read()
    {
        if (_kept is not null) return _kept;
        try
        {
            if (File.Exists(path) && JsonSerializer.Deserialize<Kept>(File.ReadAllText(path), Plain) is { } kept)
                return _kept = new([.. (kept.Arranged ?? []).Where(a => a is { Text.Length: > 0, Said: not null } && ReadEvery(a.Every) is not null)], [.. (kept.Untold ?? []).Where(u => u is { Title: not null, Text: not null })]);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { /* What cannot be read is left where it is until something new is written. */ }
        return _kept = new([], []);
    }

    private bool Save()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            // All of it or nothing, also when the power goes in the middle.
            File.WriteAllText(path + ".new", JsonSerializer.Serialize(_kept, Plain));
            File.Move(path + ".new", path, overwrite: true);
            return true;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return false; }
    }
}
