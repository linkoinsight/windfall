using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Undo;
using Windfall.Daemon.UI;
using static System.Environment;

namespace Windfall.Daemon;

/// <summary>Puts the user's files back as they were before the assistant changed them.</summary>
public partial class App
{
    private UndoStore _undo = null!;
    // Of what is going on now, and what became of it: for the one that talks, and for the work in the background.
    private volatile UndoTrail? _trail, _jobTrail;
    private Task<UndoRecord?> _isOver = Task.FromResult<UndoRecord?>(null), _jobIsOver = Task.FromResult<UndoRecord?>(null);
    // What "undo that" is about, and since when. With no record, something was done on the screen and to no file.
    private volatile Tuple<UndoRecord?, long>? _justDone;
    // When they last asked for something else. From there "undo that" is about that, and Ctrl+Z as it is everywhere.
    private long _movedOnMs;
    private int _isUndoing;
    // What the assistant is told of it with the next request.
    private string? _undone;
    // When they had used the mouse or the keyboard, and the keyboard, before they opened the line to write to Windfall in.
    private (long Used, long Typed) _handsBefore;

    private UndoTrail Follow(string title, string? own = null) => new(title, _undo.NewFolder(), [UserFolders.Downloads() ?? "", .. new[] { SpecialFolder.DesktopDirectory,
        SpecialFolder.MyDocuments, SpecialFolder.MyPictures, SpecialFolder.MyMusic, SpecialFolder.MyVideos }.Select(GetFolderPath)], own);

    private void FollowJob(Job job, StepSeen? step)
    {
        if (step is not null) _jobTrail?.Saw(step);
        else if (job.IsWorking) _jobTrail = Follow(job.Title, job.Folder);
        else if (_jobTrail is { } trail) (_jobIsOver, _jobTrail) = (EndAsync(trail, acted: false, job.State == JobState.Stopped ? DateTime.UtcNow : null), null);
    }

    /// <summary>Finds out what has changed, and remembers how to undo it.</summary>
    /// <param name="stopped">When it was stopped. What happens after that is not its doing any more.</param>
    private async Task<UndoRecord?> EndAsync(UndoTrail trail, bool acted, DateTime? stopped = null)
    {
        var (now, over, record) = (TickCount64, stopped ?? DateTime.UtcNow, (UndoRecord?)null);
        // What was stopped takes a moment to end.
        if (stopped is not null) await Task.Delay(1500);
        try { record = await Task.Run(() => trail.End(over)); }
        // Whatever goes wrong here, the answer they wait for is shown.
        catch (Exception ex) { _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "undo_unknown", _safetyMode.ToString(), "", "", "", false, ex.GetType().Name)); }
        if (record is { Changes.Count: > 0 }) _undo.Keep(record); else if (record is not null) _undo.Drop(record.Folder);
        if (record is { Changes.Count: 0, Left: 0, IsBlind: false }) record = null;
        if (record is not null || acted) _justDone = Tuple.Create(record, now);
        return record;
    }

    /// <returns>False when it was not about that, and what they said means what it always does.</returns>
    private async Task<bool> UndoesAsync(string said)
    {
        var (meaning, isSure) = SpokenCommands.WhatToUndo(said);
        var isWritten = _isWritten;
        // What is written has not been heard wrong.
        if (meaning is null || (!isSure && isWritten)) return false;
        // What was stopped a moment ago is still being looked at.
        await Task.WhenAny(Task.WhenAll(_isOver, _jobIsOver), Task.Delay(4000));
        var (used, typed) = isWritten ? _handsBefore : (_inputGuard.UsedAtMs, _inputGuard.TypedAtMs);
        var just = _justDone is { } it && it.Item2 >= Math.Max(typed, Math.Max(Volatile.Read(ref _movedOnMs), Volatile.Read(ref _dictatedMs))) ? it : null;
        // Only the assistant can put back what it did on the screen, and only as long as nobody else has done anything there.
        var isOnScreen = meaning == SpokenCommands.UndoThat && just is { Item1: null } && used <= just.Item2 && TickCount64 - just.Item2 < 120_000;
        if (just?.Item1 is null && (!isSure || (meaning == SpokenCommands.UndoThat && !isOnScreen))) return false;
        Heard(said, goesOn: isOnScreen);
        NewRequest();
        if (isOnScreen) { await AskAssistantAsync(said, _worldModel.ForceRefreshNow()); return true; }
        var record = meaning == SpokenCommands.UndoThat ? just!.Item1 : _undo.Latest();
        // Said once more it is still about that, and not about what stands in the window in front.
        if (record is not null) _justDone = Tuple.Create<UndoRecord?, long>(record, TickCount64);
        await UndoAsync(record);
        return true;
    }

    private async Task UndoAsync(UndoRecord? record)
    {
        // Something that was arranged for now can have begun while they thought about it.
        string? WhyNot() => PlainWords.WhyNoUndo(record, _assistant.IsBusy || _jobs.IsWorking, _safetyMode == SafetyMode.DryRun);
        // Said once more while it is asked, that question gives way to the same one.
        for (var tries = 0; Interlocked.Exchange(ref _isUndoing, 1) == 1; tries++)
            if (tries == 20) return;
            else await Task.Delay(50);
        try
        {
            // Undone meanwhile, or so old that it has been cleared away.
            if (record is not null && !System.IO.Directory.Exists(record.Folder)) record = null;
            if (record is null || WhyNot() is not null) { Say(Face.Notice, WhyNot()!); return; }
            // To talk of something else meanwhile is a no to it.
            using var ask = _quick.Value = CancellationTokenSource.CreateLinkedTokenSource(_halt.Token);
            var isYes = await AskAloneAsync(PlainWords.AskUndo(record, _spokenLanguage), RestingState, ask.Token);
            if (ask.IsCancellationRequested) return;
            if (!isYes || WhyNot() is not null) { Say(Face.Notice, WhyNot() ?? "Nothing was undone"); return; }
            Say(Face.Working, "Putting it back");
            var came = await Task.Run(() =>
            {
                var its = new Undoing(record, path => UndoStore.ToRecycleBin(path, _capsule.Handle)).Run(ask.Token);
                if (its.Done > 0) UndoStore.LookAgain(record);
                return its;
            });
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, came.Done > 0 ? "action_executed" : "action_failed", _safetyMode.ToString(), "", "", $"Undone: {came.Done} put back, {came.Theirs} left, {came.Rest.Count} not reached", came.Done > 0, ""));
            if (came.Done > 0) _undone = AssistantPrompt.Undone(record.Title, came is { Theirs: 0, Rest.Count: 0 } && record.Left == 0);
            var rest = came.Rest.Count > 0 ? record with { Changes = came.Rest } : null;
            if (rest is not null) _undo.Keep(rest); else _undo.Drop(record.Folder);
            _justDone = rest is null ? null : Tuple.Create<UndoRecord?, long>(rest, TickCount64);
            if (ask.IsCancellationRequested) return;
            if (came is { Theirs: 0, Rest.Count: 0 } && !record.IsBlind) Say(Face.Done, "Undone"); else Answer("Undo", PlainWords.Undone(came, record.IsBlind));
        }
        finally { Volatile.Write(ref _isUndoing, 0); }
    }
}
