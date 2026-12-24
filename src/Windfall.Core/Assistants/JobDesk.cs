using System.Text.Json;
using System.Text.Json.Serialization;

namespace Windfall.Core.Assistants;

public enum JobState { Working, Done, Stopped, Failed, Interrupted }

/// <summary>A piece of work that takes its time, such as a film, a report or a program.</summary>
/// <param name="Goal">What the user wants, as the one that talks with them understood it.</param>
/// <param name="Folder">Its own folder, where everything that belongs to it ends up.</param>
/// <param name="Latest">What it said last about how it goes.</param>
/// <param name="Answer">What it said when it had finished, or why it could not.</param>
/// <param name="Said">What the user has said about it, word for word. Only that is a request.</param>
public sealed record Job(string Title, string Goal, string Folder, DateTimeOffset Begun, JobState State = JobState.Working, string Latest = "", string Answer = "", DateTimeOffset? Ended = null,
    IReadOnlyList<string>? Said = null)
{
    [JsonIgnore]
    public bool IsWorking => State == JobState.Working;
}

/// <summary>
/// Work in the background, done by an assistant of its own: the strongest one there is, with every tool it has and a folder to work in. The one that talks with the
/// user hands the work over and stays free. One job at a time. What it has done is in its folder, so that it can go on after a restart, whichever assistant it is.
/// </summary>
public sealed class JobDesk : IAsyncDisposable, IDisposable
{
    private static readonly JsonSerializerOptions Plain = new(JsonSerializerDefaults.Web) { WriteIndented = true };

    private readonly string _toolsFile, _root, _memo;
    private readonly Func<AssistantChoice> _choice;
    private readonly Func<AssistantChoice, Assistant?> _find;
    private readonly Func<Assistant, string, AssistantClient.Line>? _start;
    private readonly TimeSpan _pause, _longest;
    private readonly Lock _gate = new();
    private readonly Timer _rest, _soonOver;
    private Job? _job;
    private AssistantClient? _client;
    private CancellationTokenSource? _going;
    private long _over;
    private bool _disposed;

    /// <param name="root">The folder that gets a folder for each job.</param>
    /// <param name="memo">The file that remembers the job when Windfall is closed.</param>
    /// <param name="pause">How long to wait before going on after something has gone wrong on the way, such as a lost connection.</param>
    /// <param name="longest">How long it may go on without a word from the user. It uses their plan, and one that has lost its way would do so for ever.</param>
    public JobDesk(string toolsFile, string root, string memo, Func<AssistantChoice> choice, Func<AssistantChoice, Assistant?>? find = null,
        Func<Assistant, string, AssistantClient.Line>? start = null, TimeSpan? pause = null, TimeSpan? longest = null)
    {
        (_toolsFile, _root, _memo, _choice, _start, _pause, _longest) = (toolsFile, root, memo, choice, start, pause ?? TimeSpan.FromSeconds(20), longest ?? TimeSpan.FromHours(4));
        _find = find ?? (c => AssistantCatalog.Choose(c.Id, c.Command));
        _rest = new Timer(_ => LetGo());
        _soonOver = new Timer(_ => _ = SayThatItIsSoonOverAsync());
        _job = Remembered();
    }

    /// <summary>Asked before it does something its own judge will not let through.</summary>
    public Func<string, OutsideStep, CancellationToken, Task<bool>>? MayDo { get; init; }

    public Func<bool>? MayJudge { get; init; }

    /// <summary>It has said how it goes.</summary>
    public Action<Job>? Remarked { get; init; }

    /// <summary>It has finished, or could not go on. Not told when the user stopped it.</summary>
    public Action<Job>? Ended { get; init; }

    /// <summary>The latest one, also when it has ended.</summary>
    public Job? Latest { get { lock (_gate) return _job; } }

    public bool IsWorking { get { lock (_gate) return _going is not null; } }

    /// <summary>One that was going on when Windfall was closed, and does not any more.</summary>
    public Job? Interrupted { get { lock (_gate) return _job is { State: JobState.Interrupted } ? _job : null; } }

    /// <summary>Goes off when the job is stopped. When there is none, it has.</summary>
    public CancellationToken Stopping { get { lock (_gate) return _going?.Token ?? new CancellationToken(canceled: true); } }

    /// <param name="goal">What it is about, as the one that talks with the user has understood it. Something it has read can have put words in its mouth.</param>
    /// <param name="said">What the user has said, word for word.</param>
    /// <returns>Why it was not begun, or null.</returns>
    public string? Begin(string title, string goal, IReadOnlyList<string> said)
    {
        if (string.IsNullOrWhiteSpace(title) || string.IsNullOrWhiteSpace(goal)) return "Give a title and the goal.";
        lock (_gate)
        {
            if (_disposed) return "Windfall is closing.";
            if (_going is not null) return $"\"{_job!.Title}\" is still being worked on, and there is one job at a time. Tell it something with tell, stop it with stop, or do this one afterwards. Ask the person which.";
            Forget();
            string folder;
            try { folder = NewFolder(title); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return $"Its folder could not be made: {ex.Message}"; }
            var job = new Job(Short(title), goal.Trim(), folder, DateTimeOffset.Now, Said: said);
            Go(job, AssistantPrompt.Work(job));
        }
        return null;
    }

    /// <summary>Something the user says about the job, while it goes on or after it has finished.</summary>
    /// <param name="text">What it is, as the one that talks with the user has understood it.</param>
    /// <param name="said">What the user has said, word for word.</param>
    /// <returns>Why it was not told, or null.</returns>
    public async Task<string?> TellAsync(string text, IReadOnlyList<string> said)
    {
        if (string.IsNullOrWhiteSpace(text)) return "Say what it should be told.";
        text = text.Trim();
        // It can be on its way there, between two tries, or finish in this very moment. So it is looked at anew each time.
        for (var i = 0; i < 40; i++)
        {
            AssistantClient? client;
            CancellationToken going;
            lock (_gate)
            {
                if (_job is null) return "There is no job. Begin one with start.";
                if (_going is null)
                {
                    if (_disposed) return "Windfall is closing.";
                    // Its own words of how far it came are still in the conversation when that is open. In a new one they are in the folder.
                    var more = _client is not null ? AssistantPrompt.WorkMore(text, said) : AssistantPrompt.WorkAgain(_job, text, said);
                    Go(_job with { State = JobState.Working, Ended = null, Answer = "", Said = [.. _job.Said ?? [], .. said] }, more);
                    return null;
                }
                (client, going) = (_client, _going.Token);
            }
            var can = client?.CanBeTold(going);
            if (can == false) return "It cannot be told anything while it works. Wait until it has finished, or stop it and begin again.";
            if (can == true && await client!.TellAsync(AssistantPrompt.WorkMeanwhile(text, said), going))
            {
                lock (_gate)
                {
                    if (_job is { } job) Keep(job with { Said = [.. job.Said ?? [], .. said] });
                    // Somebody follows it and wants more of it.
                    if (!_disposed && _going is { } on && on.Token == going) Wind(on);
                }
                return null;
            }
            await Task.Delay(250, CancellationToken.None);
        }
        return "It cannot be reached just now. Try again in a moment.";
    }

    /// <summary>Goes on with one that was interrupted, or that something went wrong with.</summary>
    public bool GoOn()
    {
        lock (_gate)
        {
            if (_disposed || _going is not null || _job is null) return false;
            Go(_job with { State = JobState.Working, Ended = null, Answer = "" }, AssistantPrompt.WorkAgain(_job));
            return true;
        }
    }

    /// <summary>Stops it for good. What it has done stays in its folder.</summary>
    public bool Stop()
    {
        CancellationTokenSource? going;
        lock (_gate)
        {
            if (_job is not { IsWorking: true } job) return false;
            // It is over now, however long the assistant takes to notice.
            (going, _going) = (_going, null);
            Keep(job with { State = JobState.Stopped, Ended = DateTimeOffset.Now });
        }
        going?.Cancel();
        // What it had begun, such as a command that takes an hour, ends with it.
        lock (_gate) if (_going is null) Forget();
        return true;
    }

    // Called with the gate held.
    private void Go(Job job, string request)
    {
        var going = _going = new CancellationTokenSource();
        Wind(going);
        _rest.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        Keep(job);
        _ = Task.Run(() => WorkAsync(job, request, going));
    }

    /// <summary>The clock for the longest time starts from here. Called with the gate held.</summary>
    private void Wind(CancellationTokenSource going)
    {
        going.CancelAfter(_longest);
        _over = Awake.Ms + (long)_longest.TotalMilliseconds;
        _soonOver.Change(_longest - Closing, Timeout.InfiniteTimeSpan);
    }

    // Long enough to put together a version that can be used, such as a film that has to be rendered.
    private TimeSpan Closing => _longest / 12;

    // By the same clock as the timers, which stand still while the computer sleeps.
    private TimeSpan Left => TimeSpan.FromMilliseconds(_over - Awake.Ms);

    /// <summary>One that is cut off in the middle of a step leaves half a film. One that knows leaves the best it has.</summary>
    private async Task SayThatItIsSoonOverAsync()
    {
        try
        {
            for (var tries = 0; tries < 5; tries++)
            {
                AssistantClient? client;
                CancellationToken going;
                TimeSpan left;
                lock (_gate)
                {
                    left = Left;
                    // It has ended, or the user has said something meanwhile and it has all of its time again.
                    if (_disposed || _going is null || left > Closing * 1.5) return;
                    (client, going) = (_client, _going.Token);
                }
                if (client is not null && await client.TellAsync(AssistantPrompt.WorkSoonOver(left), going)) return;
                await Task.Delay(Closing / 15, going);
            }
        }
        catch (Exception ex) when (ex is OperationCanceledException or ObjectDisposedException) { /* Then it is over already. */ }
    }

    private async Task WorkAsync(Job job, string request, CancellationTokenSource going)
    {
        JobState state;
        string answer;
        for (var tries = 0; ; tries++)
        {
            var begun = Environment.TickCount64;
            try
            {
                var client = Client(job, going);
                var reply = await client.AskAsync(new AssistantRequest(request, AssistantPrompt.WorkRules, Thought.Thorough), going.Token);
                (state, answer) = (JobState.Done, reply.Text);
                break;
            }
            catch (OperationCanceledException) { (state, answer) = TooLong; break; }
            catch (AssistantProblem ex)
            {
                (state, answer) = (JobState.Failed, ex.Message);
                if (going.IsCancellationRequested) { (state, answer) = TooLong; break; }
                // A lost connection in the middle of an hour's work is no reason to give it up. One that fails at once, or again and again, does so for a reason.
                var got = TimeSpan.FromMilliseconds(Environment.TickCount64 - begun);
                if (ex.SignInTo is not null || ex.NothingInstalled || ex.ChosenIsGone || tries >= 5 || (tries == 0 && got < _pause)) break;
                request = AssistantPrompt.WorkAgain(Latest ?? job);
                // Ten minutes in all: a router that starts again, or a train in a tunnel.
                try { await Task.Delay(_pause * (1 << tries), going.Token); }
                catch (OperationCanceledException) { (state, answer) = TooLong; break; }
                // The one that was told is gone.
                lock (_gate) if (Left <= Closing) request += "\n\n" + AssistantPrompt.WorkSoonOver(Left);
            }
            catch (ObjectDisposedException) { return; }
        }
        // Or the clock for the longest time would go on for hours.
        going.CancelAfter(Timeout.InfiniteTimeSpan);
        lock (_gate) if (_going == going && !_disposed) _soonOver.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);

        Job ended;
        lock (_gate)
        {
            if (_going != going) return;
            _going = null;
            // Windfall is closing: then it goes on the next time.
            if (_disposed) return;
            Keep(ended = _job! with { State = state, Answer = answer, Ended = DateTimeOffset.Now });
            // A conversation that something went wrong with is not to be gone on with. The folder tells the next one.
            if (state == JobState.Done) _rest.Change(TimeSpan.FromMinutes(30), Timeout.InfiniteTimeSpan);
            else Forget();
        }
        Ended?.Invoke(ended);
    }

    private (JobState, string) TooLong => (JobState.Failed, $"It had been going on for {_longest.TotalHours:F0} hours, and was stopped so that it does not use up your plan. What was done so far is kept: tell it to go on, and it does.");

    private AssistantClient Client(Job job, CancellationTokenSource going)
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            if (_client is { } there) return there;
        }
        var choice = _choice();
        var assistant = _find(choice) ?? throw AssistantDesk.Missing(choice);
        // A command of its own can take an hour without a word, such as a film that is put together.
        var client = new AssistantClient(assistant, _toolsFile, job.Folder, choice.Model, int.MaxValue, _start, TimeSpan.FromMinutes(75), AssistantRole.Work)
        {
            MayDo = async (step, ct) => MayDo is { } ask && await ask(assistant.Name, step, ct), MayJudge = MayJudge
        };
        client.Remarked += text => { if (Note(client, text) is { } now) Remarked?.Invoke(now); };
        client.Doing += what => { if (Latest is { Latest.Length: 0 }) Note(client, what); };
        lock (_gate)
        {
            // It can have been stopped while this was on its way.
            if (_going == going && !_disposed) return _client = client;
        }
        client.Dispose();
        going.Token.ThrowIfCancellationRequested();
        throw new ObjectDisposedException(nameof(JobDesk));
    }

    /// <returns>How the job stands now, or null when it is another one's by now.</returns>
    private Job? Note(AssistantClient from, string text)
    {
        lock (_gate)
        {
            if (_going is null || _client != from || _job is not { } job) return null;
            Keep(job with { Latest = text.Trim() });
            return _job;
        }
    }

    // Called with the gate held.
    private void Keep(Job job)
    {
        _job = job;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(_memo)!);
            // All of it or nothing, also when the power goes in the middle.
            File.WriteAllText(_memo + ".new", JsonSerializer.Serialize(job, Plain));
            File.Move(_memo + ".new", _memo, overwrite: true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Then it cannot go on after a restart, and all else is as it should be. */ }
    }

    private Job? Remembered()
    {
        try
        {
            return !File.Exists(_memo) || JsonSerializer.Deserialize<Job>(File.ReadAllText(_memo), Plain) is not { Title.Length: > 0, Goal.Length: > 0, Folder.Length: > 0 } job || !Directory.Exists(job.Folder) ? null
                : job.IsWorking ? job with { State = JobState.Interrupted } : job;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { return null; }
    }

    private string NewFolder(string title)
    {
        var bad = Path.GetInvalidFileNameChars();
        var name = string.Join(' ', string.Concat(Short(title).Select(c => bad.Contains(c) ? ' ' : c)).Split(' ', StringSplitOptions.RemoveEmptyEntries)).TrimEnd('.');
        if (name.Length == 0) name = "Work";
        for (var n = 1; ; n++)
        {
            var folder = Path.Combine(_root, n == 1 ? name : $"{name} {n}");
            if (Directory.Exists(folder) || File.Exists(folder)) continue;
            Directory.CreateDirectory(folder);
            return folder;
        }
    }

    private static string Short(string title) => title.Trim() is { Length: > 60 } t ? t[..60].TrimEnd() : title.Trim();

    private void LetGo()
    {
        lock (_gate) if (_going is null) Forget();
    }

    // Called with the gate held.
    private void Forget()
    {
        if (_client is { } old) _ = old.DisposeAsync().AsTask();
        _client = null;
    }

    private AssistantClient? End()
    {
        AssistantClient? client;
        CancellationTokenSource? going;
        lock (_gate) (_disposed, client, going, _client) = (true, _client, _going, null);
        _rest.Dispose();
        _soonOver.Dispose();
        going?.Cancel();
        return client;
    }

    public async ValueTask DisposeAsync() { if (End() is { } client) await client.DisposeAsync(); }

    public void Dispose() => End()?.Dispose();
}
