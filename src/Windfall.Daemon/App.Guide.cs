using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Daemon;

/// <summary>
/// Showing how something is done: the assistant points out one step, they do it themselves, and then it is told what is on the screen now
/// and points out the next. It waits for nobody meanwhile, so they can ask it things in between.
/// </summary>
public partial class App
{
    /// <param name="Asked">What they wanted to be shown, in their own words.</param>
    /// <param name="Steps">How many steps they have been shown.</param>
    private sealed record Lesson(string Asked, int Steps);

    // Each of them is a request to their assistant. Nothing that is learnt at one sitting takes more.
    private const int MostSteps = 30;

    private volatile Lesson? _lesson;
    private volatile string _askedNow = "";
    // Whether the assistant has been asked for the next step, and whether it has pointed something out since it was last asked anything.
    private volatile bool _isNextStep, _hasGuided;

    /// <param name="isOurs">False when it is another program that shows something: that one cannot be told how it goes.</param>
    private async Task<IpcResponse> GuideAsync(string id, OverlayGuideRequest guide, bool isOurs)
    {
        if (!isOurs) guide = guide with { MoreToCome = false };
        var before = isOurs ? _lesson : null;
        // What they ask about in the middle of it is shown, and then it goes on where it was.
        if (before is not null && !_isNextStep) guide = guide with { MoreToCome = true };
        // Asked about the step they are at, it shows that one again, or another one instead.
        var isInstead = before is not null && (_hasGuided || !_isNextStep);
        var soFar = before is null ? 0 : before.Steps - (isInstead ? 1 : 0);
        var steps = new List<OverlayAnnotation>();
        var seen = new List<GuidedControl?>();
        foreach (var step in guide.Annotations)
        {
            var place = step.Bounds;
            GuidedControl? control = null;
            var window = WindowEnumerator.InFront().ToInt64();
            if (step.ElementId is { } number)
            {
                control = ReadGuided(step);
                if (!control.IsThere) return No($"[{number}] is not on the screen any more. Look at the window again.");
                if (!control.IsInSight) return No($"[{number}] is out of sight. Bring it into view first, or point out what leads there.");
                place = control.Bounds;
            }
            else if (step.InPicture)
            {
                if (_capturer.Last is not { } picture) return No("There is no picture to go by. Take one of the window first, or give the number of a control in elementId.");
                window = picture.Window ?? window;
                var (from, to) = (picture.OnScreen(place.X, place.Y), picture.OnScreen(place.Right, place.Bottom));
                place = new ScreenRect(from.X, from.Y, to.X - from.X, to.Y - from.Y);
            }
            // Something beside the window in front, such as the taskbar, is in nobody's window.
            if (step.ElementId is null && !WindowEnumerator.GetAccurateWindowBounds(new nint(window)).Contains(place.CenterX, place.CenterY)) window = 0;
            if (place.IsEmpty) return No("Each annotation needs the number of a control in elementId, or bounds with a width and a height.");
            steps.Add(step with { Bounds = place, InPicture = false, Window = window == 0 ? null : window, StepNumber = before is not null || guide.MoreToCome ? soFar + steps.Count + 1 : step.StepNumber });
            seen.Add(control);
        }

        if (steps.Count > 0)
        {
            var asked = before is null ? _askedNow : _hasGuided || _isNextStep ? before.Asked : $"{before.Asked}. Then: {_askedNow}";
            _lesson = guide.MoreToCome || before is not null ? new Lesson(asked, soFar + steps.Count) : null;
            _hasGuided |= isOurs;
            _visualState = AgentVisualState.GuideMode;
        }
        await Dispatcher.InvokeAsync(() => _overlay.Guide(guide with { Annotations = steps }, seen)).Task;
        return new IpcResponse(id, true, new JsonObject
        {
            ["shown"] = steps.Count,
            ["next"] = guide.MoreToCome ? "End your turn now, without a word. You are told when they have done it." : "They see it now. Nothing more has to be said about it."
        });

        IpcResponse No(string why) => new(id, false, null, why);
    }

    /// <summary>What is pointed out, as it is now.</summary>
    private GuidedControl ReadGuided(OverlayAnnotation step)
    {
        // A place without a number is as it was, for as long as the window it is in can be seen there.
        if (step.ElementId is not { } number) return new GuidedControl(step.Bounds, IsInSight: step.Window is not { } its || IsUncovered(new nint(its), step.Bounds));
        var found = _registry.Check(number);
        if (found is not { State: ElementState.Present or ElementState.Changed, Now: { } now, Window: { } window }) return new GuidedControl(default, IsThere: false);
        var handle = new nint(window.Handle);
        // One can have become a private window meanwhile, and nothing is looked at there.
        if (WindowEnumerator.GetWindowInfo(handle, _config) is not { IsPrivacyExcluded: false }) return new GuidedControl(now.Bounds, IsInSight: false);
        var isInSight = !now.IsOffscreen && IsUncovered(handle, now.Bounds);
        if (now.ControlType is not ("Edit" or "Document") || RiskPolicyEngine.IsWebPage(now)) return new GuidedControl(now.Bounds, IsInSight: isInSight);
        // What is written in a field for a password or a card is not looked at. They press Next.
        var live = RiskPolicyEngine.IsPasswordTarget(now) || SecretFields.IsCardLabel(now.Name, now.AutomationId) ? null : _registry.GetHandle(number);
        return new GuidedControl(now.Bounds, IsInSight: isInSight, IsField: true, HasKeyboard: live?.Current.HasKeyboardFocus == true,
            Text: live is null ? null : LiveElementReader.ReadText(live, 2000, out _)?.GetHashCode());
    }

    /// <summary>Whether what is in the middle of <paramref name="place"/> is that window, and not another one that lies over it.</summary>
    private static bool IsUncovered(nint window, ScreenRect place)
    {
        var (x, y) = (place.CenterX, place.CenterY);
        if (!WindowEnumerator.GetAccurateWindowBounds(window).Contains(x, y)) return false;
        var front = WindowEnumerator.InFront();
        if (front == nint.Zero || front == window) return true;
        // A menu of the same program is a window of its own, and Windfall's own windows are in nobody's way for long.
        return OwnerOf(front) is var owner && (owner == Environment.ProcessId || owner == OwnerOf(window)) || !WindowEnumerator.GetAccurateWindowBounds(front).Contains(x, y);

        static uint OwnerOf(nint window) { NativeMethods.GetWindowThreadProcessId(window, out var owner); return owner; }
    }

    private void TellStep(string lead, string text, Action? goOn)
    {
        // Next is for what cannot be seen from here, such as something done with the keyboard.
        _capsule.Say(Face.Guide, text, stay: goOn is null ? null : TimeSpan.FromMinutes(10), lead: lead, help: goOn is null ? null : ("Next", goOn));
        if (_tts.Enabled) _tts.SpeakAsync(text);
    }

    private void GuideEnded(bool isDone, OverlayGuideRequest guide)
    {
        if (_visualState == AgentVisualState.GuideMode) _visualState = RestingState;
        var lesson = _lesson;
        // "Click here and choose Dark" is half done by the click, so the words are there for a little longer than the ring.
        if (isDone && lesson is null && guide is { MoreToCome: false, Annotations.Count: 1 })
        {
            if (_capsule.Face == Face.Guide) _capsule.Say(Face.Guide, _capsule.TextNow, stay: TimeSpan.FromSeconds(8));
            return;
        }
        if (_capsule.Face == Face.Guide) _capsule.Dismiss();
        if (isDone && guide.MoreToCome && lesson is { Steps: < MostSteps })
        {
            _ = Task.Run(() => GoOnShowingAsync(lesson, guide.Annotations[^1].Label));
            return;
        }
        _lesson = null;
        if (!isDone) return;
        if (guide.MoreToCome) _capsule.Say(Face.Notice, "That was a long way. Say “go on” to be shown the rest");
        else _capsule.Say(Face.Done, "That was the last step");
    }

    /// <summary>They would rather not be shown any more of it. The next step is not looked for then, or no longer.</summary>
    private void EndLesson()
    {
        if (Interlocked.Exchange(ref _lesson, null) is not null && !_overlay.IsGuiding && _isNextStep) _assistant.Cancel();
    }

    private async Task GoOnShowingAsync(Lesson lesson, string? step)
    {
        Say(Face.Working, "Looking for the next step");
        // It may still be ending its turn, when they were quick.
        for (var i = 0; i < 200 && _assistant.IsBusy && ReferenceEquals(_lesson, lesson); i++) await Task.Delay(100);
        await SettledAsync();
        // They have asked for something else, or stopped it.
        if (!ReferenceEquals(_lesson, lesson) || _assistant.IsBusy || _inputGuard.IsEmergencyStopped)
        {
            Interlocked.CompareExchange(ref _lesson, null, lesson);
            _ = Dispatcher.BeginInvoke(() => { if (_capsule.Face == Face.Working && Volatile.Read(ref _work) is null && !_assistant.IsBusy) _capsule.Say(Face.Rest); });
            return;
        }
        await AskAssistantAsync(lesson.Asked, _worldModel.ForceRefreshNow(), shown: AssistantPrompt.Shown(lesson.Asked, step));
        // It said that they are there, and pointed out nothing more.
        Interlocked.CompareExchange(ref _lesson, null, lesson);
    }

    /// <summary>What a press opens takes a moment to come, and a double press is two.</summary>
    private static async Task SettledAsync()
    {
        await Task.Delay(500);
        var (before, still) = (Front(), 0);
        for (var i = 0; i < 25 && still < 4; i++)
        {
            await Task.Delay(100);
            var now = Front();
            (before, still) = (now, now == before ? still + 1 : 0);
        }

        static (nint, string) Front() { var front = WindowEnumerator.InFront(); return (front, WindowEnumerator.GetWindowTitle(front)); }
    }
}
