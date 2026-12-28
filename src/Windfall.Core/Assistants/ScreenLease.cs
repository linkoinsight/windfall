namespace Windfall.Core.Assistants;

/// <summary>
/// The screen for work in the background. The user may be in the middle of something, so they are asked the first time, unless they have left the computer alone for a
/// while. It lasts until the work is over or they take the screen back, and then they are left in peace for some time. The work does not stand still while it is asked:
/// it goes on with what needs no screen, and has the answer when it comes back.
/// </summary>
/// <param name="ask">Asks the user.</param>
/// <param name="untouched">How long nobody has used the mouse or the keyboard.</param>
/// <param name="usedAtMs">When somebody last typed or clicked, in <see cref="Environment.TickCount64"/>.</param>
/// <param name="isTaken">Whether something the user asked for just now is being done there, or they are watching something. That goes first.</param>
/// <param name="moment">How long the work waits for an answer before it goes on with the rest.</param>
public sealed class ScreenLease(Func<CancellationToken, Task<bool>> ask, Func<TimeSpan> untouched, Func<long> usedAtMs, Func<bool> isTaken, Func<DateTimeOffset>? now = null, TimeSpan? moment = null)
{
    private static readonly TimeSpan Away = TimeSpan.FromMinutes(2), InPeace = TimeSpan.FromMinutes(5), AfterOthers = TimeSpan.FromMinutes(3);

    // How long a yes holds before the work comes to use it: when they have not touched anything since, and when they have gone on with their own.
    private static readonly TimeSpan YesWaitedFor = TimeSpan.FromMinutes(5), YesWentOn = TimeSpan.FromMinutes(1);

    private const string DidNot = "The person did not say yes to that now. Do what can be done without the screen, and try again in a few minutes.";
    private const string IsAsked = "The person is being asked just now whether you may use their screen. Do not wait for the answer: go on with everything that can be done without the screen. When nothing is left without it, try again. That call waits for their answer.";
    private const string InUse = "The person is using the screen for something else just now. Go on with what can be done without it, and try again when nothing else is left.";

    /// <summary>A question that stands on the screen.</summary>
    private sealed class Question
    {
        public CancellationTokenSource Over { get; } = new();
        /// <summary>Until when the first who wanted the screen wait for a quick answer.</summary>
        public Task Moment { get; init; } = Task.CompletedTask;
        /// <summary>Ready when it is answered, or no longer matters.</summary>
        public Task Done { get; set; } = Task.CompletedTask;
        /// <summary>The work has been told once. When it comes back it may have nothing else left to do, and waits.</summary>
        public bool IsTold { get; set; }
        /// <summary>They said no, or it was taken away.</summary>
        public bool IsNo { get; set; }
    }

    private readonly Func<DateTimeOffset> _now = now ?? (() => DateTimeOffset.Now);
    private readonly TimeSpan _moment = moment ?? TimeSpan.FromSeconds(4);
    private readonly Lock _gate = new();
    private Question? _question;
    private bool _has, _isToldTaken;
    // Counted up when a piece of work is over: what still waited for it gets nothing of the next one's.
    private int _works;
    // When they said yes, as long as it has not been used.
    private (DateTimeOffset At, long SeenMs)? _yes;
    private DateTimeOffset _until;
    private long _seenMs;

    public bool Has { get { lock (_gate) return _has; } }

    /// <param name="mustAsk">False when the user has chosen to be asked only about what is serious.</param>
    /// <returns>Why the screen cannot be used now, or null.</returns>
    public async Task<string?> TakeAsync(bool mustAsk, CancellationToken ct)
    {
        int work;
        lock (_gate) work = _works;
        while (true)
        {
            // Looked at anew after a yes as well: the screen may be needed for something else by now.
            if (await IsStillTakenAsync(ct)) return InUse;
            Question question;
            bool isTold;
            lock (_gate)
            {
                if (_works != work || ct.IsCancellationRequested) return DidNot;
                _isToldTaken = false;
                // Whoever types or clicks somewhere between two steps has gone on with their own work.
                if (_has && usedAtMs() > _seenMs) GiveBack(_now() + InPeace);
                if (_has) return null;
                if (_until - _now() is { Ticks: > 0 } left) return $"The person needs the screen themselves now. Do what can be done without it, and try again in {Math.Ceiling(left.TotalMinutes):F0} minutes.";
                var isYes = _yes is { } yes && _now() - yes.At < (usedAtMs() > yes.SeenMs ? YesWentOn : YesWaitedFor);
                _yes = null;
                if (isYes || !mustAsk || (_question is null && untouched() >= Away))
                {
                    // They may have chosen just now not to be asked. Then the question that stands has nothing left to ask.
                    DropQuestion();
                    (_has, _seenMs) = (true, Environment.TickCount64);
                    return null;
                }
                question = _question ??= Ask();
                isTold = question.IsTold;
            }
            var gone = Task.Delay(Timeout.Infinite, ct);
            if (await (isTold ? Task.WhenAny(question.Done, gone) : Task.WhenAny(question.Done, question.Moment, gone)) != question.Done)
            {
                if (ct.IsCancellationRequested) return DidNot;
                lock (_gate) question.IsTold = true;
                return IsAsked;
            }
            lock (_gate) if (question.IsNo) return DidNot;
        }
    }

    /// <summary>Waits while something else has the screen: a moment the first time, longer when the work has been told and comes back.</summary>
    private async Task<bool> IsStillTakenAsync(CancellationToken ct)
    {
        TimeSpan patience;
        lock (_gate) patience = _isToldTaken ? AfterOthers : _moment;
        for (var waited = TimeSpan.Zero; isTaken(); waited += TimeSpan.FromMilliseconds(250))
        {
            if (waited >= patience)
            {
                lock (_gate) _isToldTaken = true;
                return true;
            }
            await Task.Delay(250, ct);
        }
        return false;
    }

    // Called with the gate held.
    private Question Ask()
    {
        var question = new Question { Moment = Task.Delay(_moment) };
        question.Done = Task.Run(() => AnswerAsync(question));
        return question;
    }

    private async Task AnswerAsync(Question question)
    {
        // Null when they left without having answered. That is no yes that could be kept until they are back.
        bool? answer = false;
        try { answer = await AskAsync(question.Over.Token); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { /* What could not be asked has not been answered with yes. */ }
        lock (_gate)
        {
            // Taken away in the meantime: an answer that comes now is too late.
            if (_question != question) return;
            _question = null;
            if (answer == true) _yes = (_now(), Environment.TickCount64);
            else if (answer == false) (question.IsNo, _until) = (true, _now() + InPeace);
        }
    }

    /// <summary>They may leave without having answered. Then it is as if they had been gone from the beginning, and the work does not stand still until they come back.</summary>
    private async Task<bool?> AskAsync(CancellationToken ct)
    {
        using var over = CancellationTokenSource.CreateLinkedTokenSource(ct);
        var asking = ask(over.Token);
        while (await Task.WhenAny(asking, Task.Delay(300, CancellationToken.None)) != asking)
        {
            if (untouched() < Away || isTaken()) continue;
            await over.CancelAsync();
            try { await asking; }
            catch (OperationCanceledException) { /* That is how it is taken away. */ }
            return null;
        }
        return await asking;
    }

    // Called with the gate held.
    private void GiveBack(DateTimeOffset until)
    {
        (_has, _until, _yes, _isToldTaken) = (false, until, null, false);
        if (DropQuestion() is { } question) question.IsNo = true;
    }

    // Called with the gate held. The question is about something that is no longer so, and goes away.
    private Question? DropQuestion()
    {
        var question = _question;
        _question = null;
        _ = question?.Over.CancelAsync();
        return question;
    }

    /// <summary>The user has taken it back.</summary>
    public void TakenBack() { lock (_gate) GiveBack(_now() + InPeace); }

    /// <summary>The work is over.</summary>
    public void Release()
    {
        lock (_gate)
        {
            _works++;
            GiveBack(default);
        }
    }
}
