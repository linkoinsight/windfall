using System.Diagnostics;
using System.IO.Compression;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using Windfall.Core.Safety;

namespace Windfall.Core.Assistants;

/// <summary>An assistant many already have an account for, and what it takes to have it on the computer.</summary>
/// <param name="Name">What people know it as.</param>
/// <param name="Program">What the program is called.</param>
/// <param name="Maker">Who makes it. It is fetched from them, on their terms, and they are the ones it signs in to.</param>
/// <param name="Package">What Windows calls it when it fetches programs (winget).</param>
/// <param name="SignIn">What it is told to sign somebody in. Nothing, for one that does so when it is opened.</param>
/// <param name="IsSignedIn">What it is asked to find out whether somebody is: it ends with 0 then, and with 1 when nobody is. Null for one that does not tell.</param>
public sealed record Connectable(string Id, string Name, string Program, string Maker, string Package, string Command, string[] SignIn, string[]? IsSignedIn = null);

/// <summary>
/// Gets what is missing on the computer for an assistant to work with Windfall: its own program, fetched by Windows from those who make it, and Node for those that
/// are spoken to through an adapter. Signing in is between the user and the assistant, in its own window. Windfall never sees any of it.
/// </summary>
public sealed class Connector(Func<string, string?>? find = null, Func<string, IReadOnlyList<string>, CancellationToken, Task<(int Code, string Said)>>? run = null,
    Func<IProgress<double>, CancellationToken, Task>? fetchNode = null, Func<string, IReadOnlyList<string>, CancellationToken, Task>? show = null, string? adapters = null, Func<string, Ollama>? ollama = null)
{
    // The names were read with "winget show" on 25 December 2026. Each is published by the maker.
    public static readonly IReadOnlyList<Connectable> All =
    [
        new("claude", "Claude Code", "Claude Code", "Anthropic", "Anthropic.ClaudeCode", "claude", ["auth", "login"], ["auth", "status"]),
        new("codex", "ChatGPT (Codex)", "Codex", "OpenAI", "OpenAI.Codex", "codex", ["login"], ["login", "status"]),
        new("antigravity", "Gemini (Antigravity)", "Antigravity", "Google", "Google.AntigravityCLI", "agy", []),
        new("copilot", "GitHub Copilot", "GitHub Copilot", "GitHub", "GitHub.Copilot", "copilot", ["login"]),
        // Nobody signs in to it: the model is on the computer.
        // How much there is to fetch is said before it is chosen, and nobody has to be asked once more.
        new("ollama", $"a free AI on this PC (Ollama, {Ollama.ToBeginWith(Ollama.MemoryOfCard()).Size + (AssistantCatalog.Find("ollama") is null ? 1.5 : 0):0} GB{(Ollama.IsSlowOn(Ollama.MemoryOfCard()) ? ", slow here" : "")})", "Ollama", "Ollama", "Ollama.Ollama", "ollama", [])
    ];

    private readonly SemaphoreSlim _oneAtATime = new(1, 1);
    private readonly Func<string, string?> _find = find ?? AssistantCatalog.Find;
    private readonly Func<string, IReadOnlyList<string>, CancellationToken, Task<(int Code, string Said)>> _run = run ?? RunAsync;
    private readonly Func<IProgress<double>, CancellationToken, Task> _fetchNode = fetchNode ?? OwnNode.FetchAsync;
    private readonly Func<string, IReadOnlyList<string>, CancellationToken, Task> _show = show ?? ShowAsync;
    private readonly string _adapters = adapters ?? WindfallPaths.AdaptersDir;

    /// <summary>Those that could be connected besides the ones that already are.</summary>
    public static IReadOnlyList<Connectable> Besides(IEnumerable<Assistant> installed) => [.. All.Where(c => installed.All(a => a.Id != c.Id))];

    /// <summary>Gets what is not there yet.</summary>
    /// <param name="tell">What is going on, in words for the user.</param>
    /// <exception cref="AssistantProblem">It could not be had.</exception>
    public async Task GetAsync(Connectable what, Action<string> tell, CancellationToken ct)
    {
        if (_find(what.Command) is null)
        {
            if (_find("winget") is not { } winget) throw new AssistantProblem($"Windows cannot fetch {what.Program} here. Install it from {what.Maker}, and choose it again.");
            tell($"Getting {what.Program} from {what.Maker}. This can take a few minutes…");
            var (_, said) = await _run(winget, ["install", "--id", what.Package, "--exact", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"], ct);
            // Whether it is there now is what counts. Winget has a number of its own for "it was there already".
            if (_find(what.Command) is null) throw new AssistantProblem($"Windows could not fetch {what.Program}. {LastLine(said)}".Trim());
        }
        if (what.Id == "ollama") await GetModelAsync(tell, ct);
        if (AssistantCatalog.Adapter(what.Id) is not { } adapter) return;
        if (_find("npx") is null)
        {
            tell($"Getting what Windfall needs to talk to {what.Program}…");
            try { await _fetchNode(new Telling(share => tell($"Getting what Windfall needs to talk to {what.Program}, {share:P0}…")), ct); }
            catch (Exception ex) when (ex is IOException or HttpRequestException or InvalidDataException or UnauthorizedAccessException) { throw new AssistantProblem($"Something Windfall needs could not be fetched. {(ex is HttpRequestException ? "Check the internet connection." : ex.Message)}", inner: ex); }
        }
        tell($"Getting {what.Program} ready…");
        if (!await GetAdapterAsync(what, adapter, ct)) throw new AssistantProblem($"What Windfall needs to talk to {what.Program} could not be fetched. Check the internet connection.");
    }

    private async Task GetModelAsync(Action<string> tell, CancellationToken ct)
    {
        using var its = (ollama ?? (program => new Ollama(program)))(_find("ollama")!);
        try
        {
            tell("Starting Ollama…");
            if ((await its.ModelsAsync(ct)).Count > 0) return;
            var (model, size) = Ollama.ToBeginWith(Ollama.MemoryOfCard());
            var isSlow = Ollama.IsSlowOn(Ollama.MemoryOfCard()) ? " It will be slow on this PC, which has no strong graphics card." : "";
            var told = -1;
            tell($"Getting an AI of {size:0.#} GB…{isSlow}");
            await its.FetchAsync(model, here => { if ((int)Math.Min(99, here * 100 / size) is var now && now != told) tell($"Getting an AI of {size:0.#} GB, {(told = now) / 100d:P0}…{isSlow}"); }, ct);
        }
        catch (AcpException ex) { throw new AssistantProblem(ex.Message, inner: ex); }
    }

    /// <summary>Fetched when there is time for it, or the first request would have to wait for it.</summary>
    /// <returns>Whether it is here now.</returns>
    private async Task<bool> GetAdapterAsync(Connectable what, string adapter, CancellationToken ct)
    {
        // Two at the same time would write into the same folder: one begun when Windfall started, and one the user asks for.
        await _oneAtATime.WaitAsync(ct);
        try
        {
            if (_find("npx") is not { } npx) return false;
            var program = _find(what.Command);
            var leaveOut = AssistantCatalog.IsUsedByAdapter(what.Id, program);
            // Npm lies beside it most of the time, and runs the same Node.
            if (!AssistantCatalog.BringsItsOwn(what.Id, program)
                && await AdapterAtHand.FetchAsync(_adapters, adapter, leaveOut, async arguments => (await _run(Path.Combine(Path.GetDirectoryName(npx)!, "npm.cmd"), arguments, ct)).Code)) return true;
            return (await _run(npx, ["-y", .. leaveOut ? ["--omit=optional"] : Array.Empty<string>(), $"--package={adapter}", "-c", "node --version"], ct)).Code == 0;
        }
        finally { _oneAtATime.Release(); }
    }

    /// <summary>Whether somebody is signed in to it, or null when it does not tell.</summary>
    public async Task<bool?> IsSignedInAsync(Connectable what, CancellationToken ct) =>
        what.IsSignedIn is { } ask && _find(what.Command) is { } program && (await _run(program, ask, ct)).Code is var code and (0 or 1) ? code == 0 : null;

    /// <summary>Opens the assistant's own window to sign in, and waits until it is closed.</summary>
    public Task SignInAsync(Connectable what, CancellationToken ct) => _find(what.Command) is { } program ? _show(program, what.SignIn, ct) : Task.CompletedTask;

    /// <summary>Sees to it that an assistant that is used already is started without a detour, also after its adapter has come in a new version.</summary>
    public async Task KeepAtHandAsync(string id, CancellationToken ct)
    {
        if (All.FirstOrDefault(c => c.Id == id) is not { } what || AssistantCatalog.Adapter(id) is not { } adapter || AssistantCatalog.BringsItsOwn(id, _find(what.Command))) return;
        try { await GetAdapterAsync(what, adapter, ct); }
        catch (OperationCanceledException) { /* Tried again the next time. */ }
    }

    /// <summary>Somebody can have an assistant that lacks nothing but Node. That is no reason to ask them for anything.</summary>
    /// <param name="chosen">The one they have chosen, or null when it can be any.</param>
    public async Task CompleteAsync(string? chosen, CancellationToken ct)
    {
        if (_find("npx") is not null
            || All.FirstOrDefault(c => (string.IsNullOrEmpty(chosen) || c.Id == chosen) && AssistantCatalog.Adapter(c.Id) is not null && _find(c.Command) is not null) is not { } waiting) return;
        try
        {
            await _fetchNode(new Telling(_ => { }), ct);
            await GetAdapterAsync(waiting, AssistantCatalog.Adapter(waiting.Id)!, ct);
        }
        catch (Exception ex) when (ex is IOException or HttpRequestException or InvalidDataException or UnauthorizedAccessException or OperationCanceledException) { /* Tried again the next time, or when it is connected. */ }
    }

    // Programs for a console draw over what they have written, and write it in colours.
    private static string LastLine(string said) =>
        Regex.Replace(said, @"\x1B\[[0-9;?]*[ -/]*[@-~]", "").Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).LastOrDefault(l => l.Any(char.IsLetter)) is { } line ? line.EndsWith('.') ? line : line + "." : "";

    // Told at once. Progress<T> tells later, which can be after something else has been told.
    private sealed class Telling(Action<double> tell) : IProgress<double>
    {
        public void Report(double value) => tell(value);
    }

    private static async Task<(int Code, string Said)> RunAsync(string file, IReadOnlyList<string> arguments, CancellationToken ct)
    {
        var start = new ProcessStartInfo(file)
        {
            // Not wherever Windfall was started from: npm reads the settings of the project it is in.
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = WindfallPaths.WorkDir,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = System.Text.Encoding.UTF8
        };
        foreach (var argument in arguments) start.ArgumentList.Add(argument);
        AssistantCatalog.LetFindItsOwn(start);
        try
        {
            Directory.CreateDirectory(WindfallPaths.WorkDir);
            using var process = Process.Start(start) ?? throw new IOException("Windows did not start it.");
            process.StandardInput.Close();
            var said = process.StandardOutput.ReadToEndAsync(ct);
            var wrong = process.StandardError.ReadToEndAsync(ct);
            try { await process.WaitForExitAsync(ct); }
            catch (OperationCanceledException)
            {
                try { process.Kill(entireProcessTree: true); } catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception or AggregateException) { /* It ended by itself just now. */ }
                throw;
            }
            var all = await said;
            return (process.ExitCode, all.Trim().Length > 0 ? all : await wrong);
        }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or IOException or UnauthorizedAccessException) { return (-1, ex.Message); }
    }

    /// <summary>In a window of its own, as if the user had opened it.</summary>
    private static async Task ShowAsync(string file, IReadOnlyList<string> arguments, CancellationToken ct)
    {
        var start = new ProcessStartInfo(file) { UseShellExecute = true, WorkingDirectory = WindfallPaths.WorkDir };
        foreach (var argument in arguments) start.ArgumentList.Add(argument);
        try
        {
            Directory.CreateDirectory(WindfallPaths.WorkDir);
            using var process = Process.Start(start);
            if (process is not null) await process.WaitForExitAsync(ct);
        }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or IOException or UnauthorizedAccessException) { throw new AssistantProblem(ex.Message, inner: ex); }
    }
}

/// <summary>Node, for those who have none: the adapters are written for it. Lies in Windfall's own folder, and nothing else on the computer knows of it.</summary>
internal static class OwnNode
{
    private const string Name = "node-v26.15.1-win-x64";
    // From SHASUMS256.txt beside it.
    private const string Sha256 = "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e";
    private static readonly SemaphoreSlim Fetching = new(1, 1);

    /// <summary>Where it is, or would be.</summary>
    public static string Folder => Path.Combine(WindfallPaths.NodeDir, Name);

    public static Task FetchAsync(IProgress<double> progress, CancellationToken ct) =>
        FetchAsync($"https://nodejs.org/dist/{Name.Split('-')[1]}/{Name}.zip", Sha256, Folder, progress, ct);

    /// <param name="folder">What the archive holds is one folder of this name.</param>
    internal static async Task FetchAsync(string address, string sha256, string folder, IProgress<double> progress, CancellationToken ct, HttpMessageHandler? handler = null)
    {
        await Fetching.WaitAsync(ct);
        try
        {
            if (File.Exists(Path.Combine(folder, "npx.cmd"))) return;
            var above = Path.GetDirectoryName(folder)!;
            Directory.CreateDirectory(above);
            string archive = folder + ".zip", coming = folder + ".new";
            try
            {
                await DownloadAsync(address, archive, progress, ct, handler);
                await using (var file = File.OpenRead(archive))
                    if (Convert.ToHexStringLower(await SHA256.HashDataAsync(file, ct)) != sha256) throw new InvalidDataException("It did not arrive intact.");
                if (Directory.Exists(coming)) Directory.Delete(coming, recursive: true);
                await Task.Run(() => ZipFile.ExtractToDirectory(archive, coming), ct);
                // All of it or nothing: half of it would be taken for the whole.
                if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
                Directory.Move(Path.Combine(coming, Path.GetFileName(folder)), folder);
            }
            finally
            {
                try
                {
                    File.Delete(archive);
                    if (Directory.Exists(coming)) Directory.Delete(coming, recursive: true);
                }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Written over the next time. */ }
            }
        }
        finally { Fetching.Release(); }
    }

    private static async Task DownloadAsync(string address, string file, IProgress<double> progress, CancellationToken ct, HttpMessageHandler? handler)
    {
        using var http = handler is null ? new HttpClient() : new HttpClient(handler);
        http.Timeout = Timeout.InfiniteTimeSpan;
        http.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("Windfall", "1.0"));
        // A connection that has gone quiet counts as lost.
        using var quiet = CancellationTokenSource.CreateLinkedTokenSource(ct);
        var patience = TimeSpan.FromSeconds(30);
        quiet.CancelAfter(patience);
        try
        {
            using var response = await http.GetAsync(address, HttpCompletionOption.ResponseHeadersRead, quiet.Token);
            response.EnsureSuccessStatusCode();
            var size = response.Content.Headers.ContentLength ?? 0;
            await using var from = await response.Content.ReadAsStreamAsync(quiet.Token);
            await using var to = File.Create(file);
            var buffer = new byte[1 << 18];
            long have = 0;
            var told = -1;
            while (true)
            {
                quiet.CancelAfter(patience);
                var n = await from.ReadAsync(buffer, quiet.Token);
                if (n == 0) break;
                await to.WriteAsync(buffer.AsMemory(0, n), ct);
                have += n;
                if (size > 0 && (int)(have * 100 / size) is var now && now != told) progress.Report((told = now) / 100.0);
            }
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested) { throw new IOException("The connection has gone quiet."); }
    }
}
