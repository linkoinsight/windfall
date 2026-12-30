using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Native.Facts;
using Windfall.Native.Win32;
using Forms = System.Windows.Forms;

namespace Windfall.Daemon;

/// <summary>
/// Reminders, and what the user wants done at a time to come. A reminder needs no assistant once it has been arranged. One clock looks at it all, once a second and one thing
/// at a time, so that nothing comes over something else: not two reminders, not an answer, and not what the user is having done.
/// </summary>
public partial class App
{
    // Later than this it is not done by itself: what was wanted in the morning may be of no use in the night.
    private static readonly TimeSpan TooLate = TimeSpan.FromHours(12), AsGoodAsNow = TimeSpan.FromMinutes(2), ForReading = TimeSpan.FromSeconds(30), ForSeeing = TimeSpan.FromSeconds(5), WithButton = TimeSpan.FromSeconds(60);
    private const int Tries = 3;

    /// <summary>How a request ended.</summary>
    private enum HowItEnded { Answered, Stopped, Replaced, Failed }

    /// <summary>What is on the screen until somebody has seen it, and what is to be done then.</summary>
    private sealed record Card(bool IsReminders, Action Seen);

    private LaterStore _later = null!;
    private DispatcherTimer? _clock;

    // Only the thread of the windows touches these.
    // Reminders whose time has come and that nobody has seen yet, and whether each has been shown.
    private readonly Dictionary<(int Id, DateTime Time), bool> _ringing = [];
    // How often it was begun, and what was said of it the last time.
    private readonly Dictionary<int, (int Times, string Came)> _begunBefore = [];
    private Task? _doing;
    // For how many seconds somebody has been there with that card on the screen. Counted, for the clock goes on while the computer sleeps.
    private int _seenFor;
    private volatile string? _whyNot;

    private volatile Card? _card;
    private Untold? _toldAloud;
    private DateTime _toldAt;
    // What they have said to it while it does what was arranged.
    private volatile string? _askedMeanwhile;
    // What the assistant has arranged or taken away and the user has not been shown yet. Windfall shows it itself, whatever the assistant says.
    private readonly ConcurrentQueue<(Arranged What, bool IsGone)> _justArranged = new();

    private void SetUpLater()
    {
        _later = new LaterStore(WindfallPaths.LaterPath);
        _clock = new DispatcherTimer(TimeSpan.FromSeconds(1), DispatcherPriority.Normal, (_, _) => SeeWhatIsDue(), Dispatcher);
    }

    // While Windfall is stopped nothing it says is shown, and nothing is begun.
    private bool IsInTheMiddle => _inputGuard.IsEmergencyStopped || _assistant.IsBusy || _dictation.IsActive || Volatile.Read(ref _routine) is not null
        || _visualState is AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode;

    /// <summary>True when somebody is at the computer just now, and did not leave it a moment ago.</summary>
    private bool IsSomeoneAtIt => HasBeenHere(ForSeeing);

    // Gone for longer than this, they are not waited for, and what they come back to is made ready anew.
    private static readonly TimeSpan Lately = TimeSpan.FromMinutes(20);
    // Windows has enough to do when they have just signed in, and Windfall begins with it.
    private static readonly TimeSpan UntilCalm = TimeSpan.FromMinutes(1);
    private readonly long _began = Environment.TickCount64;
    private bool _hasGone = true;

    /// <summary>Starting the assistant takes several seconds, and the first thing they ask when they have come would have to wait for it. Not for those who have not asked anything for days.</summary>
    private void BeReadyForThem()
    {
        if (!HasBeenHere(Lately)) _hasGone = true;
        else if (_hasGone && IsSomeoneAtIt && Environment.TickCount64 - _began > UntilCalm.TotalMilliseconds)
        {
            _hasGone = false;
            _ = Task.Run(() => { if (DateTime.UtcNow - _audit.LastWritten < TimeSpan.FromDays(3) && ComputerFacts.HasRoomToSpare) _assistant.GetReady(); });
        }
    }

    private void SeeWhatIsDue()
    {
        BeReadyForThem();
        var now = DateTime.Now;
        var due = _later.Due(now);
        foreach (var what in due.Where(a => !a.IsWork))
            // The sound comes at the time, also in the middle of something. The words wait until they can be read.
            if (_ringing.TryAdd((what.Id, what.Next), false) && now - what.Next < AsGoodAsNow && !_inputGuard.IsEmergencyStopped) PlaySound("Notification.Reminder", 0, Alias | DoNotWait | OrNothing);
        foreach (var gone in _ringing.Keys.Where(k => due.All(a => (a.Id, a.Next) != k)).ToArray()) _ringing.Remove(gone);

        var up = _capsule.UpFor;
        if (_card is { } card)
        {
            // Seen when somebody has closed it, or has been at the computer for a while since it came. Otherwise it is shown once more when they come.
            var isUp = ReferenceEquals(_capsule.Topic, card);
            var isWithIt = isUp && up is { } time && HasBeenHere(time + ForSeeing);
            _seenFor = isWithIt ? _seenFor + 1 : 0;
            var isSeen = _capsule.IsClosed(card) || _seenFor > ForSeeing.TotalSeconds;
            if (isSeen) card.Seen();
            if (isSeen || !isUp) _card = null;
        }
        if (IsInTheMiddle) return;

        var reminders = due.Where(a => _ringing.TryGetValue((a.Id, a.Next), out var isShown) && (!isShown || (IsSomeoneAtIt && _card is null))).ToArray();
        // Nothing comes over what somebody may be reading, except more reminders on the same card.
        var isFree = up is null || up > ForReading;
        if (reminders.Length > 0) { if (isFree || _card is { IsReminders: true }) ShowReminders([.. due.Where(a => _ringing.ContainsKey((a.Id, a.Next)))], now); }
        else if (!isFree) return;
        else if (IsSomeoneAtIt && !_justArranged.IsEmpty) ShowArranged(null);
        // Whoever waits for what they have just begun touches nothing, and gets to see it at once. If they had gone after all, it is shown once more when they come.
        else if (_card is null && _later.Untold is { Count: > 0 } untold && (IsSomeoneAtIt || (untold[^1].At > _toldAt && IsSomeoneHere))) Tell(untold);
        else if (!_voice.IsSessionActive && _doing is null or { IsCompleted: true } && due.FirstOrDefault(a => a.IsWork) is { } work) BeginArranged(work, now);
    }

    /// <summary>All that nobody has seen yet, together.</summary>
    private void ShowReminders(IReadOnlyList<Arranged> all, DateTime now)
    {
        // Not aloud into a film, a game or something they are showing to others.
        var isNew = all.Where(a => !_ringing[(a.Id, a.Next)]).ToArray();
        if (isNew.Length > 0 && _tts.Enabled && !FullScreen.IsShown) _tts.SpeakAsync(string.Join(". ", isNew.Select(a => a.Text)));
        foreach (var what in isNew) LogLater("reminded", what, now - what.Next > AsGoodAsNow ? "late" : "");
        foreach (var what in all) _ringing[(what.Id, what.Next)] = true;
        string Line(Arranged a) => now - a.Next > AsGoodAsNow ? $"{a.Was(now)}: {a.Text}" : a.Text;
        (_seenFor, _card) = (0, new Card(true, () =>
        {
            foreach (var what in all) { _later.Done(what, DateTime.Now); _ringing.Remove((what.Id, what.Next)); }
        }));
        _capsule.Answer(all.Count == 1 ? "Reminder" : "Reminders", string.Join('\n', all.Select(Line)), WithButton, ("In 10 minutes", () =>
        {
            foreach (var what in all) { _later.Done(what, DateTime.Now); _later.Again(what, DateTime.Now.AddMinutes(10)); }
            Say(Face.Done, "In 10 minutes");
        }), _card);
    }

    /// <summary>What was arranged or taken away, all of it, with a way back. A page that was read may have had a part in what the assistant did.</summary>
    /// <param name="answer">What the assistant said, when it has just answered.</param>
    private bool ShowArranged(string? answer, Action? alsoBack = null)
    {
        var all = new List<(Arranged What, bool IsGone)>();
        while (_justArranged.TryDequeue(out var one)) all.Add(one);
        if (all.Count == 0) return false;
        var now = DateTime.Now;
        string Title((Arranged What, bool IsGone) one) => one.IsGone ? "Taken away" : $"{(one.What.IsWork ? "To be done" : "Reminder")}: {one.What.When(now)}";
        var body = string.Join('\n', all.Select(a => all.Count == 1 ? a.What.Text : $"{Title(a)}: {a.What.Text}"));
        _ = Dispatcher.BeginInvoke(() => _capsule.Answer(all.Count == 1 ? Title(all[0]) : "Arranged", string.IsNullOrWhiteSpace(answer) ? body : $"{answer}\n\n{body}", all.Exists(a => a.What.IsWork) ? ForReading : TimeSpan.FromSeconds(12), ("Undo", () =>
        {
            foreach (var (what, isGone) in all)
            {
                if (isGone) _later.PutBack(what);
                else if (_later.Remove(what.Id) is null) continue;
                LogLater(isGone ? "arranged" : "arranged_removed", what, "undone");
            }
            alsoBack?.Invoke();
            Say(Face.Done, "Undone");
        })));
        return true;
    }

    /// <summary>What came of things while nobody was there: together, except what there is something left of.</summary>
    private void Tell(IReadOnlyList<Untold> untold)
    {
        var all = untold[0].Rest is not null ? [untold[0]] : untold.TakeWhile(u => u.Rest is null).ToArray();
        (string, Action)? doIt = null;
        _toldAt = DateTime.Now;
        (_seenFor, _card) = (0, new Card(false, () => { foreach (var told in all) _later.Told(told); }));
        if (all is [var one])
        {
            if (one.Rest is { } rest) doIt = ("Do it now", () =>
            {
                var again = _later.Again(rest, DateTime.Now);
                if (one.IsBegun) _begunBefore[again.Id] = (1, one.Text);
                // At once, also while Windfall listens. When something else is being done, it comes after that.
                if (!IsInTheMiddle && _doing is null or { IsCompleted: true }) BeginArranged(again, DateTime.Now);
            });
            else _hasAsked = _isOpen = Questions.IsAsked(one.Text);
            // It can be shown again to somebody who had gone, and is not told aloud twice.
            if (_tts.Enabled && !FullScreen.IsShown && _toldAloud != one) _tts.SpeakAsync(AnswerLinks.Read(one.Text));
            _toldAloud = one;
            _voice.KeepAwake();
            _capsule.Answer(one.Title, one.Text, doIt is null ? ForReading : WithButton, doIt, _card);
        }
        else _capsule.Answer("While you were away", string.Join("\n\n", all.Select(u => $"{u.At.ToString("HH:mm", System.Globalization.CultureInfo.InvariantCulture)} {u.Title}\n{u.Text}")), ForReading, null, _card);
    }

    /// <summary>Does it as if it had been asked for just now. Nothing else is going on.</summary>
    private void BeginArranged(Arranged what, DateTime now)
    {
        var why = _safetyMode == SafetyMode.DryRun ? "Windfall is set to do nothing now" : now - what.Next > TooLate ? "the time had passed" : null;
        if (why is not null)
        {
            _later.Done(what, now);
            LogLater("arranged_not_done", what, why);
            _later.Keep(new Untold(now, $"Not done, {why}", $"{what.Was(now)}: {what.Asked}", _safetyMode == SafetyMode.DryRun ? null : what));
            return;
        }
        _begunBefore.Remove(what.Id, out var before);
        var (times, came) = before;
        // Better not done than done twice, should Windfall be closed in the middle of it.
        _later.Done(what, now);
        LogLater("arranged_begun", what, times > 0 ? "again" : "");
        // Nobody is stopping anything now, and what was stopped earlier has nothing to do with this.
        _inputGuard.ResetSafetyLatches();
        NewRequest();
        _askedMeanwhile = null;
        _spokenLanguage = SpokenLanguage.Detect(what.Asked, _spokenLanguage, UserLanguages.InWindows.Languages);
        _oneBegins.Said.Replace(what.Said);
        _spokenOf = _jobs.Latest;
        _doing = DoAsync();

        async Task DoAsync()
        {
            var ended = await Task.Run(() => AskAssistantAsync(PlainWords.Short(what.Text, 200), _worldModel.Fresh(false), arranged: (what, came)));
            if (ended is HowItEnded.Answered or HowItEnded.Stopped) return;
            // What they said instead may have been to leave it, so it is not begun again without them.
            if (ended == HowItEnded.Replaced) Hold(what, "This was put aside when you asked for something else.", isLeft: true);
            // The computer has just woken and is not on the net yet, perhaps. It stands in the list again meanwhile, where it can be taken away.
            else if (times + 1 < Tries && !what.IsLeft) _begunBefore[_later.Again(what, DateTime.Now.AddSeconds(90)).Id] = (times + 1, came ?? "");
            else Hold(what, $"This could not be done. {_whyNot}", isLeft: true);
        }
    }

    /// <summary>What came of something that was arranged. It waits until there is somebody to read it.</summary>
    // It is written down, for Windows may have started again before they are back. A password it read out to them is not.
    private void Hold(Arranged what, string text, bool isLeft = false) => _later.Keep(new Untold(DateTime.Now, PlainWords.Short(what.Asked, 90),
        text.Length > 0 && !SecretFields.MayHold(text) ? text : isLeft ? "This needs your yes, and you were away." : "It is done.", isLeft ? what : null, isLeft));

    private void LogLater(string action, Arranged what, string how) => _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, action, _safetyMode.ToString(), "", "", what.Text, true, how));

    private IpcResponse Arrange(IpcRequest req)
    {
        // The work in the background and assistants in programs of their own have not been asked by the user to arrange anything.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can arrange something for later.");
        string? Given(string name) => req.Params?[name] is JsonValue v && v.TryGetValue<string>(out var text) ? text : null;
        var now = DateTime.Now;
        // What was arranged before is being done, and the user has said nothing since.
        var byItself = Volatile.Read(ref _work)?.Arranged is { IsLeft: false } before && SaidNow().SequenceEqual(before.Said) ? before : null;
        switch (Given("action"))
        {
            case "set":
                if (byItself is not null) return new IpcResponse(req.Id, false, null, "What you do now was arranged before, and nothing new is arranged by itself. What comes again comes again without you.");
                if (_safetyMode == SafetyMode.DryRun) { _saidNo = true; return new IpcResponse(req.Id, false, null, AssistantPrompt.OnlyTells); }
                var (made, problem) = _later.Set(Given("kind") == "do", Given("text"), Given("at"), Given("every"), SaidNow(), now);
                if (made is null) return new IpcResponse(req.Id, false, null, problem);
                LogLater("arranged", made, made.When(now));
                _justArranged.Enqueue((made, false));
                _lastDone = (made.When(now), true);
                return new IpcResponse(req.Id, true, new JsonObject { ["arranged"] = Tell(made), ["problem"] = problem });
            case "remove":
                var id = req.Params?["id"] is JsonValue number && number.TryGetValue<int>(out var n) ? n : 0;
                // "Until the parcel has come" is for the one itself to see to.
                if (byItself is not null && byItself.Id != id && byItself.Of != id) return new IpcResponse(req.Id, false, null, "What you do now was arranged before, and only that can be taken away by itself.");
                if (_later.Remove(id) is not { } gone) return new IpcResponse(req.Id, false, null, $"There is nothing with id {id}. Use list.");
                LogLater("arranged_removed", gone, "");
                if (byItself is null) _justArranged.Enqueue((gone, true));
                _lastDone = ($"Taken away: {PlainWords.Short(gone.Text, 60)}", true);
                return new IpcResponse(req.Id, true, new JsonObject { ["removed"] = Tell(gone) });
            case "list":
                return new IpcResponse(req.Id, true, new JsonObject { ["now"] = now.ToString("dddd yyyy-MM-dd HH:mm", System.Globalization.CultureInfo.InvariantCulture), ["arranged"] = new JsonArray([.. _later.All.Select(a => (JsonNode)Tell(a))]) });
            default:
                return new IpcResponse(req.Id, false, null, "action is set, list or remove.");
        }

        static JsonObject Tell(Arranged a) => new() { ["id"] = a.Id, ["kind"] = a.IsWork ? "do" : "remind", ["text"] = a.Text, ["next"] = a.Next.ToString("dddd yyyy-MM-dd HH:mm:ss", System.Globalization.CultureInfo.InvariantCulture), ["every"] = a.Every };
    }

    /// <summary>What is coming up, in the menu of the icon. Pressing one takes it away.</summary>
    private void ShowComingUp()
    {
        var all = _later.All;
        _laterItem.Visible = all.Count > 0;
        _laterItem.Text = $"Coming up ({all.Count})";
        _laterItem.DropDownItems.Clear();
        foreach (var what in all)
            _laterItem.DropDownItems.Add(new Forms.ToolStripMenuItem(PlainWords.Short($"{what.When(DateTime.Now)}: {what.Text}", 90).Replace("&", "&&"), null, (_, _) =>
            {
                if (_later.Remove(what.Id) is not { } gone) return;
                LogLater("arranged_removed", gone, "in the menu");
                Say(Face.Done, $"Taken away: {PlainWords.Short(gone.Text, 60)}", ("Undo", () => { _later.PutBack(gone); Say(Face.Done, "It is back"); }));
            }) { ToolTipText = "Click to take it away" });
    }

    private const uint DoNotWait = 0x1, OrNothing = 0x2, Alias = 0x10000;

    [DllImport("winmm.dll", EntryPoint = "PlaySoundW", CharSet = CharSet.Unicode)]
    private static extern bool PlaySound(string sound, nint module, uint how);
}
