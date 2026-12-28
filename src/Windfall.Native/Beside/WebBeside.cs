using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Text;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Native.Beside;

/// <summary>Something was not done, for a reason the one who asked can do something about.</summary>
internal sealed class Refused(string why) : Exception(why);

/// <summary>
/// Takes care of web pages in a browser the user does not see, while they go on with what they are doing. The same rules hold there as on the screen: passwords are
/// the user's own, private pages are left alone, and what cannot be undone is asked about first.
/// </summary>
public sealed class WebBeside(RiskPolicyEngine risk, AuditLogger audit, string folder) : IAsyncDisposable
{
    private const int IdleMs = 5 * 60_000, SignInMs = 45_000;
    private const string Stopped = "Nothing done: the user has stopped Windfall. It goes on when they click Resume or ask for something new.";

    private readonly SemaphoreSlim _turn = new(1, 1);
    private OwnBrowser? _browser;
    private WebHands? _hands;
    private Process? _shown;
    private Timer? _idle;
    private long _usedAt;
    private volatile bool _isOver, _isForgetting;
    private string? _address;

    /// <summary>Asks the user, and waits for the answer.</summary>
    public Func<Question, CancellationToken, Task<bool>>? Asks { get; set; }

    /// <summary>The language the user last spoke, as a two-letter code, so questions appear in that language.</summary>
    public Func<string>? QuestionLanguage { get; set; }

    public Func<bool>? IsStopped { get; set; }

    /// <summary>The page as it looks right now, each time it has changed.</summary>
    public Action<WebView?>? Looks { get; set; }

    /// <summary>Says that the user is waited for, and that they no longer are.</summary>
    public Action<bool>? Waits { get; set; }

    /// <summary>Where files that are fetched go.</summary>
    public string Downloads { get; init; } = Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", "{374DE290-123F-4565-9164-39C4925E467B}", null) as string is { Length: > 0 } chosen
        ? Environment.ExpandEnvironmentVariables(chosen) : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");

    /// <summary>Where what Windfall makes itself lies. That can be opened here too.</summary>
    public string Made { get; init; } = WindfallPaths.JobsDir;

    /// <summary>True while the user has Windfall's own browser open to sign in.</summary>
    public bool IsShown => _shown is { } shown && !HasEnded(shown);

    public static bool IsPossible => OwnBrowser.Find() is not null;

    // Kept with what the browser itself saves, and gone with it.
    private string SitesFile => Path.Combine(folder, "windfall-sites.txt");
    private string KeptFile => Path.Combine(folder, "windfall-keeps");

    /// <summary>Whether what is done there now is for the work in the background, and not for what the user has asked for just now.</summary>
    public bool IsActingForWork { get; private set; }

    private ExecutionContext? _stepFrom;

    /// <summary>The sites the user has opened the browser for to sign in to, or null when it has not been opened.</summary>
    public IReadOnlyList<string>? SignIns
    {
        get
        {
            try { return File.Exists(SitesFile) ? [.. File.ReadAllLines(SitesFile).Where(l => l.Length > 0).Distinct()] : null; }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return []; }
        }
    }

    public async Task<WebResult> DoAsync(WebRequest request, SafetyMode mode, WindfallConfig config, CancellationToken ct)
    {
        if (!await _turn.WaitAsync(8000, ct)) return new WebResult(false, "Nothing done: something else is still being done in the background.");
        try
        {
            IsActingForWork = request.ForWork;
            _stepFrom = ExecutionContext.Capture();
            if (IsStopped?.Invoke() == true) return new WebResult(false, Stopped);
            if (mode == SafetyMode.DryRun) return new WebResult(false, AssistantPrompt.OnlyTells);

            var told = new StringBuilder();
            var (well, changed) = (true, false);
            for (var i = 0; i < request.Steps.Count && well; i++)
            {
                var step = request.Steps[i];
                try
                {
                    ct.ThrowIfCancellationRequested();
                    if (IsStopped?.Invoke() == true) throw new Refused(Stopped);
                    if (IsShown && step.Do is not ("sign_in" or "wait")) throw new Refused("The user has Windfall's own browser open, to sign in. Wait for them with {\"do\":\"wait\"}, and tell them to close its window when they are done.");
                    var what = step.Do switch
                    {
                        "sign_in" => await SignInAsync(step, mode, config, ct),
                        "wait" when IsShown => await WaitForSignInAsync(mode, config, ct),
                        _ => await (await ThereAsync(step.Do == "open" ? null : _address, mode, config, ct)).DoAsync(step, ct)
                    };
                    changed |= step.Do is "press" or "type" or "choose" or "key";
                    if (what.Length > 0) told.AppendLine($"{i + 1}. {what}");
                }
                catch (Refused ex) { well = false; told.AppendLine($"{i + 1}. NOT DONE ({step.Do}). {ex.Message}"); }
                catch (DevToolsProblem ex) { well = false; told.AppendLine($"{i + 1}. NOT CERTAIN ({step.Do}). {ex.Message} Look at the page below before you do it again."); }
                foreach (var note in _hands is { } hand ? await hand.TakeNotesAsync() : []) told.AppendLine($"   {note}");
            }

            string? picture = null;
            // It ended while it was read, and there would be nothing to tell. It is started again where it was.
            if (well && told.Length == 0 && _hands is { IsThere: false } && !IsShown && IsStopped?.Invoke() != true)
            {
                try { await ThereAsync(_address, mode, config, ct); }
                catch (Exception ex) when (ex is Refused or DevToolsProblem) { return new WebResult(false, $"The page could not be read: {ex.Message}"); }
            }
            if (_hands is { IsThere: true } hands && !IsShown && IsStopped?.Invoke() != true)
            {
                try
                {
                    told.AppendLine().Append(await hands.ReadAsync(request.Whole, ct));
                    _ = hands.ShowLastAsync();
                    if (request.Picture && !hands.IsPrivate) picture = await hands.PhotographAsync(ct);
                    _address = hands.Address ?? _address;
                }
                catch (DevToolsProblem ex)
                {
                    well = false;
                    told.AppendLine($"The page could not be read: {ex.Message}");
                    // A page that is stuck takes the next one with it.
                    if (ex.IsLate) await CloseAsync();
                }
            }
            return new WebResult(well, told.ToString().Trim(), picture, changed);
        }
        catch (Win32Exception ex) { return new WebResult(false, $"Nothing done: the browser could not be started ({ex.Message})."); }
        catch (OperationCanceledException) when (IsStopped?.Invoke() == true) { return new WebResult(false, "The user stopped Windfall before this was done. Do nothing more until they ask for something new."); }
        finally
        {
            _hands?.Rest();
            _usedAt = Environment.TickCount64;
            try { if (!_isOver) (_idle ??= new Timer(_ => _ = RestAsync())).Change(IdleMs, Timeout.Infinite); }
            catch (ObjectDisposedException) { /* Windfall is ending. */ }
            _turn.Release();
        }
    }

    /// <summary>Asks for whoever has asked for the step. A box a page puts up comes from the browser, which may have been started for somebody else.</summary>
    private Task<bool> AskForStepAsync(Question question, CancellationToken ct)
    {
        if (Asks is not { } asks) return Task.FromResult(false);
        if (_stepFrom is not { } from) return asks(question, ct);
        Task<bool>? answer = null;
        ExecutionContext.Run(from, _ => answer = asks(question, ct), null);
        return answer!;
    }

    private async Task<WebHands> ThereAsync(string? address, SafetyMode mode, WindfallConfig config, CancellationToken ct)
    {
        if (_hands is { IsThere: true } there) { there.Now = (mode, config); return there; }
        _browser?.Dispose();
        (_browser, _hands) = (null, null);

        var browser = OwnBrowser.Start(Program, MadeFolder());
        var hands = new WebHands(browser.Tools, risk, audit) { Asks = AskForStepAsync, IsStopped = () => IsStopped?.Invoke() == true, QuestionLanguage = () => QuestionLanguage?.Invoke() ?? "en", Now = (mode, config), Folders = (Path.Combine(folder, "windfall-fetched"), Downloads), Made = Made };
        hands.Looks = view => Looks?.Invoke(view);
        try { await hands.BeginAsync(ct); }
        catch (DevToolsProblem ex)
        {
            browser.Dispose();
            throw new Refused(ex.IsLate ? "Windfall's own browser takes too long to start: the computer is busy. Try once more in a moment." : "Windfall's own browser did not start. It may be open in a window already: then that window has to be closed first.");
        }
        catch { browser.Dispose(); throw; }
        (_browser, _hands) = (browser, hands);
        await KeepSignInsAsync();
        // It was closed after a while without anything to do. It goes on where it was.
        if (address is not null) await hands.GoAsync(address, ct);
        return hands;
    }

    private static string Program => OwnBrowser.Find() ?? throw new Refused("This needs Microsoft Edge or Google Chrome, and neither is on this computer.");

    private string MadeFolder() => Directory.CreateDirectory(folder).FullName;

    // ---- Signing in, which only the user does ---------------------------------------------------------------------------------------------------------------------

    private async Task<string> SignInAsync(WebStep step, SafetyMode mode, WindfallConfig config, CancellationToken ct)
    {
        if (!IsShown)
        {
            var there = _hands is { IsThere: true } hands ? await hands.WhereAsync(ct) : _address;
            // What a site puts up to sign in is good for once, so it is the page before it that is opened, and come back to.
            var address = step.Url is { Length: > 0 } given && Place(given) != Place(there) ? given : _hands?.Wanted ?? there;
            if (!Uri.TryCreate(address, UriKind.Absolute, out var uri) || uri.Scheme is not ("http" or "https")) throw new Refused("Open the page that asks for the sign-in first.");
            var question = PlainWords.AskSignIn(uri.Host, QuestionLanguage?.Invoke());
            if (Asks is null || !await Asks(question, ct)) throw new Refused("The user did not want to sign in now.");
            _address = address;
            await ShowNowAsync(address!, uri.Host.StartsWith("www.", StringComparison.Ordinal) ? uri.Host[4..] : uri.Host);
        }
        return await WaitForSignInAsync(mode, config, ct);
    }

    // What comes after it is often long, and not always repeated in full.
    private static string? Place(string? address) => address?.Split('?', '#')[0].TrimEnd('/');

    private async Task<string> WaitForSignInAsync(SafetyMode mode, WindfallConfig config, CancellationToken ct)
    {
        Waits?.Invoke(true);
        try
        {
            // Some assistants give up on a tool after a minute.
            for (var i = 0; i < SignInMs / 250 && IsShown; i++)
            {
                await Task.Delay(250, ct);
                if (IsStopped?.Invoke() == true) throw new Refused(Stopped);
            }
        }
        finally { if (!IsShown) Waits?.Invoke(false); }
        if (_isForgetting) throw new Refused("The user has just signed out of everything in the background browser.");
        if (IsShown) throw new Refused("The user still has the window open to sign in. Wait again with {\"do\":\"wait\"}.");
        await ThereAsync(_address, mode, config, ct);
        return "The user has closed the window. If the page still asks for a sign-in, they did not finish: tell them so.";
    }

    /// <summary>Opens the browser where the user can see it, to sign in to the sites it is to use.</summary>
    public async Task ShowAsync()
    {
        if (!await _turn.WaitAsync(4000)) throw new IOException("Windfall is using it right now. Try again when it is done.");
        try { if (!IsShown) await ShowNowAsync(_address); }
        catch (Refused ex) { throw new IOException(ex.Message); }
        finally { _turn.Release(); }
    }

    private async Task ShowNowAsync(string? address, string? isFor = null)
    {
        var program = Program;
        if (!File.Exists(KeptFile))
        {
            await CloseAsync();
            _browser = OwnBrowser.Start(program, MadeFolder());
            await KeepSignInsAsync();
        }
        await CloseAsync();
        _shown?.Dispose();
        _shown = OwnBrowser.Show(program, MadeFolder(), address);
        if (_shown is { } shown) _ = SeeItCloseAsync(shown);
        try { File.AppendAllLines(SitesFile, [isFor ?? ""]); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* It is only for the settings. */ }
    }

    /// <summary>Once, before the user signs in for the first time: what they do in the window is to be there when it has been closed.</summary>
    private async Task KeepSignInsAsync()
    {
        if (File.Exists(KeptFile)) return;
        try { if (await _browser!.GoOnFromLastTimeAsync()) File.WriteAllText(KeptFile, ""); }
        // The sites that let them stay signed in still do.
        catch (Exception ex) when (ex is DevToolsProblem or IOException or UnauthorizedAccessException) { }
    }

    /// <summary>Nobody may be waiting any more when the user closes it.</summary>
    private async Task SeeItCloseAsync(Process shown)
    {
        try { await shown.WaitForExitAsync(); }
        catch (Exception ex) when (ex is InvalidOperationException or Win32Exception) { /* It has been put away. */ }
        if (!IsShown) Waits?.Invoke(false);
    }

    /// <summary>Forgets every sign-in and everything else the browser has saved.</summary>
    public async Task ForgetAsync()
    {
        _isForgetting = true;
        try { await ForgetNowAsync(); }
        finally { _isForgetting = false; }
    }

    private async Task ForgetNowAsync()
    {
        // First the window, for somebody may be waiting for the user to be done with it.
        if (_shown is { } shown && IsShown)
        {
            try
            {
                shown.Refresh();
                if (shown.CloseMainWindow()) await shown.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
            }
            catch (Exception ex) when (ex is TimeoutException or InvalidOperationException or Win32Exception) { }
            // A page there may hold on to it, with a question of its own. Nothing in it is to be kept.
            try { if (IsShown) { shown.Kill(entireProcessTree: true); await shown.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(3)); } }
            catch (Exception ex) when (ex is TimeoutException or InvalidOperationException or Win32Exception or AggregateException) { }
        }
        if (IsShown) throw new IOException("Windfall's own browser is open. Close it first.");
        if (!await _turn.WaitAsync(8000)) throw new IOException("Windfall is using it right now. Try again when it is done.");
        try
        {
            if (IsShown) throw new IOException("Windfall's own browser is open. Close it first.");
            await CloseAsync();
            _address = null;
            for (var i = 0; Directory.Exists(folder); i++)
                try { Directory.Delete(folder, recursive: true); }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException && i < 20) { await Task.Delay(150); }
        }
        finally { _turn.Release(); }
    }

    private static bool HasEnded(Process process)
    {
        try { return process.HasExited; }
        catch (Exception ex) when (ex is InvalidOperationException or Win32Exception) { return true; }
    }

    /// <summary>Closes the browser when nothing has been asked of it for a while.</summary>
    private async Task RestAsync()
    {
        if (!await _turn.WaitAsync(0)) return;
        // It may have been used again just as the time was up.
        try { if (Environment.TickCount64 - _usedAt >= IdleMs - 1000) await CloseAsync(); }
        finally { _turn.Release(); }
    }

    private async Task CloseAsync()
    {
        var browser = _browser;
        if (_hands is { } hands) hands.Looks = null;
        (_browser, _hands) = (null, null);
        // There is nothing more to see.
        Looks?.Invoke(null);
        if (browser is not null) await browser.CloseAsync();
    }

    public async ValueTask DisposeAsync()
    {
        _isOver = true;
        _idle?.Dispose();
        await CloseAsync();
        _shown?.Dispose();
    }
}
