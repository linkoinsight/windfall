using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// The slider that old-style programs get from Windows. Windows' own stand-in tells where it stands in whole hundredths of the way. The program, and what is written beside the
/// slider, go by its own numbers, so the slider itself is asked. What is sent to it is described at learn.microsoft.com/windows/win32/controls/trackbar-control-reference.
/// </summary>
internal static class OldSlider
{
    private const uint WhatAreYou = 0x003D, Where = 0x0400, Lowest = 0x0401, Highest = 0x0402, Go = 0x0405, MovedAcross = 0x0114, MovedUpOrDown = 0x0115;
    private const int AskedForItsKind = -12, Slider = 65536 + 18, Standing = 0x0002, CountsBackwards = 0x0200, LetGo = 4, Done = 8;

    internal readonly record struct Place(int From, int To, int At);

    /// <summary>Null when it is another kind of control, or does not answer.</summary>
    public static Place? Read(nint window)
    {
        if (window == nint.Zero || Ask(window, WhatAreYou, 0, AskedForItsKind) != Slider) return null;
        if (Ask(window, Lowest) is not { } from || Ask(window, Highest) is not { } to || to <= from || Ask(window, Where) is not { } at) return null;
        return new Place(from, to, Turned(window, from, to, at));
    }

    /// <summary>Moves it, and lets the program hear of it as when the user has pulled the handle there and let it go.</summary>
    public static void Move(nint window, Place now, int to)
    {
        var at = Turned(window, now.From, now.To, to);
        if (Ask(window, Go, 1, at) is null || NativeMethods.GetAncestor(window, NativeMethods.GA_PARENT) is not (var owner and not 0)) return;
        var moved = Has(window, Standing) ? MovedUpOrDown : MovedAcross;
        Ask(owner, moved, (nint)(uint)(LetGo | (at << 16)), window);
        Ask(owner, moved, Done, window);
    }

    // One where the program counts from the other end, such as a volume with its loudest at the top.
    private static int Turned(nint window, int from, int to, int at) => Has(window, CountsBackwards) ? from + to - at : at;

    private static bool Has(nint window, int style) => (NativeMethods.GetWindowLong(window, NativeMethods.GWL_STYLE) & style) != 0;

    private static int? Ask(nint window, uint what, nint first = 0, nint second = 0) =>
        NativeMethods.SendMessageTimeout(window, what, first, second, NativeMethods.SMTO_ABORTIFHUNG, 400, out var answer) == nint.Zero ? null : unchecked((int)answer);
}
