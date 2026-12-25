using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Native.Win32;
using Forms = System.Windows.Forms;

namespace Windfall.Daemon;

/// <summary>Reminders, and what the user wants done at a time to come. A reminder needs no assistant once it has been arranged.</summary>
public partial class App
{
    // Later than this it is not done by itself: what was wanted in the morning may be of no use in the night.
    private static readonly TimeSpan TooLate = TimeSpan.FromHours(12), AsGoodAsNow = TimeSpan.FromMinutes(2);

    private LaterStore _later = null!;
    private System.Threading.Timer? _clock;
    // What is being told or done now.
    private readonly HashSet<int> _inHand = [];

    /// <summary>How a request ended.</summary>
    private enum HowItEnded { Answered, Stopped, Replaced, Failed }

    private void SetUpLater()
    {
        _later = new LaterStore(WindfallPaths.LaterPath);
        // A little after the start, when what is said can be heard.
        _clock = new System.Threading.Timer(_ => SeeWhatIsDue(), null, TimeSpan.FromSeconds(8), TimeSpan.FromSeconds(1));
    }

    private void SeeWhatIsDue()
    {
        foreach (var what in _later.Due(DateTime.Now))
        {
            lock (_inHand) if (!_inHand.Add(what.Id)) continue;
            _ = Task.Run(async () =>
            {
                try { await (what.IsWork ? DoArrangedAsync(what) : RemindAsync(what)); }
                finally { lock (_inHand) _inHand.Remove(what.Id); }
            });
        }
    }

    // While Windfall is stopped nothing it says is shown, and nothing is begun.
    private bool IsInTheMiddle => _inputGuard.IsEmergencyStopped || _assistant.IsBusy || _dictation.IsActive || Volatile.Read(ref _routine) is not null || _visualState is AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode;

    private static async Task UntilAsync(Func<bool> isSo) { while (!isSo()) await Task.Delay(500); }

    /// <summary>Tells it at its time, and once more when they come back if nobody was there. Until somebody has seen it, it is not over.</summary>
    private async Task RemindAsync(Arranged what)
    {
        var isLate = DateTime.Now - what.Next > AsGoodAsNow;
        LogLater("reminded", what, isLate ? "late" : "");
        if (isLate) await UntilAsync(() => IsSomeoneHere);
        PlaySound("Notification.Reminder", 0, Alias | DoNotWait | OrNothing);
        // Not aloud into a film, a game or something they are showing to others.
        if (_tts.Enabled && !_dictation.IsActive && !FullScreen.IsShown) _tts.SpeakAsync(what.Text);
        await UntilAsync(() => !IsInTheMiddle);
        ShowReminder(what, isLate);
        if (!IsSomeoneHere)
        {
            await UntilAsync(() => IsSomeoneHere && !IsInTheMiddle);
            ShowReminder(what, DateTime.Now - what.Next > AsGoodAsNow);
        }
        _later.Done(what, DateTime.Now);
    }

    private void ShowReminder(Arranged what, bool isLate) => Dispatcher.BeginInvoke(() => _capsule.Answer(isLate ? $"Reminder, {what.Next:HH:mm}" : "Reminder", what.Text, TimeSpan.FromSeconds(60), ("In 10 minutes", () =>
    {
        _later.Set(false, what.Text, "+10 minutes", null, what.Said, DateTime.Now);
        Say(Face.Done, "In 10 minutes");
    })));

    /// <summary>Does it as if it had been asked for just now, when nothing else is going on.</summary>
    private async Task DoArrangedAsync(Arranged what)
    {
        if (_safetyMode == SafetyMode.DryRun || DateTime.Now - what.Next > TooLate)
        {
            var why = _safetyMode == SafetyMode.DryRun ? "Windfall is set to do nothing now" : "the computer was off";
            await UntilAsync(() => IsSomeoneHere && !IsInTheMiddle);
            _later.Done(what, DateTime.Now);
            LogLater("arranged_not_done", what, why);
            _ = Dispatcher.BeginInvoke(() => _capsule.Answer($"Not done, {why}", $"{what.Next:d MMM HH:mm}: {what.Text}", TimeSpan.FromSeconds(30),
                _safetyMode == SafetyMode.DryRun ? null : ("Do it now", () => _later.Set(true, what.Text, "+1 seconds", null, what.Said, DateTime.Now))));
            return;
        }
        // Not into something they are saying or having done. A computer that has just woken is not on the net yet.
        await UntilAsync(() => !IsInTheMiddle && !_voice.IsSessionActive);
        for (var i = 0; i < 60 && !NetworkInterface.GetIsNetworkAvailable(); i++) await Task.Delay(1000);
        // Better not done than done twice, should Windfall be closed in the middle of it.
        _later.Done(what, DateTime.Now);
        LogLater("arranged_begun", what, "");
        for (var time = 0; time < 3; time++)
        {
            lock (_said) { _said.Clear(); _said.AddRange(what.Said); }
            if (await AskAssistantAsync(PlainWords.Short(what.Text, 200), _worldModel.Fresh(false), arranged: (what, IsAgain: time > 0)) != HowItEnded.Replaced) return;
            // They wanted something else done first.
            await Task.Delay(3000);
            await UntilAsync(() => !IsInTheMiddle && !_voice.IsSessionActive);
        }
    }

    private void LogLater(string action, Arranged what, string how) => _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, action, _safetyMode.ToString(), "", "", what.Text, true, how));

    private IpcResponse Arrange(IpcRequest req)
    {
        // Any program running as the user can write to this pipe, and none of them may arrange something in the user's name.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can arrange something for later.");
        string? Given(string name) => req.Params?[name] is JsonValue v && v.TryGetValue<string>(out var text) ? text : null;
        var now = DateTime.Now;
        switch (Given("action"))
        {
            case "set":
                if (Volatile.Read(ref _work) is { Arranged: { } before } && SaidNow().SequenceEqual(before)) return new IpcResponse(req.Id, false, null, "What you do now was arranged before, and nothing new is arranged by itself. What comes again comes again without you.");
                if (_safetyMode == SafetyMode.DryRun) { _saidNo = true; return new IpcResponse(req.Id, false, null, AssistantPrompt.OnlyTells); }
                var (made, problem) = _later.Set(Given("kind") == "do", Given("text"), Given("at"), Given("every"), SaidNow(), now);
                if (made is null) return new IpcResponse(req.Id, false, null, problem);
                LogLater("arranged", made, made.When(now));
                _lastDone = (made.When(now), true);
                return new IpcResponse(req.Id, true, new JsonObject { ["arranged"] = Tell(made), ["problem"] = problem });
            case "remove":
                var id = req.Params?["id"] is JsonValue number && number.TryGetValue<int>(out var n) ? n : 0;
                if (_later.Remove(id) is not { } gone) return new IpcResponse(req.Id, false, null, $"There is nothing with id {id}. Use list.");
                LogLater("arranged_removed", gone, "");
                _lastDone = ($"Taken away: {PlainWords.Short(gone.Text, 60)}", true);
                return new IpcResponse(req.Id, true, new JsonObject { ["removed"] = Tell(gone) });
            case "list":
                return new IpcResponse(req.Id, true, new JsonObject { ["now"] = now.ToString("dddd yyyy-MM-dd HH:mm", System.Globalization.CultureInfo.InvariantCulture), ["arranged"] = new JsonArray([.. _later.All.Select(a => (JsonNode)Tell(a))]) });
            default:
                return new IpcResponse(req.Id, false, null, "action is set, list or remove.");
        }

        JsonObject Tell(Arranged a) => new() { ["id"] = a.Id, ["kind"] = a.IsWork ? "do" : "remind", ["text"] = a.Text, ["next"] = a.Next.ToString("dddd yyyy-MM-dd HH:mm:ss", System.Globalization.CultureInfo.InvariantCulture), ["every"] = a.Every };
    }

    /// <summary>What is coming up, in the menu of the icon. Pressing one takes it away.</summary>
    private void ShowComingUp()
    {
        var all = _later.All;
        _laterItem.Visible = all.Count > 0;
        _laterItem.Text = $"Coming up ({all.Count})";
        _laterItem.DropDownItems.Clear();
        foreach (var what in all.Take(20))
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
