using System.Windows.Automation;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// The parts of a window that are drawn the newer Windows way, such as all of the taskbar and of Quick Settings. Asked from the outside, such a window can say
/// that it has nothing in it. Asked by itself, the part tells everything.
/// </summary>
internal static class Islands
{
    public static IReadOnlyList<nint> In(nint window)
    {
        var found = new List<nint>();
        if (window == nint.Zero) return found;
        var name = new System.Text.StringBuilder(128);
        NativeMethods.EnumChildWindows(window, (child, _) =>
        {
            name.Clear();
            if (NativeMethods.IsWindowVisible(child) && NativeMethods.GetClassName(child, name, name.Capacity) > 0 && name.ToString().Contains("InputSite", StringComparison.Ordinal))
                found.Add(child);
            return true;
        }, nint.Zero);
        return found;
    }

    /// <summary>The innermost control at a point in this very window, or null when the window does not tell.</summary>
    /// <param name="askWindow">Whether to look in the window as a whole as well, which takes longer.</param>
    public static AutomationElement? At(nint window, int x, int y, bool askWindow)
    {
        foreach (var part in askWindow ? [.. In(window), window] : In(window))
        {
            try
            {
                if (AutomationElement.FromHandle(part) is { } root && Innermost(root, x, y) is { } there) return there;
            }
            catch (ElementNotAvailableException)
            {
                // It closed meanwhile.
            }
        }
        return null;
    }

    private static AutomationElement? Innermost(AutomationElement root, int x, int y)
    {
        AutomationElement? found = null;
        var current = root;
        for (var depth = 0; depth < 40; depth++)
        {
            AutomationElement? inside = null;
            // What comes last lies on top.
            var child = TreeWalker.ControlViewWalker.GetLastChild(current);
            for (var i = 0; i < 400 && child is not null && inside is null; i++)
            {
                var what = child.Current;
                if (!what.IsOffscreen && what.BoundingRectangle is { IsEmpty: false } at && at.Contains(x, y)) inside = child;
                child = TreeWalker.ControlViewWalker.GetPreviousSibling(child);
            }
            if (inside is null) break;
            found = current = inside;
        }
        return found;
    }
}
