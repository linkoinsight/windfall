using Windfall.Core.FastPath;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Native.Input;

/// <summary>Captures the currently focused window and UIA control for continuous dictation focus locking.</summary>
public static class DictationFocus
{
    public static DictationTarget? Capture(WindfallConfig config, Func<WindowInfo, bool>? isOwnWindow = null)
    {
        var fg = WindowEnumerator.GetForegroundWindowInfo(config);
        if (fg is null || fg.Handle == 0 || fg.IsPrivacyExcluded || isOwnWindow?.Invoke(fg) == true)
            return null;

        var focused = LiveElementReader.Focused(300);
        if (focused is null)
            return new DictationTarget(fg.Handle, null, null, null, null, IsPassword: false);

        if (focused.TopWindow != nint.Zero && focused.TopWindow.ToInt64() != fg.Handle)
            return null;

        return FromLiveElement(fg.Handle, focused);
    }

    public static DictationTarget FromLiveElement(long windowHandle, LiveElement focused)
    {
        var isPassword = focused.Node.IsPassword || RiskPolicyEngine.IsPasswordTarget(focused.Node);
        return new DictationTarget(
            windowHandle,
            LiveElementReader.RuntimeKey(focused.Handle),
            focused.Node.ControlType,
            focused.Node.AutomationId,
            focused.Node.Name,
            isPassword,
            LiveElementReader.MayTakeText(focused.Node),
            !isPassword && LiveElementReader.BeforeCursor(focused.Handle) is { } before && DictationTarget.NeedsSpaceAfter(before));
    }
}
