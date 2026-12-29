using System.ComponentModel;
using System.Diagnostics;
using System.Text;
using System.Text.RegularExpressions;

namespace Windfall.Core.Assistants;

/// <summary>Runs a command that the user has said yes to, and tells what it answered.</summary>
internal static partial class CommandRun
{
    private static readonly TimeSpan Longest = TimeSpan.FromSeconds(60);

    // What a small model can take in without losing sight of what it was asked.
    private const int MostTold = 3000;

    // powershell -NoProfile -Command "…", written for another window than the one it is run in. Its quotation marks mean something else there, and it comes to nothing.
    [GeneratedRegex(@"^powershell(?:\.exe)?(?:\s+-(?:NoProfile|NoLogo|NonInteractive|(?:ExecutionPolicy|ep)\s+\w+))*\s+-(?:Command|c)\s+(?:""(?<in>.*)""|(?<in>[^""'].*))$", RegexOptions.IgnoreCase | RegexOptions.Singleline | RegexOptions.CultureInvariant)]
    private static partial Regex Wrapped();

    /// <summary>What is really to be run, and so what the user is to be shown.</summary>
    public static string Plain(string command) => Wrapped().Match(command.Trim()) is { Success: true } match ? match.Groups["in"].Value.Replace("\\\"", "\"", StringComparison.Ordinal).Trim() : command.Trim();

    public static async Task<string> RunAsync(string command, string folder, CancellationToken ct)
    {
        // By its full path: anybody can have put a program of the same name in the folder it is started from.
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "WindowsPowerShell", "v1.0", "powershell.exe"))
        {
            WorkingDirectory = folder, UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
        };
        foreach (var part in new[] { "-NoLogo", "-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-Command", $"[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ProgressPreference = 'SilentlyContinue'\n{command}" }) start.ArgumentList.Add(part);

        using var process = new Process { StartInfo = start };
        try { process.Start(); }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException) { return $"It could not be started: {ex.Message}"; }
        // Nobody is there to answer what it might ask.
        process.StandardInput.Close();
        var (said, wrong) = (new StringBuilder(), new StringBuilder());
        var heard = Task.WhenAll(ListenAsync(process.StandardOutput, said), ListenAsync(process.StandardError, wrong));

        using var patience = CancellationTokenSource.CreateLinkedTokenSource(ct);
        patience.CancelAfter(Longest);
        try { await process.WaitForExitAsync(patience.Token); }
        catch (OperationCanceledException)
        {
            try
            {
                process.Kill(entireProcessTree: true);
                // Until it is really gone it holds on to its folder and its files.
                await process.WaitForExitAsync(CancellationToken.None).WaitAsync(TimeSpan.FromSeconds(3), CancellationToken.None);
            }
            catch (Exception ex) when (ex is InvalidOperationException or Win32Exception or AggregateException or TimeoutException) { /* It has just ended, or does so by and by. */ }
            ct.ThrowIfCancellationRequested();
            return $"It was not done after {Longest.TotalSeconds:0} seconds, and was stopped. {Told(said)}".Trim();
        }
        // A program that it has opened goes on holding the other end, and would be waited for until it is closed.
        await Task.WhenAny(heard, Task.Delay(500, ct));
        return (process.ExitCode, Told(wrong)) switch
        {
            (0, "") => Told(said) is { Length: > 0 } all ? all : "Done. It had nothing to say.",
            (_, var why) => $"It went wrong, at least in part: {(why.Length > 0 ? why : $"it ended with {process.ExitCode}")}\n{Told(said)}".Trim()
        };
    }

    private static async Task ListenAsync(StreamReader from, StringBuilder into)
    {
        var some = new char[2048];
        try
        {
            while (await from.ReadAsync(some) is > 0 and var many)
                lock (into) if (into.Length < MostTold * 2) into.Append(some, 0, many);
        }
        catch (Exception ex) when (ex is IOException or ObjectDisposedException) { /* It has ended. */ }
    }

    private static string Told(StringBuilder words)
    {
        lock (words)
        {
            var all = words.ToString().Trim();
            return all.Length <= MostTold ? all : all[..MostTold] + "\n(There is more, which is left out here.)";
        }
    }
}
