using System.Text.Json.Nodes;
using System.Windows;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Windfall.Daemon.UI;

namespace Windfall.Daemon;

/// <summary>What the user has told Windfall and wants it to know the next time too. Nothing is kept without them seeing it.</summary>
public partial class App
{
    private MemoryWindow? _memoryWindow;
    // What was kept or taken away on the way to the answer, and is shown with it: shown at once, the next step would take its place. When that was stopped, it is shown with the next one.
    private readonly List<(MemoryFact? Now, MemoryFact? Before)> _changed = [];

    private async Task<IpcResponse> RememberAsync(IpcRequest req, CancellationToken ct)
    {
        IpcResponse No(string why) => new(req.Id, false, null, why);
        var (key, value) = (req.Params?["key"]?.GetValue<string>() ?? "", req.Params?["value"]?.GetValue<string>() ?? "");
        if (key.Length > WindfallMemoryStore.LongestKey || value.Length > WindfallMemoryStore.Longest)
            return No($"Say it in one short sentence, {WindfallMemoryStore.Longest} letters at most, and what it is about in a word or two.");
        var fact = MemoryFact.Of(key, value);
        if (fact.Key.Length == 0 || fact.Value.Length == 0) return No("Both key and value are required.");
        if (MayNotChangeMemory(req) is { } why) return No(why);
        if (fact.HoldsCard) return No("Windfall keeps no card numbers. Tell them so, and that a password manager is the place for them.");

        var talks = req.Role == nameof(AssistantRole.Talk);
        var said = SaidNow();
        if (talks) fact = _memory.UnderTheirName(fact, said);
        var isSaid = talks && WindfallMemoryStore.IsSaid(fact, said);
        // What is asked about goes when the request does.
        using var either = CancellationTokenSource.CreateLinkedTokenSource(ct, talks ? _assistant.Stopping : CancellationToken.None, _halt.Token);
        if (!isSaid && !await AskAloneAsync(PlainWords.AskRemember(fact.InWords, _spokenLanguage), talks ? AgentVisualState.Thinking : RestingState, either.Token))
            return No("The user did not say yes to remembering that. Go on without it.");
        var before = _memory.Find(fact.Key);
        var kept = _memory.RememberFact(fact.Key, fact.Value);
        // They have just seen the others, and said yes.
        if (isSaid) Changed(kept, before);
        else if (talks) _lastDone = ("I’ll remember this", true);
        else Say(Face.Done, "I’ll remember this");
        MemoryChanged();
        return new IpcResponse(req.Id, true, IpcSerializer.ToNode(kept));
    }

    private IpcResponse Forget(IpcRequest req)
    {
        if (MayNotChangeMemory(req) is { } why) return new IpcResponse(req.Id, false, null, why);
        var key = req.Params?["key"]?.GetValue<string>() ?? "";
        var before = _memory.Find(key);
        var removed = _memory.ForgetFact(key);
        if (before is not null) Changed(null, before);
        MemoryChanged();
        return new IpcResponse(req.Id, true, new JsonObject { ["removed"] = removed });
    }

    private string? MayNotChangeMemory(IpcRequest req) =>
        // Another program may ask to have something remembered, when nothing else goes on.
        (req.Role is null ? req.Method == IpcMethods.MemoryForget : req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy)
            ? "Only the assistant that talks with the user can do that. The user can do it in Windfall's settings."
        : req.Role is null && _assistant.IsBusy ? "Windfall is busy with something the user asked for. Try again when that is done."
        : req.Role is not null && Volatile.Read(ref _work) is { Arranged.IsLeft: false } ? "They have not said anything just now, so there is nothing to remember or forget."
        : _safetyMode == SafetyMode.DryRun ? AssistantPrompt.OnlyTells
        : null;

    private void Changed(MemoryFact? now, MemoryFact? before)
    {
        lock (_changed)
        {
            // Changed twice, what goes back is what stood there before the first of them.
            var key = (now ?? before)!.Key;
            var same = _changed.FindIndex(c => (c.Now ?? c.Before)!.Key.Equals(key, StringComparison.OrdinalIgnoreCase));
            if (same >= 0)
            {
                before = _changed[same].Before;
                _changed.RemoveAt(same);
            }
            // Kept and taken away again is as if nothing had been.
            if (now is not null || before is not null) _changed.Add((now, before));
        }
    }

    /// <summary>What has changed since that was told last, and a button that takes it back. Null when nothing has.</summary>
    private (string Text, (string Label, Action Do) TakeBack)? ChangedNow()
    {
        (MemoryFact? Now, MemoryFact? Before)[] changed;
        lock (_changed)
        {
            changed = [.. _changed];
            _changed.Clear();
        }
        return changed.Length == 0 ? null : Told(changed);
    }

    private (string Text, (string Label, Action Do) TakeBack) Told(params (MemoryFact? Now, MemoryFact? Before)[] changed)
    {
        var (kept, gone) = (changed.Where(c => c.Now is not null).Select(c => c.Now!), changed.Where(c => c.Now is null).Select(c => c.Before!));
        static string Line(string what, IEnumerable<MemoryFact> facts) => $"{what} {string.Join("; ", facts.Select(f => f.InWords.TrimEnd('.')))}";
        // The first full stop parts what stands large from the rest.
        var text = !kept.Any() ? Line("Forgotten.", gone) : Line("Remembered.", kept) + (gone.Any() ? "\n" + Line("Forgotten:", gone) : "");
        return (text, ("Undo", () =>
        {
            foreach (var (now, before) in changed)
            {
                // Something newer that has come in its place stays.
                if (now is not null && _memory.Find(now.Key) == now) _memory.ForgetFact(now.Key);
                if (before is not null) _memory.Restore(before);
            }
            MemoryChanged();
            Say(Face.Done, "Undone");
        }));
    }

    private void MemoryChanged() => Dispatcher.BeginInvoke(() => _memoryWindow?.Refresh());

    void ISettingsHost.ShowMemory()
    {
        if (_memoryWindow is null)
        {
            _memoryWindow = new MemoryWindow(_memory);
            _memoryWindow.Closed += (_, _) => _memoryWindow = null;
            _memoryWindow.Show();
        }
        Forward(_memoryWindow);
    }
}
