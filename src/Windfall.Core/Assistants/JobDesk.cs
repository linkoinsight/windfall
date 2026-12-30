using System.Text.Json;
using System.Text.Json.Serialization;
using Windfall.Core.Safety;

namespace Windfall.Core.Assistants;

// They are kept as numbers, so a new one comes last.
public enum JobState { Working, Done, Stopped, Failed, Interrupted, Waiting }

/// <summary>A piece of work that takes its time, such as a film, a report or a program.</summary>
/// <param name="Goal">What the user wants, as the one that talks with them understood it.</param>
/// <param name="Folder">Its own folder, where everything that belongs to it ends up. One that waits for its turn has none yet.</param>
/// <param name="Latest">What it said last about how it goes.</param>
/// <param name="Answer">What it said when it had finished, or why it could not.</param>
/// <param name="Said">What the user has said about it, word for word. Only that is a request.</param>
/// <param name="QueuedAt">When it was put in line, for one that waits. What it waited while nothing could be begun is not counted.</param>
/// <param name="SignInTo">The assistant somebody had to sign in to before it could go on, by its id. It stands until it is known that somebody has, also when it is tried again before that.</param>
/// <param name="Id">The same from when it is asked for until it is over, whatever is said about it meanwhile. So it is known again after a restart, and not done twice.</param>
public sealed record Job(string Title, string Goal, string Folder, DateTimeOffset Begun, JobState State = JobState.Working, string Latest = "", string Answer = "", DateTimeOffset? Ended = null,
    IReadOnlyList<string>? Said = null, DateTimeOffset? QueuedAt = null, string? SignInTo = null, string? Id = null)
{
    /// <summary>It has waited for so long that they may have forgotten it, and is not begun without them.</summary>
    public bool IsOld(DateTimeOffset now) => now - QueuedAt > TimeSpan.FromHours(24);

    [JsonIgnore]
    public bool IsWorking => State == JobState.Working;

    /// <summary>What has been made, when there is one thing of it in the folder that can be opened and looked at.</summary>
    [JsonIgnore]
    public string? Made
    {
        get
        {
            if (Folder.Length == 0) return null;
            try { return Directory.EnumerateFiles(Folder).Where(f => !Path.GetFileName(f).Equals("NOTES.md", StringComparison.OrdinalIgnoreCase)).Take(2).ToArray() is [var one] && RiskPolicyEngine.IsToLookAt(one) ? one : null; }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return null; }
        }
    }
}

/// <summary>What a stop has ended, so that it can be undone.</summary>
/// <param name="Job">The one that was being worked on, or null.</param>
/// <param name="Waiting">Those that waited for their turn.</param>
public sealed record StoppedWork(Job? Job, IReadOnlyList<Job> Waiting)
{
    /// <summary>Whoever presses stop a few times in a hurry has stopped all of it, however it fell between the presses.</summary>
    public StoppedWork And(StoppedWork more) => new(more.Job ?? Job, [.. Waiting, .. more.Waiting]);
}

/// <summary>
/// Work in the background, done by an assistant of its own: the strongest one there is, with every tool it has and a folder to work in. The one that talks with the
/// user hands the work over and stays free. One job at a time, and what is asked for meanwhile waits in line. What it has done is in its folder, so that it can go on after a restart, whichever assistant it is.
/// </summary>
public sealed class JobDesk : IAsyncDisposable, IDisposable
{
    private static readonly JsonSerializerOptions Plain = new(JsonSerializerDefaults.Web) { WriteIndented = true };

    /// <summary>How much of a limit of the user's plan may be used when a job goes on, in percent. The rest is theirs.</summary>
    public const double Share = 80;

    // A limit that begins anew within this time is waited for.
    private static readonly TimeSpan WorthWaiting = TimeSpan.FromHours(6);

    /// <summary>How many can wait for their turn.</summary>
    public const int MostWaiting = 5;

    private readonly string _toolsFile, _root, _memo, _lineMemo;
    private readonly Func<AssistantChoice> _choice;
    private readonly Func<AssistantChoice, Assistant?> _find;
    private readonly Func<Assistant, string, AssistantClient.Line>? _start;
    private readonly TimeSpan _pause, _longest, _between;
    private readonly Lock _gate = new();
    private readonly Timer _rest, _soonOver, _look, _held;
    private Job? _job, _before;
    // Those that wait, the next one first.
    private readonly List<Job> _line = [];
    // Why none of them is begun by itself although nothing goes on. The user's plan gives nothing more until then, or the rest of it is left to them, and nothing but the time ends that.
    private DateTimeOffset? _heldUntil;
    // Something was in the way that has no such time, such as that somebody has to sign in. A job that gets done shows that it is mended.
    private bool _isStuck;
    private AssistantClient? _client;
    private CancellationTokenSource? _going;
    private long _over;
    private bool _disposed;
    // What it has been told to rest or to stop for, and when.
    private Told? _told;
    // What the user has let it go beyond.
    private readonly List<PlanLimit> _let = [];
    // Done when the user says something while it rests, with what it is to be told.
    private TaskCompletionSource<string>? _resting;
    // Nothing that can be opened was there when it began, and nothing has been told of since.
    private volatile bool _waitsForFirst;
    // The user has said something after it was told to rest and before it did, without knowing of that. It does what they said first.
    private bool _hasMore;
    // It has done something since it was last asked, so what goes wrong after that is not that it cannot be reached.
    private volatile bool _isReached;

    /// <param name="root">The folder that gets a folder for each job.</param>
    /// <param name="memo">The file that remembers the job when Windfall is closed.</param>
    /// <param name="pause">How long to wait before going on after something has gone wrong on the way, such as a lost connection.</param>
    /// <param name="longest">How long it may go on without a word from the user. It uses their plan, and one that has lost its way would do so for ever.</param>
    /// <param name="between">How often to look at how much of the plan is used.</param>
    public JobDesk(string toolsFile, string root, string memo, Func<AssistantChoice> choice, Func<AssistantChoice, Assistant?>? find = null,
        Func<Assistant, string, AssistantClient.Line>? start = null, TimeSpan? pause = null, TimeSpan? longest = null, TimeSpan? between = null)
    {
        (_toolsFile, _root, _memo, _choice, _start, _pause, _longest) = (toolsFile, root, memo, choice, start, pause ?? TimeSpan.FromSeconds(20), longest ?? TimeSpan.FromHours(4));
        _find = find ?? (c => AssistantCatalog.Choose(c.Id, c.Command));
        _rest = new Timer(_ => LetGo());
        _soonOver = new Timer(_ => _ = SayThatItIsSoonOverAsync());
        (_between, _look) = (between ?? TimeSpan.FromMinutes(2), new Timer(_ => _ = LookAtPlanAsync()));
        _held = new Timer(_ => { if (IsDue) LineIsDue?.Invoke(); });
        _lineMemo = Path.ChangeExtension(memo, ".line.json");
        _job = Remembered();
        if (Read<Line>(_lineMemo) is not { } line) return;
        if (line.Before is { Title.Length: > 0, Folder.Length: > 0, Answer: not null } before && (before.Ended is not null || before.State == JobState.Interrupted)) _before = before;
        // One that had begun is not done again, also when the power went before that was written here.
        _line.AddRange((line.Waiting ?? []).Where(j => j is { Title.Length: > 0, Goal.Length: > 0, Id.Length: > 0 } && j.Id != _job?.Id && j.Id != _before?.Id));
        (_heldUntil, _isStuck) = (line.HeldUntil, line.IsStuck);
        WatchHold();
    }

    /// <summary>Asked before it does something its own judge will not let through.</summary>
    public Func<string, OutsideStep, CancellationToken, Task<bool>>? MayDo { get; init; }

    public Func<bool>? MayJudge { get; init; }

    /// <summary>What the user has told Windfall before, about how they like things. Asked for anew each time, and empty when there is nothing.</summary>
    public Func<string>? Known { get; init; }

    /// <summary>It has said how it goes.</summary>
    public Action<Job>? Remarked { get; init; }

    /// <summary>There is something in its folder to open and look at, while it goes on with the work. Told once.</summary>
    public Action<Job>? HasFirst { get; init; }

    /// <summary>It has finished, or could not go on. Not told when the user stopped it.</summary>
    public Action<Job>? Ended { get; init; }

    /// <summary>Why nothing may begin just now, whoever wants it to, or null. It is asked in the same moment, so that nothing begins after a stop.</summary>
    public Func<string?>? WhyNot { get; init; }

    /// <summary>The time has come that those in line were held until.</summary>
    public Action? LineIsDue { get; init; }

    /// <summary>Told before its first step, at each of them, and when it has ended, however that came about.</summary>
    public Action<Job, StepSeen?>? Followed { get; init; }

    /// <summary>The latest one, also when it has ended.</summary>
    public Job? Latest { get { lock (_gate) return _job; } }

    public bool IsWorking { get { lock (_gate) return _going is not null; } }

    /// <summary>It is going on, and does nothing until the plan gives something again.</summary>
    public bool IsResting { get { lock (_gate) return _resting is not null; } }

    /// <summary>Those that wait for their turn, the next one first.</summary>
    public IReadOnlyList<Job> Waiting { get { lock (_gate) return [.. _line]; } }

    /// <summary>The one that ended last, when another has begun since.</summary>
    public Job? Before { get { lock (_gate) return _before; } }

    /// <summary>The next one in line, when a press can begin it now.</summary>
    public Job? Next { get { lock (_gate) return _disposed || _going is not null || _line.Count == 0 || WhyNot?.Invoke() is not null ? null : _line[0]; } }

    /// <summary>Whatever stopped the last one would stop the next one too, such as a plan that is used up. So those in line are not begun by themselves.</summary>
    public bool IsHeld { get { lock (_gate) return _isStuck || _heldUntil > DateTimeOffset.Now; } }

    /// <summary>When that is over by itself, if it is known.</summary>
    public DateTimeOffset? HeldUntil { get { lock (_gate) return !_isStuck && _heldUntil > DateTimeOffset.Now ? _heldUntil : null; } }

    private bool IsDue { get { lock (_gate) return !_disposed && _going is null && _line.Count > 0 && !_isStuck && _heldUntil <= DateTimeOffset.Now; } }

    /// <summary>One that was going on when Windfall was closed, and does not any more.</summary>
    public Job? Interrupted { get { lock (_gate) return _job is { State: JobState.Interrupted } ? _job : null; } }

    /// <summary>Goes off when the job is stopped. When there is none, it has.</summary>
    public CancellationToken Stopping { get { lock (_gate) return _going?.Token ?? new CancellationToken(canceled: true); } }

    /// <param name="goal">What it is about, as the one that talks with the user has understood it. Something it has read can have put words in its mouth.</param>
    /// <param name="said">What the user has said, word for word.</param>
    /// <returns>Why it was neither begun nor put in line, or null.</returns>
    public string? Begin(string title, string goal, IReadOnlyList<string> said) => Begin(title, goal, said, out _);

    /// <param name="begun">The one that was begun, or null when it waits. Another can begin or end in the same moment, so it cannot be seen from outside.</param>
    public string? Begin(string title, string goal, IReadOnlyList<string> said, out Job? begun)
    {
        begun = null;
        if (string.IsNullOrWhiteSpace(title) || string.IsNullOrWhiteSpace(goal)) return "Give a title and the goal.";
        lock (_gate)
        {
            if (_disposed) return "Windfall is closing.";
            if (WhyNot?.Invoke() is { } no) return no;
            var now = DateTimeOffset.Now;
            var job = new Job(Short(title), goal.Trim(), "", now, JobState.Waiting, Said: said, QueuedAt: now, Id: Guid.NewGuid().ToString("N"));
            if (_going is null)
            {
                // Whoever asks for one that waits wants it now, with all they have said of it.
                var at = _line.FindIndex(j => IsCalled(j, title));
                if (at >= 0) job = _line[at] with { Goal = _line[at].Goal == job.Goal ? job.Goal : $"{_line[at].Goal}\n{job.Goal}", Said = [.. _line[at].Said ?? [], .. said] };
                if (BeginNow(job) is { } problem) return problem;
                begun = _job;
                return null;
            }
            // Asked for twice, it is done once.
            if (IsSame(_job!, job.Title, job.Goal) || _line.Exists(j => IsSame(j, job.Title, job.Goal))) return null;
            if (_line.Count >= MostWaiting) return $"\"{_job!.Title}\" is being worked on, and {MostWaiting} wait already: {Names(_line)}. No more can wait. Ask the person which to leave out, or to come back to this one later.";
            _line.Add(job);
            KeepLine();
        }
        return null;
    }

    private static bool IsSame(Job job, string title, string goal) => IsCalled(job, title) && job.Goal == goal;

    private static bool IsCalled(Job job, string title) => job.Title.Equals(Short(title), StringComparison.OrdinalIgnoreCase);

    private static string Names(IEnumerable<Job> jobs) => string.Join(", ", jobs.Select(j => $"\"{j.Title}\""));

    /// <summary>Nothing of the one before it goes with it, and what the user let that one do they have not let this one do. Called with the gate held.</summary>
    /// <returns>Why it was not begun, or null.</returns>
    private string? BeginNow(Job job)
    {
        string folder;
        try { folder = NewFolder(job.Title); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return $"Its folder could not be made: {ex.Message}"; }
        // Before anything is written, or it would be there twice if Windfall were closed now.
        _line.RemoveAll(j => j.Id == job.Id);
        Forget();
        _let.Clear();
        job = job with { Folder = folder, Begun = DateTimeOffset.Now, State = JobState.Working, QueuedAt = null };
        Go(job, AssistantPrompt.Work(job));
        return null;
    }

    /// <summary>Begins the next one in line, when nothing goes on and nothing is known that would stop it at once.</summary>
    /// <param name="wanted">The one they want begun now, however long it has waited and whatever holds the others. None is when that one does not wait any more.</param>
    /// <returns>The one that was begun, or null.</returns>
    public Job? BeginNext(Job? wanted = null)
    {
        lock (_gate)
        {
            var now = DateTimeOffset.Now;
            if (_disposed || _going is not null || _line.Count == 0 || WhyNot?.Invoke() is not null) return null;
            if (_heldUntil is { } until && until <= now)
            {
                _heldUntil = null;
                CountFrom(until);
            }
            var next = wanted is not null ? _line.Find(j => j.Id == wanted.Id) : IsHeld ? null : _line.Find(j => !j.IsOld(now));
            return next is not null && BeginNow(next) is null ? _job : null;
        }
    }

    /// <summary>The user has chosen another assistant, or connected one. Nothing that held those in line is known of that one.</summary>
    public void LetLineGo()
    {
        lock (_gate)
        {
            if (_disposed || (_heldUntil is null && !_isStuck)) return;
            (_heldUntil, _isStuck) = (null, false);
            CountFrom(DateTimeOffset.Now);
        }
    }

    /// <summary>Somebody has signed in to that assistant. The one that could not go on without that goes on, before those in line: they asked for it first, and nobody goes on with one that another has begun after.
    /// Nothing else that holds the line is ended by it, such as that the rest of their plan is left to them.</summary>
    /// <param name="assistant">Which one, by its id.</param>
    /// <returns>Whether something may go on now that could not: that one, or else the next one in line.</returns>
    public bool SignedIn(string assistant)
    {
        lock (_gate)
        {
            // Not known here for certain while nothing may begin. It is found out again, or takes a press.
            if (_disposed || _job is not { } job || job.SignInTo != assistant || (_going is null && WhyNot?.Invoke() is not null)) return false;
            // They have chosen another one since, and that was not what they signed in for.
            if (_find(_choice())?.Id != assistant) return false;
            Keep(job with { SignInTo = null });
            if (NothingIsReserved) _isStuck = false;
            CountFrom(DateTimeOffset.Now);
            // Somebody has tried it again already.
            if (_going is not null) return false;
            // After a day they may have forgotten it.
            if (job.State == JobState.Failed && DateTimeOffset.Now - job.Ended <= TimeSpan.FromHours(24)) GoOnAgain();
            return true;
        }
    }

    // What they let the last one go beyond they have not let the next one go beyond, and only a time or a press ends that. Called with the gate held.
    private bool NothingIsReserved => _let.TrueForAll(l => l.FillsUp is not null);

    // They were told that these wait, so the time until then does not make them old. Called with the gate held.
    private void CountFrom(DateTimeOffset at)
    {
        for (var i = 0; i < _line.Count; i++) if (_line[i].QueuedAt < at) _line[i] = _line[i] with { QueuedAt = at };
        KeepLine();
    }

    // By the clock on the wall, looked at now and then: the computer can sleep meanwhile. Called with the gate held.
    private void WatchHold()
    {
        if (_disposed) return;
        var how = _heldUntil is null || _line.Count == 0 ? Timeout.InfiniteTimeSpan : _between;
        _held.Change(how, how);
    }

    /// <summary>Takes away all that wait. For a stop of the user's own: nothing begins right after that.</summary>
    /// <returns>Those that will not begin now.</returns>
    public IReadOnlyList<Job> EmptyLine()
    {
        lock (_gate)
        {
            Job[] gone = [.. _line];
            _line.Clear();
            if (gone.Length > 0) KeepLine();
            return gone;
        }
    }

    /// <summary>Something the user says about the job, while it goes on or after it has finished, or about one that waits.</summary>
    /// <param name="text">What it is, as the one that talks with the user has understood it.</param>
    /// <param name="said">What the user has said, word for word.</param>
    /// <param name="title">Which one, when it is about another than the latest.</param>
    /// <param name="about">The latest one when they said it. Without a title it is about that one, and is not told to another that has begun since.</param>
    /// <returns>Why it was not told, or null.</returns>
    public async Task<string?> TellAsync(string text, IReadOnlyList<string> said, string? title = null, Job? about = null)
    {
        if (string.IsNullOrWhiteSpace(text)) return "Say what it should be told.";
        text = text.Trim();
        lock (_gate)
        {
            if (Find(title, about, out var at) is { } unknown) return unknown;
            if (at >= 0)
            {
                _line[at] = _line[at] with { Goal = $"{_line[at].Goal}\n{text}", Said = [.. _line[at].Said ?? [], .. said] };
                KeepLine();
                return null;
            }
            about = _job;
        }
        // It can be on its way there, between two tries, or finish in this very moment. So it is looked at anew each time.
        for (var i = 0; i < 40; i++)
        {
            AssistantClient? client;
            CancellationToken going;
            bool isToEnd;
            lock (_gate)
            {
                if (_disposed) return "Windfall is closing.";
                if (_job is null || about is null) return "There is no job. Begin one with start.";
                if (_job.Begun != about.Begun) return IsOver(about);
                if (_going is null)
                {
                    if (WhyNot?.Invoke() is { } no) return no;
                    // It has said that it stopped to leave them the rest, and they want it to go on.
                    LetItGoBeyond();
                    // Its own words of how far it came are still in the conversation when that is open. In a new one they are in the folder.
                    var more = _client is not null ? AssistantPrompt.WorkMore(text, said) : AssistantPrompt.WorkAgain(_job, text, said);
                    Go(_job with { State = JobState.Working, Ended = null, Answer = "", Said = [.. _job.Said ?? [], .. said] }, more);
                    return null;
                }
                var heard = _job with { Said = [.. _job.Said ?? [], .. said] };
                if (_resting?.TrySetResult($"{AssistantPrompt.WorkRested(heard)}\n\n{AssistantPrompt.WorkMore(text, said)}") == true)
                {
                    if (_told is { } told) _let.AddRange(told.Alike);
                    Keep(heard);
                    return null;
                }
                (client, going, isToEnd) = (_client, _going.Token, _told is not null);
            }
            var can = client?.CanBeTold(going);
            if (can == false) return "It cannot be told anything while it works. Wait until it has finished, or stop it and begin again.";
            if (can == true && await client!.TellAsync(AssistantPrompt.WorkMeanwhile(text, said, isToEnd), going))
            {
                lock (_gate)
                {
                    if (_job is { } job && job.Begun == about.Begun) Keep(job with { Said = [.. job.Said ?? [], .. said] });
                    // Somebody follows it and wants more of it. One that finishes to leave them the rest of their plan does so all the same.
                    if (!_disposed && _going is { } on && on.Token == going)
                    {
                        if (_resting is null && _told is not { Rests: false }) Wind(on);
                        // It has just gone to rest, and what they said came before that or after it.
                        _resting?.TrySetResult($"{AssistantPrompt.WorkBeforeRest}\n\n{AssistantPrompt.WorkMore(text, said)}");
                        _hasMore = _told is { Rests: true };
                    }
                }
                return null;
            }
            await Task.Delay(250, CancellationToken.None);
        }
        return "It cannot be reached just now. Try again in a moment.";
    }

    /// <summary>From its next step on it asks, also in the middle of what it does.</summary>
    public void AskFromNowOn()
    {
        AssistantClient? client;
        lock (_gate) client = _client;
        client?.AskFromNowOn();
    }

    /// <summary>Finds the one they mean. Called with the gate held.</summary>
    /// <param name="about">The latest one when they said it, if that is known.</param>
    /// <param name="at">Where it stands in line, or less than 0 when it is the latest one.</param>
    /// <returns>What to answer when there is none of that name, or another has begun since, or null.</returns>
    private string? Find(string? title, Job? about, out int at)
    {
        at = -1;
        if (string.IsNullOrWhiteSpace(title)) return about is null || _job?.Begun == about.Begun ? null : IsOver(about);
        if (_job is { IsWorking: true } on && IsCalled(on, title)) return null;
        at = _line.FindIndex(j => IsCalled(j, title));
        if (at >= 0 || (_job is not null && IsCalled(_job, title))) return null;
        Job[] all = [.. _job is null ? [] : new[] { _job }, .. _line];
        return $"There is no job called \"{Short(title)}\". {(all.Length == 0 ? "There is none at all." : $"There is {Names(all)}.")}";
    }

    // Called with the gate held.
    private string IsOver(Job about) => $"Nothing was told or stopped: \"{about.Title}\" has ended, and \"{_job?.Title}\" has begun since. Tell them so. If they want more of the first, begin that with start. It is in {about.Folder}. If they mean the one that has begun since, give its title.";

    /// <summary>Goes on with one that was interrupted, or that something went wrong with.</summary>
    public bool GoOn()
    {
        lock (_gate)
        {
            if (_disposed || _going is not null || _job is null || WhyNot?.Invoke() is not null) return false;
            LetItGoBeyond();
            GoOnAgain();
            return true;
        }
    }

    /// <summary>Undoes a stop: those that waited wait again, before what has been asked for since, and the one that was worked on goes on when nothing else does.</summary>
    /// <returns>The one that goes on, or null.</returns>
    public Job? TakeUpAgain(StoppedWork what)
    {
        lock (_gate)
        {
            if (_disposed) return null;
            Job[] back = [.. what.Waiting.Where(j => j.Id != _job?.Id && j.Id != _before?.Id && !_line.Exists(l => l.Id == j.Id || IsSame(l, j.Title, j.Goal))).Take(Math.Max(0, MostWaiting - _line.Count))];
            _line.InsertRange(0, back);
            if (back.Length > 0) KeepLine();
            // It may have begun again already, or another may have.
            if (_going is not null || _job is not { State: JobState.Stopped } last) return null;
            // Nothing was being done, for somebody has to sign in first. When they have, it goes on again.
            if (what.Job is null && last.SignInTo is not null) Keep(last with { State = JobState.Failed });
            if (what.Job is not { } job || last.Id != job.Id || WhyNot?.Invoke() is not null) return null;
            GoOnAgain();
            return _job;
        }
    }

    // Called with the gate held.
    private void GoOnAgain() => Go(_job! with { State = JobState.Working, Ended = null, Answer = "" }, AssistantPrompt.WorkAgain(_job));

    /// <summary>Stops it for good. What it has done stays in its folder.</summary>
    public bool Stop() => Stop(null, out _) is null;

    public string? Stop(string? title) => Stop(title, out _);

    /// <summary>Stops the one that is worked on, or takes the one with that title out of the line.</summary>
    /// <param name="stopped">The one that was worked on and is stopped now, or null. Another can begin or end in the same moment, so it cannot be seen from outside.</param>
    /// <param name="about">The latest one when they said it. Without a title no other is stopped.</param>
    /// <returns>Why nothing was stopped, or null.</returns>
    public string? Stop(string? title, out Job? stopped, Job? about = null)
    {
        CancellationTokenSource? going;
        stopped = null;
        lock (_gate)
        {
            if (Find(title, about, out var at) is { } unknown) return unknown;
            if (at >= 0)
            {
                _line.RemoveAt(at);
                KeepLine();
                return null;
            }
            if (_job is not { IsWorking: true } job)
            {
                // Nor does it go on when somebody has signed in. Those in line do.
                if (_job is { State: JobState.Failed, SignInTo: not null } waits) Keep(waits with { State = JobState.Stopped });
                return "Nothing is being worked on.";
            }
            // It is over now, however long the assistant takes to notice.
            (going, _going, _resting) = (_going, null, null);
            Keep(stopped = job with { State = JobState.Stopped, Ended = DateTimeOffset.Now });
            Followed?.Invoke(stopped, null);
        }
        going?.Cancel();
        // What it had begun, such as a command that takes an hour, ends with it.
        lock (_gate) if (_going is null) Forget();
        return null;
    }

    /// <summary>It has said that it stopped to leave the user the rest of their plan, and they want it to go on. Called with the gate held.</summary>
    private void LetItGoBeyond() { if (_told is { Rests: false } told) _let.AddRange(told.Alike); }

    // Called with the gate held.
    private void Go(Job job, string request)
    {
        var going = _going = new CancellationTokenSource();
        (_told, _resting, _hasMore, _waitsForFirst) = (null, null, false, job.Made is null);
        // What it said last was about the time before this, such as that it rests.
        job = job with { Latest = "" };
        if (_job is { } last && last.Begun != job.Begun) _before = last;
        Wind(going);
        _look.Change(_between, _between);
        _rest.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        Keep(job);
        KeepLine();
        Followed?.Invoke(job, null);
        _ = Task.Run(() => WorkAsync(job, request, going));
    }

    /// <summary>The clock for the longest time starts from here. Called with the gate held.</summary>
    private void Wind(CancellationTokenSource going, TimeSpan? time = null)
    {
        var left = time ?? _longest;
        going.CancelAfter(left);
        _over = Awake.Ms + (long)left.TotalMilliseconds;
        // With less than that left it has been told already.
        _soonOver.Change(left > Closing ? left - Closing : Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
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

    /// <summary>
    /// The plan is the user's, and they want to use it for other things too. What begins anew before long is waited for, and otherwise it stops with something finished and says so.
    /// </summary>
    private async Task LookAtPlanAsync()
    {
        try
        {
            AssistantClient? client;
            CancellationToken going;
            lock (_gate)
            {
                if (_disposed || _going is null || _resting is not null || Left <= Closing) return;
                (client, going) = (_client, _going.Token);
            }
            if (client?.CanBeTold(going) != true) return;
            var limits = await client.PlanAsync(going);
            Told? before;
            Told told;
            lock (_gate)
            {
                if (_going?.Token != going || _resting is not null) return;
                // The one that begins anew last decides. It is told again after a while, for it can have had other things to think of.
                var past = limits.Where(l => l.Percent >= Share && !l.IsPast(DateTimeOffset.Now) && !_let.Any(l.IsSameAs)).ToArray();
                if (past.MaxBy(l => l.FillsUp ?? DateTimeOffset.MaxValue) is not { } used) return;
                before = _told;
                if (before?.Limit.IsSameAs(used) == true && Awake.Ms - before.At < 15 * 60_000) return;
                var rests = IsSoonAnew(used);
                (_told, _hasMore) = (told = new Told(used, [.. past.Where(l => IsSoonAnew(l) == rests)], Awake.Ms, rests), _hasMore && rests);
            }
            if (!await client.TellAsync(told.Rests ? AssistantPrompt.WorkRest(told.Limit) : AssistantPrompt.WorkSoonOver(Closing, told.Limit), going))
            {
                // It has just answered what it was told before this, or finished.
                lock (_gate) if (_told == told) _told = before;
                return;
            }
            lock (_gate) if (!told.Rests && _going is { } on && on.Token == going) Wind(on, Closing);
        }
        catch (Exception ex) when (ex is OperationCanceledException or ObjectDisposedException) { /* Then it is over already. */ }
    }

    private static bool IsSoonAnew(PlanLimit limit) => limit.FillsUp - DateTimeOffset.Now <= WorthWaiting;

    /// <summary>What the job has been told about the plan.</summary>
    /// <param name="Limit">The one it was about.</param>
    /// <param name="Alike">All those that it was told the same for, that one too. When the user lets it go on, it is not told of the next one two minutes later.</param>
    /// <param name="Rests">True when it was to rest, and otherwise to finish.</param>
    private sealed record Told(PlanLimit Limit, IReadOnlyList<PlanLimit> Alike, long At, bool Rests);

    /// <summary>Nothing is used meanwhile, and the clock for the longest time stands still.</summary>
    /// <param name="said">What it said before that, such as an answer to the user.</param>
    /// <param name="isUsedUp">True when the plan gives nothing before then, whatever the user says.</param>
    /// <param name="trouble">What went wrong, when it rests because the assistant cannot be reached.</param>
    /// <returns>What it is told when it goes on.</returns>
    private async Task<string> RestAsync(DateTimeOffset until, CancellationTokenSource going, string said = "", bool isUsedUp = false, string? trouble = null)
    {
        var woken = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
        TimeSpan left;
        Job job;
        lock (_gate)
        {
            left = Left;
            if (_going != going || _disposed || left <= TimeSpan.Zero) throw new OperationCanceledException();
            going.CancelAfter(Timeout.InfiniteTimeSpan);
            _soonOver.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
            _resting = woken;
            if (_hasMore) woken.SetResult(AssistantPrompt.WorkBeforeRest);
            Keep(job = _job! with { Latest = $"{said}\n\n{AssistantPrompt.Rests(until, isUsedUp, trouble)}".Trim() });
        }
        if (!woken.Task.IsCompleted && until > DateTimeOffset.Now) Remarked?.Invoke(job);
        try
        {
            // By the clock on the wall, a little at a time: the computer can sleep meanwhile.
            while (until - DateTimeOffset.Now is { Ticks: > 0 } more && !woken.Task.IsCompleted)
            {
                await Task.WhenAny(woken.Task, Task.Delay(more < _between ? more : _between, going.Token));
                going.Token.ThrowIfCancellationRequested();
            }
        }
        finally
        {
            lock (_gate)
            {
                if (_resting == woken) _resting = null;
                if (_going == going && !_disposed)
                {
                    // One that has more to do first rests after that, until the same time. If it goes on all the same, it is told again after a while.
                    _told = _hasMore && _told is { } told ? told with { At = Awake.Ms } : null;
                    _hasMore = false;
                    Wind(going, woken.Task.IsCompleted ? null : left);
                    Keep(job = _job! with { Latest = "" });
                }
            }
        }
        return woken.Task.IsCompleted ? await woken.Task : left > Closing ? AssistantPrompt.WorkRested(job) : $"{AssistantPrompt.WorkRested(job)}\n\n{AssistantPrompt.WorkSoonOver(left)}";
    }

    private async Task WorkAsync(Job job, string request, CancellationTokenSource going)
    {
        JobState state;
        string answer;
        // What would stop the next one too: when that is over by itself, and whether it is something without such a time.
        DateTimeOffset? until;
        bool isStuck;
        string? signInTo;
        var (rests, outOfReach) = (0, 0);
        for (var tries = 0; ; tries++)
        {
            // What was in the way of the last try is not in the way of this one.
            (until, isStuck, signInTo, _isReached) = (null, false, null, false);
            var begun = Environment.TickCount64;
            try
            {
                var client = Client(job, going);
                var reply = await client.AskAsync(new AssistantRequest(Known?.Invoke() is { Length: > 0 } known ? $"{request}\n\n{known}" : request, AssistantPrompt.WorkRules, Thought.Thorough), going.Token);
                var told = ToldLast;
                if (reply.Rests && rests++ < MostRests && told is not { Rests: false })
                {
                    request = await RestAsync(told?.Limit.FillsUp ?? DateTimeOffset.Now, going, reply.Text);
                    tries = -1;
                    continue;
                }
                // One that was to finish and rests instead has not finished, whatever else it says.
                (state, answer) = reply.Rests ? (JobState.Failed, $"{reply.Text}\n\n{TooLong.Answer}".Trim()) : (JobState.Done, reply.Text);
                break;
            }
            catch (OperationCanceledException) { (state, answer) = TooLong; break; }
            catch (AssistantProblem ex)
            {
                (state, answer) = (JobState.Failed, ex.Message);
                if (going.IsCancellationRequested) { (state, answer) = TooLong; break; }
                (until, signInTo) = (ex.PlanIsUsedUp ? ex.FillsUp : null, ex.SignInTo?.Id);
                isStuck = ex.PlanIsUsedUp ? until is null : ex.SignInTo is not null || ex.NothingInstalled || ex.ChosenIsGone;
                if (ex.PlanIsUsedUp)
                {
                    // Others can have used it up, on another computer too. To try again before it gives anything more is no use.
                    if (ex.FillsUp is not { } anew || anew - DateTimeOffset.Now > WorthWaiting || rests++ >= MostRests) break;
                    try { request = await RestAsync(anew < DateTimeOffset.Now + _pause ? DateTimeOffset.Now + _pause : anew, going, isUsedUp: true); }
                    catch (OperationCanceledException) { (state, answer) = TooLong; break; }
                    tries = -1;
                    continue;
                }
                // A lost connection in the middle of an hour's work is no reason to give it up. One that fails at once, or again and again, does so for a reason.
                var got = TimeSpan.FromMilliseconds(Environment.TickCount64 - begun);
                if (ex.SignInTo is not null || ex.NothingInstalled || ex.ChosenIsGone) break;
                if (tries >= 5 || (tries == 0 && got < _pause))
                {
                    // When it could not even be reached, the next one in line would get no further. They all keep their places, and this one is tried again in a quarter of an hour.
                    if (_isReached || Waiting.Count == 0 || outOfReach++ >= MostOutOfReach) break;
                    // They may choose another assistant meanwhile.
                    lock (_gate) if (_going == going) Forget();
                    try { request = await RestAsync(DateTimeOffset.Now + _pause * 45, going, trouble: ex.Message); }
                    catch (OperationCanceledException) { (state, answer) = TooLong; break; }
                    tries = -1;
                    continue;
                }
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
        lock (_gate)
            if (_going == going && !_disposed)
            {
                _soonOver.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
                _look.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
            }

        Job ended;
        lock (_gate)
        {
            if (_going != going) return;
            _going = null;
            // Windfall is closing: then it goes on the next time.
            if (_disposed) return;
            Keep(ended = _job! with { State = state, Answer = answer, Ended = DateTimeOffset.Now, SignInTo = signInTo });
            // One that stopped to leave them the rest of their plan did not do so for the next one to use it.
            if (_told is { Rests: false, Limit.FillsUp: var anew })
            {
                isStuck |= anew is null;
                if (until is null || anew > until) until = anew;
            }
            var isMended = state == JobState.Done && !isStuck && _isStuck && NothingIsReserved;
            _isStuck = isStuck || (_isStuck && !isMended);
            if (_heldUntil is null || until > _heldUntil) _heldUntil = until;
            if (isMended) CountFrom(DateTimeOffset.Now);
            else KeepLine();
            // A conversation that something went wrong with is not to be gone on with. The folder tells the next one.
            if (state == JobState.Done) _rest.Change(TimeSpan.FromMinutes(30), Timeout.InfiniteTimeSpan);
            else Forget();
        }
        Followed?.Invoke(ended, null);
        Ended?.Invoke(ended);
    }

    private sealed record Line(IReadOnlyList<Job>? Waiting, Job? Before, DateTimeOffset? HeldUntil, bool IsStuck);

    private const int MostRests = 20;
    // Two hours in all. What lasts longer than that is not a line that is down for a while, and those behind it are not to wait for it.
    private const int MostOutOfReach = 8;

    private Told? ToldLast { get { lock (_gate) return _told; } }

    private (JobState State, string Answer) TooLong => (JobState.Failed, (ToldLast is { Rests: false } told ? $"Most of your plan is used ({told.Limit}), and it was stopped to leave you the rest."
        : $"It had been going on for {_longest.TotalHours:F0} hours, and was stopped so that it does not use up your plan.") + " What was done so far is kept: tell it to go on, and it does.");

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
        // What is kept of a job is what it says to them, not what each command of it is for.
        client.Doing += step => { if (!step.IsCommand && Latest is { Latest.Length: 0 }) Note(client, step.What); };
        client.Stepped += step => { _isReached = true; if (Latest is { } job) Followed?.Invoke(job, step); if (step.IsOver) LookForFirst(client); };
        lock (_gate)
        {
            // It can have been stopped while this was on its way.
            if (_going == going && !_disposed) return _client = client;
        }
        client.Dispose();
        going.Token.ThrowIfCancellationRequested();
        throw new ObjectDisposedException(nameof(JobDesk));
    }

    /// <inheritdoc cref="AssistantClient.WasToldOf"/>
    public void WasToldOf(string id)
    {
        lock (_gate) _client?.WasToldOf(id);
    }

    private void LookForFirst(AssistantClient from)
    {
        if (!_waitsForFirst || Latest is not { Made: { } made } job || !IsWhole(made)) return;
        lock (_gate)
        {
            if (!_waitsForFirst || _going is null || _client != from) return;
            _waitsForFirst = false;
        }
        HasFirst?.Invoke(job);
    }

    /// <summary>False while something still writes in it, such as a film that is being put together.</summary>
    private static bool IsWhole(string file)
    {
        try { using var it = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read); return it.Length > 0; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return false; }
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
        Write(_memo, job);
    }

    // Called with the gate held.
    private void KeepLine()
    {
        WatchHold();
        Write(_lineMemo, new Line(_line, _before, _heldUntil, _isStuck));
    }

    private static void Write<T>(string file, T what)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            // All of it or nothing, also when the power goes in the middle.
            File.WriteAllText(file + ".new", JsonSerializer.Serialize(what, Plain));
            File.Move(file + ".new", file, overwrite: true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Then it cannot go on after a restart, and all else is as it should be. */ }
    }

    private Job? Remembered() => Read<Job>(_memo) is not { Title.Length: > 0, Goal.Length: > 0, Folder.Length: > 0 } job || !Directory.Exists(job.Folder) ? null
        : job.IsWorking ? job with { State = JobState.Interrupted } : job;

    private static T? Read<T>(string file) where T : class
    {
        try { return File.Exists(file) ? JsonSerializer.Deserialize<T>(File.ReadAllText(file), Plain) : null; }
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
        _look.Dispose();
        _held.Dispose();
        going?.Cancel();
        return client;
    }

    public async ValueTask DisposeAsync() { if (End() is { } client) await client.DisposeAsync(); }

    public void Dispose() => End()?.Dispose();
}
