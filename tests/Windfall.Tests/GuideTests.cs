using System.Text.Json.Nodes;
using System.Windows;
using Windfall.Core.Assistants;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Daemon.UI;
using Xunit;
using Now = Windfall.Core.Assistants.GuidedStep.Now;

namespace Windfall.Tests;

/// <summary>Showing somebody how something is done, one step at a time, and going on when they have done it.</summary>
public sealed class GuidedStepTests
{
    private static readonly GuidedControl Button = new(new ScreenRect(10, 10, 80, 30));
    private static readonly GuidedControl Field = Button with { IsField = true, Text = 1 };

    [Fact]
    public void TheRing_IsAwayWhileTheControlCannotBeSeen_AndComesBack()
    {
        var step = new GuidedStep();
        Assert.Equal(Now.Shown, step.Look(Button, 0));
        Assert.Equal(Now.Hidden, step.Look(Button with { IsInSight = false }, 60_000));
        Assert.Equal(Now.Shown, step.Look(Button, 60_400));
    }

    [Fact]
    public void WhatIsGoneForGood_IsDone_AndNotWhatIsGoneForAMoment()
    {
        var step = new GuidedStep();
        var gone = Button with { IsThere = false };
        Assert.Equal(Now.Hidden, step.Look(gone, 0));
        Assert.Equal(Now.Hidden, step.Look(gone, 800));
        Assert.Equal(Now.Shown, step.Look(Button, 1100));
        Assert.Equal(Now.Hidden, step.Look(gone, 1500));
        Assert.Equal(Now.Done, step.Look(gone, 2800));
    }

    [Fact]
    public void AField_IsDoneWhenTheyHaveWrittenInItAndLeftIt()
    {
        var step = new GuidedStep();
        var writing = Field with { HasKeyboard = true };
        Assert.False(GuidedStep.IsDoneByPress(Field));
        Assert.True(GuidedStep.IsDoneByPress(Button));
        Assert.True(GuidedStep.IsDoneByPress(null));
        Assert.Equal(Now.Shown, step.Look(Field, 0));
        // Going there and thinking about it is not writing.
        Assert.Equal(Now.Shown, step.Look(writing, 30_000));
        Assert.Equal(Now.Shown, step.Look(writing with { Text = 2 }, 30_400));
        Assert.Equal(Now.Shown, step.Look(writing with { Text = 3 }, 33_000));
        Assert.Equal(Now.Shown, step.Look(writing with { Text = 3 }, 37_000));
        Assert.Equal(Now.Done, step.Look(writing with { Text = 3 }, 38_100));

        var left = new GuidedStep();
        left.Look(Field, 0);
        left.Look(writing with { Text = 2 }, 400);
        Assert.Equal(Now.Done, left.Look(Field with { Text = 2 }, 800));
        // What stood there from the beginning is not theirs.
        var kept = new GuidedStep();
        kept.Look(writing with { Text = 5 }, 0);
        Assert.Equal(Now.Shown, kept.Look(Field with { Text = 5 }, 9_000));
    }

    [Fact]
    public void WhatChangesByItself_IsNotTheirDoing()
    {
        var step = new GuidedStep();
        var gone = Button with { IsThere = false };
        step.Look(gone, 0, hasActed: false);
        Assert.Equal(Now.Hidden, step.Look(gone, 60_000, hasActed: false));
        Assert.Equal(Now.Done, step.Look(gone, 60_400));

        // A page that goes on filling a field in, or a program that does not say for a moment what is in it.
        var field = new GuidedStep();
        field.Look(Field, 0, hasActed: false);
        Assert.Equal(Now.Shown, field.Look(Field with { Text = 2 }, 400, hasActed: false));
        var silent = new GuidedStep();
        silent.Look(Field, 0);
        Assert.Equal(Now.Shown, silent.Look(Field with { Text = null }, 400));
        Assert.Equal(Now.Shown, silent.Look(Field, 800));
        var late = new GuidedStep();
        late.Look(Field with { Text = null }, 0);
        Assert.Equal(Now.Shown, late.Look(Field with { Text = 4 }, 9_000));
        Assert.Equal(Now.Shown, late.Look(Field with { Text = 4 }, 18_000));
    }

    [Fact]
    public void ANumberIsEnough_ToPointSomethingOut()
    {
        var guide = IpcSerializer.FromNode<OverlayGuideRequest>(JsonNode.Parse("""{"moreToCome":true,"annotations":[{"elementId":12,"label":"Press File"}]}"""));
        Assert.True(guide!.MoreToCome);
        Assert.Equal((12, "Press File", OverlayAnnotationKind.Ring, true), (guide.Annotations[0].ElementId, guide.Annotations[0].Label, guide.Annotations[0].Kind, guide.Annotations[0].Bounds.IsEmpty));
    }

    [Fact]
    public void TheAssistant_IsToldThatTheyDidIt_AndThatNobodySaidAnything()
    {
        var told = AssistantPrompt.Shown("show me how to add a layer", "Press \"File\"\nnow");
        Assert.StartsWith("The user said nothing now.", told);
        Assert.Contains("not from the person", told);
        Assert.Contains("show me how to add a layer", told);
        Assert.DoesNotContain('\n', told);
        Assert.Contains("next step", AssistantPrompt.Shown("x", null));
    }
}

public sealed partial class CapsuleOnRealWindowTests
{
    private static OverlayAnnotation Step(string label, int? id = null, int x = 200) => new(OverlayAnnotationKind.Ring, new ScreenRect(x, 200, 80, 30), label, ElementId: id);

    [Fact]
    public Task AGuide_TellsWhenTheyHaveDoneAStep_AndIfThereIsMore() => OnScreen(async _ =>
    {
        var overlay = new OverlayWindow();
        var (told, ended) = (new List<(string, string, Action?)>(), new List<(bool, bool)>());
        overlay.StepChanged += (lead, text, next) => told.Add((lead, text, next));
        overlay.Ended += (isDone, guide) => ended.Add((isDone, guide.MoreToCome));
        try
        {
            overlay.Guide(new([Step("Press File") with { StepNumber = 2 }], MoreToCome: true));
            Assert.Equal(("Step 2", "Press File"), (told[^1].Item1, told[^1].Item2));
            overlay.NotifyPhysicalClick(900, 900);
            Assert.True(overlay.IsGuiding);
            overlay.NotifyPhysicalClick(240, 215);
            Assert.False(overlay.IsGuiding);
            Assert.Equal([(true, true)], ended);

            // Done with the keyboard, or in a way that cannot be seen, they say so themselves.
            overlay.Guide(new([Step("Hold Shift and draw")], MoreToCome: true));
            told[^1].Item3!();
            Assert.Equal((true, true), ended[^1]);

            // Only pointed out, there is nothing to go on to. It is there until they press it.
            overlay.Guide(new([Step("Here it is")]));
            Assert.Equal("", told[^1].Item1);
            Assert.Null(told[^1].Item3);
            overlay.NotifyPhysicalClick(900, 900);
            Assert.True(overlay.IsGuiding);
            overlay.NotifyPhysicalClick(240, 215);
            Assert.False(overlay.IsGuiding);
            Assert.Equal((true, false), ended[^1]);

            // Two places that are shown at once are both there until they are taken away.
            overlay.Guide(new([Step("Here"), Step("And here", x: 600)], AutoAdvanceSteps: false));
            overlay.NotifyPhysicalClick(240, 215);
            Assert.True(overlay.IsGuiding);
            overlay.Clear();
            Assert.Equal((false, false), ended[^1]);

            overlay.Guide(new([Step("One"), Step("Two", x: 600)]));
            Assert.Equal("1 of 2", told[^1].Item1);
            overlay.NotifyPhysicalClick(240, 215);
            Assert.Equal(("2 of 2", "Two"), (told[^1].Item1, told[^1].Item2));
            overlay.NotifyPhysicalClick(640, 215);
            Assert.Equal((true, false), ended[^1]);
        }
        finally { overlay.Close(); }
        await Task.CompletedTask;
    });

    [Theory]
    [InlineData("Press File")]
    [InlineData("For the dark mode of this page, click the three dots in the corner")]
    public Task TheButtonsOfAStep_StandBesideEachOther(string step) => OnScreen(async capsule =>
    {
        capsule.Say(Face.Guide, step, lead: "Step 1", help: ("Next", () => { }));
        Assert.True(await Until(() => IsSeen(capsule) && Find(capsule, "Second").ActualWidth > 0));
        System.Windows.Rect Place(string name) => Find(capsule, name).TransformToAncestor(capsule).TransformBounds(new(Find(capsule, name).RenderSize));
        Assert.True(Place("Second").Right <= Place("Trail").Left, $"Next {Place("Second")}, close {Place("Trail")}");
    });

    [Fact]
    public Task TheRing_GoesWithTheControl_AndTheStepIsOverWhenItIsGone() => OnScreen(async _ =>
    {
        var now = new GuidedControl(new ScreenRect(200, 200, 80, 30));
        var overlay = new OverlayWindow { Read = _ => now };
        var ended = new List<bool>();
        overlay.Ended += (isDone, _) => ended.Add(isDone);
        int Drawn() => ((System.Windows.Controls.Canvas)overlay.FindName("Sheet")).Children.Count;
        double Left() => System.Windows.Controls.Canvas.GetLeft(((System.Windows.Controls.Canvas)overlay.FindName("Sheet")).Children[0]);
        try
        {
            overlay.Guide(new([Step("Press File", id: 7)], MoreToCome: true));
            var at = Left();
            now = now with { Bounds = new ScreenRect(500, 200, 80, 30) };
            Assert.True(await Until(() => Drawn() > 0 && Left() > at + 100));
            now = now with { IsInSight = false };
            Assert.True(await Until(() => Drawn() == 0));
            // Nobody presses what is not shown.
            overlay.NotifyPhysicalClick(540, 215);
            Assert.True(overlay.IsGuiding);
            now = now with { IsInSight = true, IsField = true };
            Assert.True(await Until(() => Drawn() > 0));
            overlay.NotifyPhysicalClick(540, 215);
            Assert.True(overlay.IsGuiding);
            now = now with { IsThere = false };
            Assert.True(await Until(() => ended.Count == 1));
            Assert.True(ended[0]);
        }
        finally { overlay.Close(); }
    });

    [Fact]
    public Task AFieldPressedAtOnce_IsNotDone_AndAPlaceIsAwayWithItsWindow() => OnScreen(async _ =>
    {
        var field = new GuidedControl(new ScreenRect(200, 200, 80, 30), IsField: true, Text: 1);
        var (isUncovered, isGone, used) = (true, false, 0L);
        var overlay = new OverlayWindow
        {
            UsedAt = () => used,
            Read = step => step.ElementId is null ? new GuidedControl(step.Bounds, IsInSight: isUncovered) : field with { IsThere = !isGone }
        };
        int Drawn() => ((System.Windows.Controls.Canvas)overlay.FindName("Sheet")).Children.Count;
        try
        {
            overlay.Guide(new([Step("Write your name", id: 7)], MoreToCome: true), [field]);
            overlay.NotifyPhysicalClick(240, 215);
            Assert.True(overlay.IsGuiding);
            // The page is drawn anew, and nobody has touched anything.
            isGone = true;
            Assert.True(await Until(() => Drawn() == 0));
            await Task.Delay(1700);
            Assert.True(overlay.IsGuiding);
            used = Environment.TickCount64 + 1;
            Assert.True(await Until(() => !overlay.IsGuiding));

            overlay.Guide(new([Step("Draw here") with { Window = 5 }], MoreToCome: true));
            Assert.True(Drawn() > 0);
            isUncovered = false;
            Assert.True(await Until(() => Drawn() == 0));
            overlay.NotifyPhysicalClick(240, 215);
            Assert.True(overlay.IsGuiding);
            isUncovered = true;
            Assert.True(await Until(() => Drawn() > 0));
        }
        finally { overlay.Close(); }
    });

    [Theory]
    [InlineData(1, "October, about 168 mm", "1. October, about 168 mm")]
    [InlineData(1, "1. October, about 168 mm", "1. October, about 168 mm")]
    [InlineData(2, "2) April", "2. April")]
    [InlineData(2, "2026 was wet", "2. 2026 was wet")]
    [InlineData(1, "1.5 litres", "1. 1.5 litres")]
    [InlineData(3, " ", "3")]
    [InlineData(null, "1. The menu", "1. The menu")]
    [InlineData(null, null, null)]
    public void AMark_IsNumberedOnce(int? number, string? label, string? stands) => Assert.Equal(stands, OverlayWindow.Words(number, label));

    [Fact]
    public Task Next_IsThereWhenThereIsMoreToCome_AndAnAnswerLeavesTheGuideAlone() => OnScreen(async capsule =>
    {
        var (next, closed) = (0, new List<Face>());
        capsule.Dismissed += closed.Add;
        capsule.Say(Face.Guide, "Press File", lead: "Step 1");
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.False(Find(capsule, "Second").IsVisible);
        capsule.Say(Face.Guide, "Press File", stay: TimeSpan.FromMinutes(10), lead: "Step 1", help: ("Next", () => next++));
        Assert.True(await Until(() => Find(capsule, "Second").IsVisible));
        Assert.Equal("Next", Find(capsule, "Second").Content);
        Click(Find(capsule, "Second"));
        Assert.Equal(1, next);
        Assert.Empty(closed);

        capsule.Answer("What is that?", "It is the menu at the top.", TimeSpan.Zero);
        Assert.True(await Until(() => Find(capsule, "Trail").IsVisible));
        Click(Find(capsule, "Trail"));
        Assert.Equal([Face.Answer], closed);
    });
}
