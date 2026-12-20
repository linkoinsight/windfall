using System.Windows.Automation;
using Windfall.Core.Safety;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// The box that Win+R opens. Opening it does nothing; what is written in it is what starts. So that is what has to be read before the box is let go.
/// </summary>
internal static class RunBox
{
    // The list that holds what is written, in the box as Windows has had it since 1995. It has no name that is the same in every language.
    private const int Contents = 12298;

    // Windows has a newer box as well, for those who turn it on. It is known by having come when Win+R was pressed. Windows gives the number of a closed window to a new
    // one sooner or later, so its name has to be the same as well.
    private static (nint Window, string Title) _came;

    public static void Came(nint window) => _came = (window, WindowEnumerator.GetWindowTitle(window));

    public static bool Is(nint window) => window != nint.Zero && ((window == _came.Window && WindowEnumerator.GetWindowTitle(window) == _came.Title) || IsClassic(window));

    private static bool IsClassic(nint window)
    {
        var name = new System.Text.StringBuilder(64);
        if (NativeMethods.GetClassName(window, name, name.Capacity) == 0 || name.ToString() != "#32770") return false;
        var list = NativeMethods.GetDlgItem(window, Contents);
        name.Clear();
        return list != nint.Zero && NativeMethods.GetClassName(list, name, name.Capacity) > 0 && name.ToString().StartsWith("ComboBox", StringComparison.Ordinal);
    }

    /// <summary>What is written in the box, or null when the window is not one. Where it cannot be read, that is said too.</summary>
    public static RunBoxText? Read(nint window) => !Is(window) ? null : LiveElementReader.Bounded(() =>
        Field(window)?.TryGetCurrentPattern(ValuePattern.Pattern, out var value) == true ? new RunBoxText(((ValuePattern)value).Current.Value ?? string.Empty) : null) ?? new RunBoxText(null);

    /// <summary>Puts a command in the box instead of what is there. Typed letter by letter, the box may fill in the rest of an earlier command by itself.</summary>
    /// <returns>True when the box holds just that, and has the keyboard.</returns>
    public static bool Write(nint window, string command) => LiveElementReader.Bounded(() =>
    {
        if (Field(window) is not { } field || !field.TryGetCurrentPattern(ValuePattern.Pattern, out var value)) return null;
        ((ValuePattern)value).SetValue(command);
        field.SetFocus();
        return SpinWait.SpinUntil(() => field.Current.HasKeyboardFocus && ((ValuePattern)value).Current.Value == command, 400) ? "written" : null;
    }) is not null;

    private static AutomationElement? Field(nint window) =>
        AutomationElement.FromHandle(window).FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
}
