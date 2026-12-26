using Windfall.Core.Languages;

namespace Windfall.Core.FastPath;

/// <summary>
/// Identifies the exact window and focused control where continuous offline dictation started,
/// so dictation stops instead of typing into another window or field if focus moves.
/// </summary>
/// <param name="TakesText">False for a page, a button or a list, where letters are commands or nothing at all.</param>
/// <param name="IsAfterWord">There is something right before the cursor that a new sentence needs a space after.</param>
public sealed record DictationTarget(
    long WindowHandle,
    string? RuntimeKey,
    string? ControlType,
    string? AutomationId,
    string? Name,
    bool IsPassword = false,
    bool TakesText = true,
    bool IsAfterWord = false)
{
    public const string LeftFieldMessage = "Stopped dictating: you left the field";

    /// <summary>True only while keyboard focus remains in the same non-password window and control.</summary>
    public bool Matches(DictationTarget? current)
    {
        if (current is null || WindowHandle == 0 || current.WindowHandle != WindowHandle)
            return false;
        if (IsPassword || current.IsPassword)
            return false;

        if (!string.IsNullOrEmpty(RuntimeKey))
            return string.Equals(RuntimeKey, current.RuntimeKey, StringComparison.Ordinal);

        if (!string.IsNullOrEmpty(ControlType))
        {
            return string.Equals(ControlType, current.ControlType, StringComparison.OrdinalIgnoreCase) &&
                   string.Equals(AutomationId ?? string.Empty, current.AutomationId ?? string.Empty, StringComparison.Ordinal) &&
                   string.Equals(Name ?? string.Empty, current.Name ?? string.Empty, StringComparison.Ordinal);
        }

        return string.IsNullOrEmpty(current.RuntimeKey) && string.IsNullOrEmpty(current.ControlType);
    }

    /// <param name="before">What stands right before the cursor.</param>
    public static bool NeedsSpaceAfter(char before) => char.IsLetterOrDigit(before) || before is '.' or ',' or '!' or '?' or ';' or ':' or ')' or ']' or '…' or '%';

    /// <summary>The text for something that was said while this was where the cursor was, or null when it can not be written where the cursor is now.</summary>
    public string? TextFor(string spoken, DictationTarget? now) =>
        TakesText && Matches(now) && SpokenCommands.FormatDictationChunk(spoken, isFirstChunk: !now!.IsAfterWord) is { Length: > 0 } text ? text : null;
}

public enum DictationStepKind
{
    Inactive,
    Skip,
    Type,
    Stopped
}

public sealed record DictationStep(DictationStepKind Kind, string? Text = null, string? Message = null);

/// <summary>
/// Tracks an active continuous dictation session locked to the window and field where it started.
/// </summary>
public sealed class DictationSession
{
    private readonly Lock _gate = new();
    private DictationTarget? _locked;
    private int _chunks;

    public bool IsActive
    {
        get { lock (_gate) return _locked is not null; }
    }

    public DictationTarget? LockedTarget
    {
        get { lock (_gate) return _locked; }
    }

    /// <summary>Starts dictation locked to <paramref name="target"/>; returns false when no editable non-password target is in front.</summary>
    public bool Start(DictationTarget? target)
    {
        if (target is null || target.WindowHandle == 0 || target.IsPassword || !target.TakesText)
            return false;

        lock (_gate)
        {
            _locked = target;
            _chunks = 0;
        }
        return true;
    }

    /// <summary>Ends dictation if active; returns true when a session was actually stopped.</summary>
    public bool Stop()
    {
        lock (_gate)
        {
            if (_locked is null) return false;
            _locked = null;
            _chunks = 0;
            return true;
        }
    }

    /// <summary>
    /// Verifies that keyboard focus is still in the locked window and field before formatting the next spoken chunk.
    /// If focus left the field or window, ends dictation and returns <see cref="DictationTarget.LeftFieldMessage"/> with no text to type.
    /// </summary>
    public DictationStep NextChunk(string spoken, DictationTarget? currentTarget, bool isLocalStopWord = false)
    {
        lock (_gate)
        {
            if (_locked is null)
                return new DictationStep(DictationStepKind.Inactive);

            if (isLocalStopWord || SpokenCommands.IsStopDictation(spoken))
            {
                _locked = null;
                _chunks = 0;
                return new DictationStep(DictationStepKind.Stopped, Message: "Stopped dictating");
            }

            if (!_locked.Matches(currentTarget))
            {
                _locked = null;
                _chunks = 0;
                return new DictationStep(DictationStepKind.Stopped, Message: DictationTarget.LeftFieldMessage);
            }

            var isFirst = ++_chunks == 1;
            var formatted = SpokenCommands.FormatDictationChunk(spoken, isFirst && currentTarget?.IsAfterWord != true);
            if (formatted.Length == 0)
            {
                _chunks--;
                return new DictationStep(DictationStepKind.Skip);
            }

            return new DictationStep(DictationStepKind.Type, Text: formatted);
        }
    }
}
