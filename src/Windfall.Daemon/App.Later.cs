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
    private static readonly TimeSpan TooLate = TimeSpan.FromHours(12), AsGoodAsNow = TimeSpan.FromMinutes(2), ForReading = TimeSpan.FromSeconds(30), ForSeeing = TimeSpan.FromSeconds(5);
    private const int Tries = 3;

    /// <summary>How a request ended.</summary>
    private enum HowItEnded { Answered, Stopped, Replaced, Failed }

    /// <summary>Something to tell when there is somebody to tell it to.</summary>
    private sealed record News(string Title, string Text, (string Label, Action Do)? Help = null, bool IsAnswer = false, Untold? Kept = null);

    private LaterStore _later = null!;
    private DispatcherTimer? _clock;

    // Only the thread of the windows touches these.
    // Reminders whose time has come and that nobody has seen yet, and whether each has been shown.
    private readonly Dictionary<int, bool> _ringing = [];
    private readonly Dictionary<int, int> _begunBefore = [];
    private Task? _doing;
    // Since when something that is to be read has been on the screen. 0 when nothing is.
    private long _readSinceMs;
    private volatile string? _whyNot;

    // The reminders that are on the screen.
    private volatile IReadOnlyList<Arranged>? _onCard;
    private readonly ConcurrentQueue<News> _held = new();
    // What the assistant has arranged or taken away and the user has not been shown yet. Windfall shows it itself, whatever the assistant says.
    private readonly ConcurrentQueue<(Arranged What, bool IsGone)> _justArranged = new();

    private void SetUpLater()
    {
        _later = new LaterStore(WindfallPaths.LaterPath);
        foreach (var untold in _later.Untold) _held.Enqueue(new News(untold.Asked, untold.Text, Kept: untold));
        _clock = new DispatcherTimer(TimeSpan.FromSeconds(1), DispatcherPriority.Normal, (_, _) => SeeWhatIsDue(), Dispatcher);
    }

    // While Windfall is stopped nothing it says is shown, and nothing is begun.
    private bool IsInTheMiddle => _inputGuard.IsEmergencyStopped || _assistant.IsBusy || _dictation.IsActive || Volatile.Read(ref _routine) is not null
        || _visualState is AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode;

    private void SeeWhatIsDue()
    {
        var now = DateTime.Now;
        var due = _later.Due(now);
        foreach (var what in due.Where(a => !a.IsWork))
            // The sound comes at the time, also in the middle of something. The words wait until they can be read.
            if (_ringing.TryAdd(what.Id, false) && now - what.Next < AsGoodAsNow && !_inputGuard.IsEmergencyStopped) PlaySound("Notification.Reminder", 0, Alias | DoNotWait | OrNothing);
        foreach (var id in _ringing.Keys.Where(id => due.All(a => a.Id != id)).ToArray()) _ringing.Remove(id);

        var isHere = IsSomeoneHere;
        if (_onCard is { } card)
        {
            // Somebody was there for long enough to read it, or closed it. Otherwise it is shown once more when they come.
            if (isHere && (_capsule.Face == Face.Rest || (_capsule.Face == Face.Answer && Environment.TickCount64 - _readSinceMs > ForSeeing.TotalMilliseconds)))
                foreach (var seen in card) { _later.Done(seen, now); _ringing.Remove(seen.Id); }
            if (_capsule.Face != Face.Answer) _onCard = null;
        }
        if (_capsule.Face is not (Face.Answer or Face.Guide)) _readSinceMs = 0;
        else if (_readSinceMs == 0) _readSinceMs = Environment.TickCount64;
        if (IsInTheMiddle) return;

        var reminders = due.Where(a => _ringing.TryGetValue(a.Id, out var isShown) && (!isShown || (isHere && _onCard is null))).ToArray();
        // Nothing comes over what somebody may be reading, except more reminders on the same card.
        var isFree = _readSinceMs == 0 || Environment.TickCount64 - _readSinceMs > ForReading.TotalMilliseconds;
        if (reminders.Length > 0) { if (isFree || _onCard is not null) ShowReminders([.. due.Where(a => _ringing.ContainsKey(a.Id))], now); }
        else if (!isFree) return;
        else if (!_justArranged.IsEmpty) ShowArranged(null);
        else if (isHere && !_held.IsEmpty) TellHeld();
        else if (!_voice.IsSessionActive && _doing is null or { IsCompleted: true } && due.FirstOrDefault(a => a.IsWork) is { } work) BeginArranged(work, now);
    }

    /// <summary>All that nobody has seen yet, together.</summary>
    private void ShowReminders(IReadOnlyList<Arranged> all, DateTime now)
    {
        // Not aloud into a film, a game or something they are showing to others.
        var isNew = all.Where(a => !_ringing[a.Id]).ToArray();
        if (isNew.Length > 0 && _tts.Enabled && !FullScreen.IsShown) _tts.SpeakAsync(string.Join(". ", isNew.Select(a => a.Text)));
        foreach (var what in isNew) LogLater("reminded", what, now - what.Next > AsGoodAsNow ? "late" : "");
        foreach (var what in all) _ringing[what.Id] = true;
        string Line(Arranged a) => now - a.Next > AsGoodAsNow ? $"{a.Was(now)}: {a.Text}" : a.Text;
        _capsule.Answer(all.Count == 1 ? "Reminder" : "Reminders", string.Join('\n', all.Select(Line)), TimeSpan.FromSeconds(60), ("In 10 minutes", () =>
        {
            foreach (var what in all) { _later.Done(what, DateTime.Now); _later.Again(what, DateTime.Now.AddMinutes(10)); }
            Say(Face.Done, "In 10 minutes");
        }));
        (_onCard, _readSinceMs) = (all, Environment.TickCount64);
    }

    /// <summary>What was arranged or taken away, all of it, with a way back. A page that was read may have had a part in what the assistant did.</summary>
    /// <param name="answer">What the assistant said, when it has just answered.</param>
    private bool ShowArranged(string? answer)
    {
        var all = new List<(Arranged What, bool IsGone)>();
        while (_justArranged.TryDequeue(out var one)) all.Add(one);
        if (all.Count == 0) return false;
        var now = DateTime.Now;
        string Title((Arranged What, bool IsGone) one) => one.IsGone ? "Taken away" : $"{(one.What.IsWork ? "To be done" : "Reminder")}: {one.What.When(now)}";
        var body = string.Join('\n', all.Select(a => all.Count == 1 ? a.What.Text : $"{Title(a)}: {a.What.Text}"));
        _ = Dispatcher.BeginInvoke(() => _capsule.Answer(all.Count == 1 ? Title(all[0]) : "Arranged", string.IsNullOrWhiteSpace(answer) ? body : $"{answer}\n\n{body}", TimeSpan.FromSeconds(12), ("Undo", () =>
        {
            foreach (var (what, isGone) in all)
            {
                if (isGone) _later.PutBack(what);
                else if (_later.Remove(what.Id) is null) continue;
                LogLater(isGone ? "arranged" : "arranged_removed", what, "undone");
            }
            Say(Face.Done, "Undone");
        })));
        return true;
    }

    /// <summary>What came of things while nobody was there, together, except what the user can do something about.</summary>
    private void TellHeld()
    {
        var all = new List<News>();
        while (_held.TryPeek(out var next) && (all.Count == 0 || (all[0].Help is null && next.Help is null)) && _held.TryDequeue(out var news)) all.Add(news);
        if (all.Count == 0) return;
        Tell(all.Count == 1 ? all[0] : new News("While you were away", string.Join("\n\n", all.Select(n => $"{n.Kept?.At.ToString("HH:mm ", System.Globalization.CultureInfo.InvariantCulture)}{n.Title}\n{n.Text}"))));
        foreach (var kept in all.Select(n => n.Kept).OfType<Untold>()) _later.Told(kept);
    }

    private void Tell(News news)
    {
        if (news.IsAnswer)
        {
            _hasAsked = _isOpen = Questions.IsAsked(news.Text);
            if (_tts.Enabled && !FullScreen.IsShown) _tts.SpeakAsync(news.Text);
            _voice.KeepAwake();
        }
        _capsule.Answer(news.Title, news.Text, ForReading, news.Help);
        (_onCard, _readSinceMs) = (null, Environment.TickCount64);
    }

    /// <summary>Does it as if it had been asked for just now. Nothing else is going on.</summary>
    private void BeginArranged(Arranged what, DateTime now)
    {
        (string, Action) doIt = ("Do it now", () => _later.Again(what, DateTime.Now));
        var why = _safetyMode == SafetyMode.DryRun ? "Windfall is set to do nothing now" : now - what.Next > TooLate ? "the time had passed" : null;
        if (why is not null)
        {
            _later.Done(what, now);
            LogLater("arranged_not_done", what, why);
            _held.Enqueue(new News($"Not done, {why}", $"{what.Was(now)}: {what.Asked}", _safetyMode == SafetyMode.DryRun ? null : doIt));
            return;
        }
        _begunBefore.Remove(what.Id, out var times);
        // Better not done than done twice, should Windfall be closed in the middle of it.
        _later.Done(what, now);
        LogLater("arranged_begun", what, times > 0 ? "again" : "");
        // Nobody is stopping anything now, and what was stopped earlier has nothing to do with this.
        _inputGuard.ResetSafetyLatches();
        NewRequest();
        lock (_said) { _said.Clear(); _said.AddRange(what.Said); }
        _doing = DoAsync();

        async Task DoAsync()
        {
            var ended = await Task.Run(() => AskAssistantAsync(PlainWords.Short(what.Text, 200), _worldModel.Fresh(false), arranged: (what, IsAgain: times > 0)));
            if (ended is HowItEnded.Answered or HowItEnded.Stopped) return;
            // What they said instead may have been to leave it, so it is not begun again without them.
            if (ended == HowItEnded.Replaced) Hold(what, "This was put aside when you asked for something else.", doIt);
            // The computer has just woken and is not on the net yet, perhaps. It stands in the list again meanwhile, where it can be taken away.
            else if (times + 1 < Tries) _begunBefore[_later.Again(what, DateTime.Now.AddSeconds(90)).Id] = times + 1;
            else Hold(what, $"This could not be done. {_whyNot}", doIt);
        }
    }

    /// <summary>What came of something that was arranged. It waits until there is somebody to read it.</summary>
    private void Hold(Arranged what, string text, (string Label, Action Do)? help = null)
    {
        var asked = PlainWords.Short(what.Asked, 90);
        _held.Enqueue(new News(asked, text, help, IsAnswer: help is null, _later.Keep(asked, text, DateTime.Now)));
    }

    /// <summary>Work that was arranged for a time when nobody is there waits for them with what it has to ask, or it would all be a no.</summary>
    private async Task UntilSomeoneIsHereAsync(CancellationToken ct)
    {
        if (Volatile.Read(ref _work)?.Arranged is null || IsSomeoneHere) return;
        using var _ = _timings.MeasureWaitingForUser();
        using var asking = _assistant.Asking();
        while (!IsSomeoneHere) await Task.Delay(500, ct);
    }

    private void LogLater(string action, Arranged what, string how) => _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, action, _safetyMode.ToString(), "", "", what.Text, true, how));

    private IpcResponse Arrange(IpcRequest req)
    {
        // Any program running as the user can write to this pipe, and none of them may arrange something in the user's name.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can arrange something for later.");
        string? Given(string name) => req.Params?[name] is JsonValue v && v.TryGetValue<string>(out var text) ? text : null;
        var now = DateTime.Now;
        // What was arranged before is being done, and the user has said nothing since.
        var byItself = Volatile.Read(ref _work)?.Arranged is { } before && SaidNow().SequenceEqual(before.Said) ? before : null;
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
                if (byItself is not null && byItself.Id != id) return new IpcResponse(req.Id, false, null, "What you do now was arranged before, and only that can be taken away by itself.");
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
