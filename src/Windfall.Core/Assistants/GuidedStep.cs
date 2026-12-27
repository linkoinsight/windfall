using Windfall.Core.Models;

namespace Windfall.Core.Assistants;

/// <summary>A control that is pointed out to the user, as it is at this moment.</summary>
/// <param name="IsThere">False when it is no longer on the screen, such as when its window has been closed.</param>
/// <param name="IsInSight">False when it is scrolled away or lies behind another window.</param>
/// <param name="Text">A mark that tells one text in it from another, for a field to write in. The text itself is nobody's business.</param>
public sealed record GuidedControl(ScreenRect Bounds, bool IsThere = true, bool IsInSight = true, bool IsField = false, bool HasKeyboard = false, int? Text = null);

/// <summary>Follows one step of a guide: whether it can be pointed out just now, and whether they have done it in another way than by pressing it.</summary>
public sealed class GuidedStep
{
    public enum Now { Shown, Hidden, Done }

    // A page that is drawn anew is gone for a moment. Somebody who writes stops to think.
    private const int GoneMs = 1200, WrittenMs = 5000;

    private long? _goneSince;
    private long _wroteAt;
    private int? _first, _last;

    /// <param name="hasActed">Whether they have touched the mouse or the keyboard since it was pointed out. What changes by itself, such as a page that goes on loading, is not their doing.</param>
    public Now Look(GuidedControl control, long ms, bool hasActed = true)
    {
        if (!control.IsThere)
        {
            _goneSince ??= ms;
            return hasActed && ms - _goneSince >= GoneMs ? Now.Done : Now.Hidden;
        }
        _goneSince = null;
        // A program that does not say just now what is in it has not been written in.
        if (control is { IsField: true, Text: { } text })
        {
            _first ??= text;
            if (text != (_last ?? text)) _wroteAt = ms;
            _last = text;
            if (hasActed && _last != _first && (!control.HasKeyboard || ms - _wroteAt >= WrittenMs)) return Now.Done;
        }
        return control.IsInSight ? Now.Shown : Now.Hidden;
    }

    /// <summary>A press is all there is to do with most controls. In a field it is only the beginning.</summary>
    public static bool IsDoneByPress(GuidedControl? control) => control is not { IsField: true };
}
