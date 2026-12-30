using System.Diagnostics.Eventing.Reader;
using System.Globalization;
using System.IO;
using Microsoft.Win32;
using Windfall.Core.Assistants;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>When the computer was started, how, and why it had gone off before that. From Windows' own log.</summary>
internal static class Starts
{
    private sealed record Start(DateTime At, uint Kind, string? Why);

    /// <param name="Slept">How long the computer had been away by then since it was started.</param>
    private sealed record Reading(long At, long Slept, IReadOnlyList<Start> Starts);

    // The kind of start, a stop that somebody or something asked for, and one that nobody did. Two months back at the most.
    private const string What = """
        *[System[((Provider[@Name='Microsoft-Windows-Kernel-Boot'] and EventID=27) or (Provider[@Name='User32'] and EventID=1074) or (Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41))
        and TimeCreated[timediff(@SystemTime) <= 5184000000]]]
        """;

    // The log is long, and what stands there about a start does not change. Only waking from hibernation adds to it while Windfall is on.
    private static volatile Reading? _read;

    public static string? Last() => Told(1);

    public static string? LastThree() => Told(3);

    private static string? Told(int count)
    {
        var starts = Read();
        // Turned on in the usual way, Windows takes up its own inner part where it was.
        var whole = DateTime.Now - TimeSpan.FromMilliseconds(Environment.TickCount64);
        var last = starts.Count == 0 ? $"Last start: {Time(whole)}"
            : string.Join('\n', starts.Take(count).Select((s, i) => $"{(i == 0 ? "Last start" : "Before that")}: {Time(s.At)}, {Kind(s.Kind)}{(s.Why is null ? "" : $"; before it {s.Why}")}"));
        if (starts is [{ Kind: not 0 }, ..]) last += $"{(count > 1 ? "\nLast" : ". Last")} full start of Windows: {Time(whole)}";
        using var restart = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired");
        return $"{last}{(count > 1 ? "\n" : ". ")}{(restart is null ? "No update that is already installed waits for a restart; whether there are new updates is not looked for here" : "Windows Update WAITS FOR A RESTART")}";

        static string Time(DateTime at) => at.ToString("dddd yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture);
        static string Kind(uint kind) => kind switch { 0 => "a full start", 1 => "a fast start", _ => "woken from hibernation" };
    }

    private static IReadOnlyList<Start> Read()
    {
        var (now, slept) = (Environment.TickCount64, Environment.TickCount64 - Awake.Ms);
        if (_read is { } read && now - read.At < TimeSpan.FromHours(1).TotalMilliseconds && slept - read.Slept < 5000) return read.Starts;
        var starts = new List<Start>();
        try
        {
            using var log = new EventLogReader(new EventLogQuery("System", PathType.LogName, What) { ReverseDirection = true }) { BatchSize = 4 };
            string? fell = null;
            // From the latest and back: how it fell is written after the start that followed, and what turned it off stands before that.
            while (log.ReadEvent(TimeSpan.FromSeconds(2)) is { } entry)
            {
                using (entry)
                {
                    string First() => entry.Properties is [var first, ..] ? Convert.ToString(first.Value, CultureInfo.InvariantCulture) ?? "" : "";
                    if (entry.Id == 41) fell = First() is "" or "0" ? "it lost power, froze or was turned off with the button" : "Windows crashed (blue screen)";
                    else if (entry.Id == 27)
                    {
                        if (starts.Count == 3) break;
                        starts.Add(new Start(entry.TimeCreated ?? default, uint.TryParse(First(), out var kind) ? kind : 0, fell));
                        fell = null;
                    }
                    else if (starts is [.., { Why: null } start])
                    {
                        starts[^1] = start with { Why = By(First()) };
                        if (starts.Count == 3) break;
                    }
                }
            }
        }
        // Nobody may read it here, or it is broken. When Windows started is known all the same.
        catch (Exception ex) when (ex is EventLogException or UnauthorizedAccessException) { }
        _read = new Reading(now, slept, starts);
        return starts;
    }

    // "C:\Windows\servicing\TrustedInstaller.exe (NAME-OF-THE-COMPUTER)"
    internal static string By(string program)
    {
        var name = Named(Path.GetFileNameWithoutExtension(program.LastIndexOf(" (", StringComparison.Ordinal) is > 0 and var end ? program[..end] : program), 60);
        return name.ToLowerInvariant() is "trustedinstaller" or "mousocoreworker" or "usoclient" or "wuauclt" ? "Windows Update restarted it"
            : name.ToLowerInvariant() is "explorer" or "startmenuexperiencehost" or "shellhost" or "winlogon" ? "somebody turned it off or restarted it" : $"it was turned off or restarted through {name}";
    }
}
