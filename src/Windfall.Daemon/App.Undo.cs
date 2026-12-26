using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Core.Undo;
using Windfall.Daemon.UI;

namespace Windfall.Daemon;

/// <summary>Puts back what was done for the user when they are sorry for it: the files by itself, and the rest with the help of the assistant.</summary>
public partial class App
{
    private static readonly TimeSpan JustNow = TimeSpan.FromMinutes(10);
    private UndoStore _undo = null!;
    // Of what is going on now: for the one that talks, and for the work in the background.
    private volatile UndoTrail? _trail, _jobTrail;
    private Task<UndoRecord?> _isOver = Task.FromResult<UndoRecord?>(null), _jobIsOver = Task.FromResult<UndoRecord?>(null);
    // What "undo that" is about. The next thing they say is about something else, and then it is Ctrl+Z again, as it is everywhere.
    private volatile Tuple<UndoRecord, long>? _justDone;

    private UndoTrail Follow(string title, string? own = null) => new(title, _undo.NewFolder(), [.. UserFolders.All().Where(f => f.Path.Length > 0)], own);

    private void OnJobBegun(Job job) => _jobTrail = Follow(job.Title, job.Folder);

    private void OnJobOver(Job job)
    {
        if (_jobTrail is { } trail) _jobIsOver = EndAsync(trail, isStopped: job.State == JobState.Stopped);
        _jobTrail = null;
    }

    /// <summary>Finds out what has changed, and remembers how to undo it.</summary>
    private Task<UndoRecord?> EndAsync(UndoTrail? trail, bool isStopped = false) => trail is null ? Task.FromResult<UndoRecord?>(null) : _isOver = LookAsync(trail, isStopped);

    private async Task<UndoRecord?> LookAsync(UndoTrail trail, bool isStopped)
    {
        try
        {
            // What was stopped takes a moment to end.
            if (isStopped) await Task.Delay(1500);
            var record = await Task.Run(trail.End);
            if (record is { Changes.Count: > 0 } or { Lost: > 0 } or { Elsewhere.Count: > 0 }) _undo.Keep(record);
            // As long as nothing else has been asked for meanwhile. Work in the background is told of first, unless it was stopped.
            if (Interlocked.CompareExchange(ref _trail, null, trail) == trail || (isStopped && record is { IsJob: true })) JustDone(record);
            return record;
        }
        // Whatever goes wrong here, the answer they wait for is shown.
        catch (Exception ex)
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "undo_unknown", _safetyMode.ToString(), "", "", "", false, ex.GetType().Name));
            return null;
        }
    }

    /// <summary>What was done just now, and the button that undoes it when files were changed.</summary>
    private (string Label, Action Do)? JustDone(UndoRecord? record)
    {
        if (record is null) return null;
        _justDone = Tuple.Create(record, Environment.TickCount64);
        return record.Changes.Count > 0 ? ("Undo", () => _ = UndoAsync(record, SpokenCommands.UndoLast)) : null;
    }

    private void Keep(IpcRequest req)
    {
        string Given(string name) => req.Params?[name]?.ToString() ?? "";
        (req.Role switch { nameof(AssistantRole.Work) => _jobTrail, nameof(AssistantRole.Talk) => _trail, _ => null })?.Before(Given("id"), Given("given"), Given("place"));
    }

    /// <returns>False when it was not about that, and what they said means what it always does.</returns>
    private async Task<bool> UndoesAsync(string said)
    {
        var meaning = SpokenCommands.Meaning(said);
        var isAboutThat = meaning is SpokenCommands.UndoThat or SpokenCommands.UndoLast or SpokenCommands.UndoJob;
        // What was stopped a moment ago is still being looked at.
        if (isAboutThat) await Task.WhenAny(_isOver, Task.Delay(4000));
        var just = _justDone;
        _justDone = null;
        if (_assistant.IsBusy || !isAboutThat) return false;
        var record = meaning != SpokenCommands.UndoThat ? _undo.Latest(onlyJob: meaning == SpokenCommands.UndoJob) : just is not null && Environment.TickCount64 - just.Item2 < JustNow.TotalMilliseconds ? just.Item1 : null;
        if (record is null && meaning == SpokenCommands.UndoThat) return false;
        NewRequest();
        if (record is null) Say(Face.Notice, "There is nothing left to undo");
        else await UndoAsync(record, said);
        return true;
    }

    private async Task UndoAsync(UndoRecord record, string said)
    {
        var halt = _halt.Token;
        if (await PutBackAsync(record, RestingState, halt) is not { } files || halt.IsCancellationRequested) return;
        if (record.Elsewhere.Count > 0) await AskAssistantAsync(said, _worldModel.ForceRefreshNow(), AssistantPrompt.PutBack(record.Title, files, record.Elsewhere), isUndo: true);
        else if (files == PlainWords.AllUndone) Say(Face.Done, "Undone");
        else Answer("Undo", files);
    }

    /// <summary>Asks, and puts the files back. What is to be done elsewhere is left.</summary>
    /// <returns>What came of it, or null when it was not to be. That has been told then.</returns>
    private async Task<string?> PutBackAsync(UndoRecord record, AgentVisualState after, CancellationToken ct)
    {
        string? No(string why) { Say(Face.Notice, why); return null; }
        if (_safetyMode == SafetyMode.DryRun) return No("Windfall is set to do nothing now");
        if (record.IsJob && _jobs.IsWorking) return No($"“{_jobs.Latest!.Title}” is still being worked on. Stop it first");
        if (record.Changes.Count == 0)
        {
            _undo.Drop(record);
            return record.Elsewhere.Count > 0 ? "No files were changed." : No(record.Lost > 0 ? "There is no copy of what was changed then, so it cannot be undone" : "Files were changed then, but that may have been you. They are left as they are");
        }
        // Not now, or stopped in the middle: then "undo that" asks once more, and goes on where it was.
        JustDone(record);
        if (!await AskAloneAsync(PlainWords.AskUndo(record, _spokenLanguage), after, ct)) return _inputGuard.IsEmergencyStopped ? null : No("Nothing was undone");
        Say(Face.Working, "Putting it back");
        UndoOutcome came;
        try { came = await Task.Run(() => Undoing.Run(record, ct), CancellationToken.None); }
        catch (OperationCanceledException) { return null; }
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "undone", _safetyMode.ToString(), "", "", $"{came.Done} put back", came.Done > 0, $"{came.Theirs} left, {came.Busy.Count} not reached"));
        if (came.Busy.Count > 0) JustDone(record = record with { Changes = came.Busy, Lost = 0, Unsure = 0 });
        else _justDone = null;
        if (came.Busy.Count > 0) _undo.Keep(record); else _undo.Drop(record);
        return PlainWords.Undone(came);
    }

    /// <summary>The user has told the assistant in words of their own that they want it undone. It does what is not files.</summary>
    private async Task<IpcResponse> UndoLastAsync(IpcRequest req, CancellationToken ct)
    {
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can do that.");
        if (_undo.Latest() is not { } record) return new IpcResponse(req.Id, false, null, "There is nothing left that Windfall could undo.");
        using var either = CancellationTokenSource.CreateLinkedTokenSource(ct, _assistant.Stopping, _halt.Token);
        return await PutBackAsync(record, AgentVisualState.Thinking, either.Token) is { } files
            ? new IpcResponse(req.Id, true, new JsonObject { ["now"] = AssistantPrompt.PutBack(record.Title, files, record.Elsewhere) })
            : new IpcResponse(req.Id, false, null, "It was not undone. The user said no, or stopped it. Do not try another way.");
    }
}
