using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Threading;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Daemon.UI;
using Xunit;

namespace Windfall.Tests;

/// <summary>When an assistant finishes a stuck routine another way, the saved routine is never rewritten silently: the user chooses "Save the new way?".</summary>
public sealed class RoutineHealingTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("windfall-routine-heal").FullName;
    private readonly MacroStore _store;

    public RoutineHealingTests() => _store = new MacroStore(_folder);

    [Fact]
    public void WhatIsSaidWhileTheWorkGoesOn_DoesNotPartItInTwo()
    {
        ActionStep Step(string name) => new(ActionKind.ClickSemantic, TargetName: name);
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Step("One")]);
        _store.NewRequest();
        _store.SameRequest();
        _store.RecordSuccessfulSteps([Step("Two")]);
        Assert.Equal(["One", "Two"], _store.LastSteps(isAskedFor: false).Select(s => s.TargetName));

        // Something was done for it already, so it was one after all.
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Step("Three")]);
        _store.SameRequest();
        Assert.Equal(["Three"], _store.LastSteps(isAskedFor: false).Select(s => s.TargetName));
    }

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    private static ActionStep Press(string name, int? id = null) =>
        new(ActionKind.InvokeOrClickId, ElementId: id, TargetName: name, Program: "OUTLOOK");

    [Fact]
    public void RescuedSteps_AreBuiltWithoutTouchingTheSavedRoutine()
    {
        var saved = _store.SaveMacro("Morgonrapport", "Old", ["Morgonrapport"], [Press("Öppna"), Press("Gammal knapp"), Press("Spara")]);

        // Routine runs step 1, gets stuck on step 2, and the assistant finishes with a different button.
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("Öppna", id: 12)]);
        var beforeRescue = _store.LastSteps(isAskedFor: false).Count;
        _store.RecordSuccessfulSteps([Press("Ny knapp", id: 34), Press("Spara", id: 35)]);

        var candidate = MacroStore.TryBuildUpdatedSteps(saved, _store.LastSteps(isAskedFor: false), beforeRescue);

        Assert.NotNull(candidate);
        Assert.Equal(["Öppna", "Ny knapp", "Spara"], candidate!.Select(s => s.TargetName));
        Assert.All(candidate!, s => Assert.Null(s.ElementId));
        Assert.All(candidate!, s => Assert.Null(s.WindowHandle));

        // The stored file on disk must still hold the original routine until the user explicitly opts in.
        Assert.Equal(["Öppna", "Gammal knapp", "Spara"], _store.MatchVoiceTrigger("Morgonrapport")!.Steps.Select(s => s.TargetName));
    }

    [Fact]
    public void NothingIsOffered_WhenAssistantDidNoNewStepsOrStepsAreUnchanged()
    {
        var saved = _store.SaveMacro("Morgonrapport", "Old", ["Morgonrapport"], [Press("Öppna"), Press("Spara")]);

        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("Öppna")]);
        var beforeRescue = _store.LastSteps(isAskedFor: false).Count;

        // No rescue steps executed at all.
        Assert.Null(MacroStore.TryBuildUpdatedSteps(saved, _store.LastSteps(isAskedFor: false), beforeRescue));

        // Assistant ended up running the exact same remaining step.
        _store.RecordSuccessfulSteps([Press("Spara", id: 9)]);
        Assert.Null(MacroStore.TryBuildUpdatedSteps(saved, _store.LastSteps(isAskedFor: false), beforeRescue));
    }

    [Fact]
    public void NothingIsOffered_ForParameterizedRoutinesOrNamelessCoordinateClicks()
    {
        var withParam = new MacroDefinition(
            "mail-person", "Send mail", "global", ["mail person"],
            [new MacroParameter("name", "Recipient")],
            [new ActionStep(ActionKind.TypeText, Text: "Hi {{name}}")],
            DateTimeOffset.UtcNow);
        Assert.Null(MacroStore.TryBuildUpdatedSteps(withParam, [new ActionStep(ActionKind.TypeText, Text: "Hi Anna")], 0));

        var saved = _store.SaveMacro("Morgonrapport", "Old", ["Morgonrapport"], [Press("Öppna")]);
        var xyStep = new ActionStep(ActionKind.ClickXy, X: 250, Y: 400);
        Assert.Null(MacroStore.TryBuildUpdatedSteps(saved, [Press("Öppna"), xyStep], 1));

        // Scroll with coordinates is allowed on replay, so it stays eligible.
        var scrollStep = new ActionStep(ActionKind.Scroll, X: 250, Y: 400, ScrollDelta: -240);
        var withScroll = MacroStore.TryBuildUpdatedSteps(saved, [Press("Öppna"), scrollStep], 1);
        Assert.NotNull(withScroll);
        Assert.Equal(2, withScroll!.Count);
    }

    [Fact]
    public void UpdateIfUnchanged_SavesOnOptIn_CanBeUndone_AndRefusesStaleOverwrite()
    {
        var original = _store.SaveMacro("Morgonrapport", "Old", ["Morgonrapport", "Daily report"], [Press("Öppna"), Press("Gammal")]);
        var newSteps = new[] { Press("Öppna"), Press("Ny knapp", id: 8) };

        var updated = _store.UpdateIfUnchanged(original, newSteps, PlainWords.Steps(newSteps));
        Assert.NotNull(updated);
        Assert.Equal(original.Name, updated!.Name);
        Assert.Equal(original.VoiceTriggers, updated.VoiceTriggers);
        Assert.Equal(["Öppna", "Ny knapp"], _store.MatchVoiceTrigger("Morgonrapport")!.Steps.Select(s => s.TargetName));
        Assert.Equal(["Öppna", "Ny knapp"], _store.MatchVoiceTrigger("Daily report")!.Steps.Select(s => s.TargetName));

        // A stale offer referencing the old version is ignored if the routine has already changed.
        Assert.Null(_store.UpdateIfUnchanged(original, [Press("Annat")], "Other"));
        Assert.Equal(["Öppna", "Ny knapp"], _store.MatchVoiceTrigger("Morgonrapport")!.Steps.Select(s => s.TargetName));

        // Undo puts the original routine back cleanly.
        Assert.True(_store.TakeBack(updated, original));
        Assert.Equal(["Öppna", "Gammal"], _store.MatchVoiceTrigger("Morgonrapport")!.Steps.Select(s => s.TargetName));
    }

    [Fact]
    public void ActivityLog_DescribesUpdatedRoutine()
    {
        var told = Activity.Tell(new AuditEntry(DateTimeOffset.UtcNow, "routine_updated", "TieredLive", "", "", "Morgonrapport", true));
        Assert.NotNull(told);
        Assert.Equal((ActivityKind.Done, "Morgonrapport", "Updated routine"), (told!.Kind, told.What, told.More));
    }

    [Fact]
    public Task CapsuleCard_OffersSaveTheNewWay_AndOnlySavesWhenClicked()
    {
        var done = new TaskCompletionSource();
        var thread = new Thread(() =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext());
            var capsule = new CapsuleWindow();
            Dispatcher.CurrentDispatcher.BeginInvoke(() => { _ = Run(); });
            Dispatcher.Run();

            async Task Run()
            {
                try
                {
                    await Task.Yield();
                    var savedCount = 0;

                    // Dismissing without clicking leaves the routine untouched.
                    capsule.Say(Face.Done, "Finished “Morgonrapport” another way. Press “Ny knapp”", help: ("Save the new way?", () => savedCount++));
                    var second = (Button)capsule.FindName("Second");
                    Assert.Equal("Save the new way?", second.Content);
                    Assert.Equal(Visibility.Visible, second.Visibility);
                    capsule.Dismiss();
                    Assert.Equal(0, savedCount);

                    // Explicitly clicking "Save the new way?" triggers the save once.
                    capsule.Say(Face.Done, "Finished “Morgonrapport” another way. Press “Ny knapp”", help: ("Save the new way?", () => savedCount++));
                    second.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
                    Assert.Equal(1, savedCount);

                    done.SetResult();
                }
                catch (Exception ex) { done.SetException(ex); }
                finally { capsule.Close(); Dispatcher.CurrentDispatcher.InvokeShutdown(); }
            }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return done.Task;
    }
}
