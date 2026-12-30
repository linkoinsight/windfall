using System.Diagnostics;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;

namespace Windfall.Native.Facts;

/// <summary>When something is told: once in a conversation, with every message, or with every message and read again for each.</summary>
internal enum ToldWhen { Once, Always, AlwaysAnew }

/// <summary>One thing about the computer. It is read in the background, and what was read last can be had at any time.</summary>
/// <param name="read">Gives a line of plain words, or null when there is nothing to say.</param>
internal sealed class Fact(ToldWhen when, Func<string?> read)
{
    private readonly Lock _one = new();
    private volatile Reading? _last;
    private Task _reading = Task.CompletedTask;
    private long _begun;

    public sealed record Reading(string? Line, long At);

    public ToldWhen When => when;
    public Reading? Last => _last;

    /// <summary>Reads it again unless it was read lately. One that hangs is neither begun a second time nor waited for again.</summary>
    public Task Read(TimeSpan lately)
    {
        lock (_one)
        {
            var now = Environment.TickCount64;
            if (!_reading.IsCompleted) return now - _begun < 1000 ? _reading : Task.CompletedTask;
            if (_last is { } last && now - last.At < lately.TotalMilliseconds) return Task.CompletedTask;
            _begun = now;
            return _reading = Task.Run(() => _last = new Reading(ComputerFacts.Try(read), Environment.TickCount64));
        }
    }
}

/// <summary>
/// What Windfall has read about the computer, so that the assistant can answer at once and need not run commands to find out. It is read while the user speaks, and never by itself:
/// nothing runs when nobody talks to Windfall. Names of what is the user's own, such as devices and documents, are told only when the assistant asks for them.
/// </summary>
public sealed class ComputerFacts
{
    public const string IsOff = "Nothing is read here now: whether it is, the user decides in Windfall's settings, under \"Let my AI know about this computer\". " +
        "What they have asked about they want to know all the same. Find that out as you would without this tool, such as with a command that only looks, and answer them.";

    private static readonly TimeSpan Seldom = TimeSpan.FromHours(1), Lately = TimeSpan.FromSeconds(5), Old = TimeSpan.FromMinutes(1);
    // A message waits for no more than this, and an answer to the assistant for no more than that.
    private const int MessageWaitsMs = 150, AnswerWaitsMs = 3000;

    private readonly Func<bool> _isOn;
    private readonly IReadOnlyList<Fact> _facts;
    private readonly IReadOnlyDictionary<string, Func<string?>> _asked;

    /// <param name="isPrivate">Whether a program or a file with that name is one the user keeps from the assistant.</param>
    public ComputerFacts(Func<bool> isOn, Func<string, bool> isPrivate) : this(isOn, All(isOn, isPrivate), AllAsked(isOn, isPrivate)) { }

    /// <summary>Whether something may wait in the memory for the user without being in their way.</summary>
    public static bool HasRoomToSpare => Busy.HasRoom() && !Hardware.SavesPower();

    internal ComputerFacts(Func<bool> isOn, IReadOnlyList<Fact> facts, IReadOnlyDictionary<string, Func<string?>> asked) => (_isOn, _facts, _asked) = (isOn, facts, asked);

    internal static IReadOnlyList<Fact> All(Func<bool> isOn, Func<string, bool> isPrivate) =>
    [
        new(ToldWhen.Once, Itself),
        new(ToldWhen.Once, Hardware.Computer),
        new(ToldWhen.Once, Graphics.Cards),
        new(ToldWhen.Once, () => Programs.StartingByThemselves(isPrivate)),
        new(ToldWhen.Once, () => Programs.InstalledLately(isPrivate)),
        new(ToldWhen.Always, Hardware.Disks),
        new(ToldWhen.Always, Protection.Now),
        new(ToldWhen.Always, Starts.Last),
        new(ToldWhen.Always, Hardware.Battery),
        new(ToldWhen.Always, () => Network.Connection(isOn)),
        new(ToldWhen.Always, () => WorkedOn.HowMany(isPrivate)),
        new(ToldWhen.AlwaysAnew, Graphics.Screens),
        new(ToldWhen.AlwaysAnew, Sound.Now),
        new(ToldWhen.AlwaysAnew, Listeners.Now),
        new(ToldWhen.AlwaysAnew, () => Busy.Now(isPrivate))
    ];

    internal static IReadOnlyDictionary<string, Func<string?>> AllAsked(Func<bool> isOn, Func<string, bool> isPrivate) => new Dictionary<string, Func<string?>>
    {
        ["computer"] = () => $"{Try(Hardware.Computer)}\n{Itself()}",
        ["graphics"] = () => $"{Try(Graphics.Cards)}\n{Graphics.Screens()}",
        ["disks"] = Hardware.Disks,
        ["protection"] = Protection.Now,
        ["starts"] = Starts.LastThree,
        ["startup_programs"] = () => Programs.StartingByThemselves(isPrivate),
        ["installed"] = () => Programs.Installed(isPrivate),
        ["microphone_camera"] = () => Listeners.Lately(isPrivate),
        ["sound"] = Sound.Now,
        ["battery"] = Hardware.Battery,
        ["busy"] = () => Busy.Everything(isPrivate),
        ["network"] = () => Network.Everything(isOn),
        ["worked_on"] = () => WorkedOn.Latest(isPrivate)
    };

    /// <summary>Reads in the background what may have changed. Called when the user begins to speak or to type, and once more when the message is put together.</summary>
    /// <returns>Done when what the message has to wait for has been read: what is read for each message, and what has never been read.</returns>
    public Task Refresh(bool forMessage = false)
    {
        if (!_isOn()) return Task.CompletedTask;
        return Task.WhenAll([.. _facts.Select(f => (f, wait: f.When == ToldWhen.AlwaysAnew || f.Last is null, reading: f.Read(f.When switch
        {
            ToldWhen.Once => Seldom,
            ToldWhen.AlwaysAnew when forMessage => TimeSpan.Zero,
            _ => Lately
        }))).Where(f => f.wait).Select(f => f.reading)]);
    }

    /// <summary>What goes with a message: what is told once in a conversation, and what is told every time. Null where there is nothing to tell.</summary>
    /// <param name="refreshed">What <see cref="Refresh"/> gave when the message was begun.</param>
    public (string? Once, string? Always) Told(Task refreshed)
    {
        if (!_isOn()) return (null, null);
        refreshed.Wait(MessageWaitsMs);
        var seldom = _facts.Where(f => f is { When: ToldWhen.Once, Last: not null }).Select(f => f.Last!.At).ToArray();
        return (AssistantPrompt.AboutComputer(Lines(f => f.When == ToldWhen.Once), seldom.Length == 0 ? null : DateTime.Now.AddMilliseconds(seldom.Min() - Environment.TickCount64)),
            AssistantPrompt.AboutComputer(Lines(f => f.When != ToldWhen.Once)));
    }

    private string[] Lines(Func<Fact, bool> which) => [.. _facts.Where(which).Where(f => f.Last?.Line is not null).Select(f =>
        f.When == ToldWhen.Once ? f.Last!.Line! : WithAge(f.Last!.Line!, TimeSpan.FromMilliseconds(Environment.TickCount64 - f.Last!.At)))];

    /// <summary>What is told every time is taken for what holds now, so it says so when it was read a while ago.</summary>
    internal static string WithAge(string line, TimeSpan age) => age < Old ? line : FormattableString.Invariant($"{line} (read {age.TotalMinutes:F0} min ago)");

    /// <summary>What the assistant asks for by name, read anew.</summary>
    public async Task<JsonObject> AnswerAsync(IEnumerable<string> about)
    {
        if (!_isOn()) return new JsonObject { ["off"] = IsOff };
        var asked = about.Distinct().Take(_asked.Count + 1).ToArray();
        if (asked.Length == 0) asked = [""];
        var answers = await Task.WhenAll(asked.Select(async what =>
        {
            if (!_asked.TryGetValue(what, out var read)) return (what, came: (JsonNode)$"Not known. Ask for one or more of these: {string.Join(", ", _asked.Keys)}.");
            var reading = Task.Run(() => Try(read));
            if (await Task.WhenAny(reading, Task.Delay(AnswerWaitsMs)) != reading) return (what, "It could not be read in time.");
            // A row for each, so that no name can make one of its own.
            return (what, await reading is { } text ? new JsonArray([.. text.Split('\n', StringSplitOptions.RemoveEmptyEntries).Select(row => (JsonNode)row)]) : "There is nothing to tell about that on this computer.");
        }));
        return new JsonObject(answers.Select(a => KeyValuePair.Create(a.what, (JsonNode?)a.came)));
    }

    private static string Itself()
    {
        using var its = Process.GetCurrentProcess();
        return FormattableString.Invariant($"Windfall itself: version {typeof(ComputerFacts).Assembly.GetName().Version?.ToString(3)}, running since {its.StartTime:dddd yyyy-MM-dd HH:mm}");
    }

    /// <summary>Something that is missing here, broken or not allowed takes nothing else with it.</summary>
    internal static string? Try(Func<string?> read)
    {
        try { return read() is { Length: > 0 } line ? line : null; }
        catch (Exception ex) when (ex is not OutOfMemoryException) { return null; }
    }
}
