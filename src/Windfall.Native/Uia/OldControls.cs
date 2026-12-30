using System.Runtime.InteropServices;
using Windfall.Core.Models;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// The controls that old-style programs get from Windows, asked themselves for what Windows' own stand-ins do not tell. What is sent to them is described at
/// learn.microsoft.com/windows/win32/controls/trackbar-control-reference, /combo-box-control-reference, /em-getlimittext and /winauto/the-objid-queryclassnameidx-object-identifier.
/// </summary>
internal static class OldControls
{
    private const uint WhatAreYou = 0x003D, Room = 0x00D5, Where = 0x0400, Lowest = 0x0401, Highest = 0x0402, Go = 0x0405, MovedAcross = 0x0114, MovedUpOrDown = 0x0115, HowMany = 0x0146, Words = 0x0148, Length = 0x0149, Take = 0x014E, Tells = 0x0111;
    private const int AskedForItsKind = -12, Field = 65536 + 4, Slider = 65536 + 18, Standing = 0x0002, CountsBackwards = 0x0200, LetGo = 4, Done = 8, ItsNumber = -12, DrawnByItsProgram = 0x0030, HoldsWords = 0x0200, Chosen = 9, AnotherIsShown = 1;

    /// <summary>How many characters a field takes. More than that can be put in it from outside, and then its program goes by the first of them or does nothing at all.</summary>
    /// <returns>Null when it is another kind of control, or does not answer.</returns>
    public static int? RoomIn(nint window) => window != nint.Zero && IsField(window) && Ask(window, Room) is > 0 and var room ? room : null;

    // Those from before Windows XP, which older programs still get, do not answer. Windows knows them all the same, also when the program has given them a name of its own.
    private static bool IsField(nint window)
    {
        if (Ask(window, WhatAreYou, 0, AskedForItsKind) is { } kind and not 0) return kind == Field;
        var name = new System.Text.StringBuilder(32);
        return NativeMethods.RealGetWindowClass(window, name, name.Capacity) > 0 && name.ToString().Equals("Edit", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// The field of the older kind that has the keyboard, such as the one where a file is given a new name. Windows itself knows of it and whether it hides what is written, so its program
    /// is not asked, which may be too busy to answer. Without this the user would be asked whether they are at a password box while they name a folder.
    /// </summary>
    /// <param name="window">The window that is meant. When another one has come in front, nothing is known.</param>
    /// <param name="thread">Whose window, or none for the one in front.</param>
    public static UiElementNode? FieldInUse(nint window, uint thread = 0)
    {
        var typing = new NativeMethods.GUITHREADINFO { cbSize = Marshal.SizeOf<NativeMethods.GUITHREADINFO>() };
        if (!NativeMethods.GetGUIThreadInfo(thread, ref typing) || typing.hwndActive != window || typing.hwndFocus is not (var field and not 0) || KindOf(field) != "Edit") return null;
        // What it is for stands in the words right before it, and those can tell of a secret that is not hidden.
        var whole = NativeMethods.GetAncestor(field, NativeMethods.GA_PARENT) is var list && list != 0 && KindOf(list) == "ComboBox" ? list : field;
        var before = NativeMethods.GetWindow(whole, NativeMethods.GW_HWNDPREV);
        var label = before != 0 && KindOf(before) == "Static" && !IsPainted(before) ? TextOf(before) : "";
        // Only a file or a folder that is given a name has none. Anywhere else it is then not known what is asked for.
        if (label.Length == 0 && !Islands.ShowsFiles(window)) return null;
        if (!NativeMethods.GetWindowRect(field, out var at)) return null;
        return new UiElementNode(0, "Edit", label, null, null, new ScreenRect(at.Left, at.Top, at.Right - at.Left, at.Bottom - at.Top), true, true, IsPassword: Has(field, HidesWhatIsWritten), false, 0, null);
    }

    /// <summary>What is written in a dialog of the older kind, by what Windows itself keeps of it. For when its program is too slow to tell.</summary>
    /// <returns>Null when it is another kind of window, has something in it that draws its own words, or waits for a dialog of its own: then there may be a question that nobody has read.</returns>
    public static string? WordsIn(nint dialog)
    {
        if (!Islands.IsDialog(dialog) || !NativeMethods.IsWindowEnabled(dialog)) return null;
        var words = new List<string> { TextOf(dialog) };
        var isAll = true;
        NativeMethods.EnumChildWindows(dialog, (part, _) =>
        {
            if (!NativeMethods.IsWindowVisible(part)) return true;
            var kind = KindOf(part);
            if (kind is "Static" or "SysLink")
            {
                // One that its program paints itself can say anything.
                if (kind == "Static" && IsPainted(part)) isAll = false;
                else if (TextOf(part) is { Length: > 0 } text) words.Add(text);
            }
            else isAll = Silent.Contains(kind);
            return isAll;
        }, nint.Zero);
        return isAll && words.Count > 1 ? string.Join(". ", words) : null;
    }

    /// <summary>The fields and buttons that are windows of their own, as they are in every dialog of the older kind. The one where a file is saved has its folders and files drawn, and those are left out.</summary>
    public static IReadOnlyList<nint> FieldsIn(nint dialog)
    {
        var fields = new List<nint>();
        NativeMethods.EnumChildWindows(dialog, (part, _) =>
        {
            if (NativeMethods.IsWindowVisible(part) && KindOf(part) is "Edit" or "Button" or "ComboBox" && !fields.Contains(NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT))) fields.Add(part);
            return fields.Count < 60;
        }, nint.Zero);
        return fields;
    }

    // What lies in such a dialog and asks nothing: what is in them is the user's own, or stands on a button.
    private static readonly HashSet<string> Silent = new(StringComparer.OrdinalIgnoreCase)
    {
        "#32770", "Button", "Edit", "ComboBox", "ComboBoxEx32", "ComboLBox", "ListBox", "ScrollBar", "SysListView32", "SysHeader32", "SysTreeView32", "SysTabControl32", "msctls_trackbar32",
        "msctls_updown32", "msctls_progress32", "tooltips_class32"
    };

    private static bool IsPainted(nint label) => (NativeMethods.GetWindowLong(label, NativeMethods.GWL_STYLE) & 0x1F) == PaintedByItsProgram;

    private static string TextOf(nint window)
    {
        var text = new System.Text.StringBuilder(1024);
        return NativeMethods.InternalGetWindowText(window, text, text.Capacity) > 0 ? text.ToString().Replace("&", "", StringComparison.Ordinal).Trim() : "";
    }

    private static string KindOf(nint window)
    {
        var name = new System.Text.StringBuilder(64);
        return NativeMethods.RealGetWindowClass(window, name, name.Capacity) > 0 ? name.ToString() : "";
    }

    private const int HidesWhatIsWritten = 0x0020, PaintedByItsProgram = 0x000D;

    internal readonly record struct Place(int From, int To, int At);

    /// <summary>
    /// Where a slider stands. Windows' own stand-in tells of it in whole hundredths of the way. The program, and what is written beside the slider, go by its own numbers.
    /// </summary>
    /// <returns>Null when it is another kind of control, or does not answer.</returns>
    public static Place? SliderOf(nint window)
    {
        if (window == nint.Zero || Ask(window, WhatAreYou, 0, AskedForItsKind) != Slider) return null;
        if (Ask(window, Lowest) is not { } from || Ask(window, Highest) is not { } to || to <= from || Ask(window, Where) is not { } at) return null;
        return new Place(from, to, Turned(window, from, to, at));
    }

    /// <summary>Moves a slider, and lets the program hear of it as when the user has pulled the handle there and let it go.</summary>
    public static void MoveSlider(nint window, Place now, int to)
    {
        var at = Turned(window, now.From, now.To, to);
        if (Ask(window, Go, 1, at) is null || NativeMethods.GetAncestor(window, NativeMethods.GA_PARENT) is not (var owner and not 0)) return;
        var moved = Has(window, Standing) ? MovedUpOrDown : MovedAcross;
        Ask(owner, moved, (nint)(uint)(LetGo | (at << 16)), window);
        Ask(owner, moved, Done, window);
    }

    /// <summary>The choices in a drop-down list from Windows itself, in their order. It does not have to be open, and Windows' own stand-in tells of none until it is.</summary>
    /// <returns>Null when it is another kind of control, does not answer, or holds pictures that only its program can read.</returns>
    public static IReadOnlyList<string>? ChoicesIn(nint window)
    {
        var list = ListIn(window);
        if (list == nint.Zero || (KindOf(list) == "ComboBox" && Has(list, DrawnByItsProgram) && !Has(list, HoldsWords)) || Ask(list, HowMany) is not (>= 0 and < 5000 and var count)) return null;
        var choices = new string[count];
        for (var i = 0; i < count; i++)
        {
            if (Ask(list, Length, i) is not (>= 0 and < 4096 and var length)) return null;
            // Room to spare, for a program that changes its list just then.
            var text = new System.Text.StringBuilder(length + 256);
            if (NativeMethods.AskForText(list, Words, i, text, NativeMethods.SMTO_ABORTIFHUNG, 400, out _) == nint.Zero) return null;
            choices[i] = text.ToString().Trim();
        }
        return choices;
    }

    /// <summary>
    /// Takes one of the choices in a drop-down list, and lets the program hear of it as when the user has done it with the arrow keys, without opening it. Windows' own stand-in answers that it is done, and nothing has changed.
    /// </summary>
    public static void TakeChoice(nint window, int which)
    {
        var list = ListIn(window);
        if (Ask(list, Take, which) != which || NativeMethods.GetAncestor(list, NativeMethods.GA_PARENT) is not (var owner and not 0)) return;
        var number = NativeMethods.GetWindowLong(list, ItsNumber) & 0xFFFF;
        foreach (var said in new[] { Chosen, AnotherIsShown }) Ask(owner, Tells, (nint)(uint)(number | (said << 16)), list);
    }

    // One with pictures in it has one of the older kind inside, and answers for it.
    private static nint ListIn(nint window) => window == nint.Zero ? nint.Zero : KindOf(window) switch
    {
        "ComboBox" => NativeMethods.GetAncestor(window, NativeMethods.GA_PARENT) is var around && around != nint.Zero && KindOf(around) == "ComboBoxEx32" ? around : window,
        "ComboBoxEx32" => window,
        _ => nint.Zero
    };

    // One where the program counts from the other end, such as a volume with its loudest at the top.
    private static int Turned(nint window, int from, int to, int at) => Has(window, CountsBackwards) ? from + to - at : at;

    private static bool Has(nint window, int style) => (NativeMethods.GetWindowLong(window, NativeMethods.GWL_STYLE) & style) != 0;

    private static int? Ask(nint window, uint what, nint first = 0, nint second = 0) =>
        NativeMethods.SendMessageTimeout(window, what, first, second, NativeMethods.SMTO_ABORTIFHUNG, 400, out var answer) == nint.Zero ? null : unchecked((int)answer);
}
