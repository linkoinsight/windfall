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
    private bool _isKnown;

    public Now Look(GuidedControl control, long ms)
    {
        if (!control.IsThere)
        {
            _goneSince ??= ms;
            return ms - _goneSince >= GoneMs ? Now.Done : Now.Hidden;
        }
        _goneSince = null;
        if (control.IsField)
        {
            if (!_isKnown) (_isKnown, _first, _last) = (true, control.Text, control.Text);
            if (control.Text != _last) (_last, _wroteAt) = (control.Text, ms);
            if (_last != _first && (!control.HasKeyboard || ms - _wroteAt >= WrittenMs)) return Now.Done;
        }
        return control.IsInSight ? Now.Shown : Now.Hidden;
    }

    /// <summary>A press is all there is to do with most controls. In a field it is only the beginning.</summary>
    public static bool IsDoneByPress(GuidedControl? control) => control is not { IsField: true };
}
