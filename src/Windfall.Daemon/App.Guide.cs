using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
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

    private volatile Lesson? _lesson;
    private volatile string _askedNow = "";

    /// <param name="isOurs">False when it is another program that shows something: that one cannot be told how it goes.</param>
    private async Task<IpcResponse> GuideAsync(string id, OverlayGuideRequest guide, bool isOurs)
    {
        if (!isOurs) guide = guide with { MoreToCome = false };
        var before = isOurs ? _lesson : null;
        var steps = new List<OverlayAnnotation>();
        foreach (var step in guide.Annotations)
        {
            var place = step.Bounds;
            if (step.ElementId is { } number)
            {
                if (ReadGuided(number) is not { IsThere: true } control) return No($"[{number}] is not on the screen any more. Look at the window again.");
                if (!control.IsInSight) return No($"[{number}] is out of sight. Bring it into view first, or point out what leads there.");
                place = control.Bounds;
            }
            else if (step.InPicture && _capturer.Last is { } picture)
            {
                var (from, to) = (picture.OnScreen(place.X, place.Y), picture.OnScreen(place.Right, place.Bottom));
                place = new ScreenRect(from.X, from.Y, to.X - from.X, to.Y - from.Y);
            }
            if (place.IsEmpty) return No("Each annotation needs the number of a control in elementId, or bounds with a width and a height.");
            steps.Add(step with { Bounds = place, InPicture = false, StepNumber = before is not null || guide.MoreToCome ? (before?.Steps ?? 0) + steps.Count + 1 : step.StepNumber });
        }

        if (steps.Count > 0)
        {
            _lesson = guide.MoreToCome || before is not null ? new Lesson(before?.Asked ?? _askedNow, (before?.Steps ?? 0) + steps.Count) : null;
            _visualState = AgentVisualState.GuideMode;
        }
        await Dispatcher.InvokeAsync(() => _overlay.Guide(guide with { Annotations = steps })).Task;
        return new IpcResponse(id, true, new JsonObject
        {
            ["shown"] = steps.Count,
            ["next"] = guide.MoreToCome ? "End your turn now, without a word. You are told when they have done it." : "They see it now. Nothing more has to be said about it."
        });

        IpcResponse No(string why) => new(id, false, null, why);
    }

    /// <summary>A control that is pointed out, as it is now.</summary>
    private GuidedControl ReadGuided(int number)
    {
        var found = _registry.Check(number);
        if (found is not { State: ElementState.Present or ElementState.Changed, Now: { } now, Window: { } window }) return new GuidedControl(default, IsThere: false);
        var (x, y) = (now.Bounds.CenterX, now.Bounds.CenterY);
        var front = WindowEnumerator.InFront();
        // A menu of the same program is a window of its own, and Windfall's own windows are in nobody's way for long.
        var isInSight = !now.IsOffscreen && WindowEnumerator.GetAccurateWindowBounds(new nint(window.Handle)).Contains(x, y) &&
            (front == nint.Zero || front.ToInt64() == window.Handle || OwnerOf(front) is var owner && (owner == Environment.ProcessId || owner == window.ProcessId) ||
             !WindowEnumerator.GetAccurateWindowBounds(front).Contains(x, y));
        // What is written in a field for a password is not looked at. They press Next.
        if (now.ControlType is not ("Edit" or "Document")) return new GuidedControl(now.Bounds, IsInSight: isInSight);
        var live = now.IsPassword ? null : _registry.GetHandle(number);
        return new GuidedControl(now.Bounds, IsInSight: isInSight, IsField: true, HasKeyboard: live?.Current.HasKeyboardFocus == true,
            Text: live is null ? null : LiveElementReader.ReadText(live, 2000, out _)?.GetHashCode());

        static uint OwnerOf(nint window) { NativeMethods.GetWindowThreadProcessId(window, out var owner); return owner; }
    }

    private void TellStep(string lead, string text, Action? goOn)
    {
        // How far they have come can be seen from the button: it is there as long as there is more.
        _capsule.Say(Face.Guide, text, stay: goOn is null ? null : TimeSpan.FromMinutes(10), lead: lead, help: goOn is null ? null : ("Next", goOn));
        if (_tts.Enabled) _tts.SpeakAsync(text);
    }

    private void GuideEnded(bool isDone, OverlayGuideRequest guide)
    {
        if (_visualState == AgentVisualState.GuideMode) _visualState = RestingState;
        if (_capsule.Face == Face.Guide) _capsule.Dismiss();
        var lesson = _lesson;
        if (isDone && guide.MoreToCome && lesson is not null)
        {
            _ = Task.Run(() => GoOnShowingAsync(lesson, guide.Annotations[^1].Label));
            return;
        }
        _lesson = null;
        if (isDone) _capsule.Say(Face.Done, "That was the last step");
    }

    private async Task GoOnShowingAsync(Lesson lesson, string? step)
    {
        Say(Face.Working, "Looking for the next step");
        // It may still be ending its turn, when they were quick.
        for (var i = 0; i < 80 && _assistant.IsBusy; i++) await Task.Delay(100);
        await SettledAsync();
        // They have asked for something else, or stopped it.
        if (_lesson != lesson || _assistant.IsBusy || _inputGuard.IsEmergencyStopped) return;
        await AskAssistantAsync(lesson.Asked, _worldModel.ForceRefreshNow(), shown: AssistantPrompt.Shown(lesson.Asked, step));
        // It said that they are there, and pointed out nothing more.
        if (_lesson == lesson) _lesson = null;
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
