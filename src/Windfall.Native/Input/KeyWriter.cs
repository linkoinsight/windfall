using Windfall.Native.Win32;

namespace Windfall.Native.Input;

/// <summary>
/// Finds the key a character sits on, so that a text can be typed the way a person types it. Characters sent without a key are mixed up
/// by some programs when several of them wait their turn: the new Notepad turned "Snow falls" into "Snow sssss".
/// </summary>
internal static class KeyWriter
{
    /// <summary>A key, and whether Shift is held.</summary>
    internal readonly record struct Key(ushort Vk, ushort Scan, bool Shift);

    /// <summary>The keyboard of the window that gets the text, or 0 when its keys make up words together (Chinese, Japanese, Korean, Vietnamese).</summary>
    public static nint LayoutOf(nint window)
    {
        var layout = NativeMethods.GetKeyboardLayout(NativeMethods.GetWindowThreadProcessId(window, out _));
        return (layout.ToInt64() & 0x3FF) is 0x04 or 0x11 or 0x12 or 0x2A ? nint.Zero : layout;
    }

    /// <returns>Null when the character is not on the keyboard, needs AltGr, or waits for the next key as ´ and ¨ do.</returns>
    public static Key? KeyFor(char ch, nint layout, bool capsLock)
    {
        if (layout == nint.Zero || char.IsControl(ch) || char.IsSurrogate(ch)) return null;
        var found = NativeMethods.VkKeyScanEx(ch, layout);
        if (found == -1 || (found >> 8 & ~1) != 0) return null;
        var vk = (ushort)(found & 0xFF);
        var scan = (ushort)NativeMethods.MapVirtualKeyEx(vk, NativeMethods.MAPVK_VK_TO_VSC, layout);
        if (scan == 0) return null;
        var shift = (found >> 8 & 1) != 0;
        // With Caps Lock on it is the other way round for letters.
        return Gives(shift) ? new Key(vk, scan, shift) : Gives(!shift) ? new Key(vk, scan, !shift) : null;

        bool Gives(bool withShift)
        {
            const uint leaveTheKeyboardAlone = 4;
            var state = new byte[256];
            if (withShift) state[NativeMethods.VK_SHIFT] = 0x80;
            if (capsLock) state[NativeMethods.VK_CAPITAL] = 1;
            var made = new char[8];
            return NativeMethods.ToUnicodeEx(vk, scan, state, made, made.Length, leaveTheKeyboardAlone, layout) == 1 && made[0] == ch;
        }
    }

    /// <summary>
    /// What a keyboard sends along with a key. Programs that listen to the keyboard itself, such as games and other computers seen in a window, go by this
    /// and not by which key Windows says it is. The arrows and the keys above them are marked: without the mark they are the ones on the number pad,
    /// and with Num Lock on, Windows lets go of Shift for those, so that nothing is selected.
    /// </summary>
    public static (ushort Scan, bool Marked) AsPressed(ushort vk, nint layout) =>
        (vk == printScreen ? (ushort)0x37 : (ushort)(NativeMethods.MapVirtualKeyEx(vk, NativeMethods.MAPVK_VK_TO_VSC, layout) & 0xFF),
            vk is >= NativeMethods.VK_PRIOR and <= NativeMethods.VK_DOWN or NativeMethods.VK_INSERT or NativeMethods.VK_DELETE or printScreen or numLock
                or >= NativeMethods.VK_LWIN and <= menuKey or >= firstMediaKey and <= lastMediaKey);

    private const ushort printScreen = 0x2C, numLock = 0x90, menuKey = 0x5D, firstMediaKey = 0xA6, lastMediaKey = 0xB7;

    public static bool CapsLockIsOn() => IsOn(NativeMethods.VK_CAPITAL);

    internal static bool IsOn(ushort lockKey)
    {
        // A thread is told about the keyboard when it first asks. One that has asked before and reads no messages would get an old answer.
        var on = false;
        var asks = new Thread(() => on = (NativeMethods.GetKeyState(lockKey) & 1) != 0) { IsBackground = true };
        asks.Start();
        asks.Join();
        return on;
    }

    /// <summary>
    /// How much of a text came through when a field now holds something as long as it, but not it. Null when something else has happened:
    /// the program wrote things of its own, shows dots, or put the text in another form.
    /// </summary>
    public static double? CameThrough(string before, string now, string typed)
    {
        if (typed.Length < 8) return null;
        // Straight quotes and dashes are bent by most word processors as they are typed.
        (before, now, typed) = (Plain(before), Plain(now), Plain(typed));
        int start = 0, end = 0;
        while (start < before.Length && start < now.Length && before[start] == now[start]) start++;
        while (end < before.Length - start && end < now.Length - start && before[^(end + 1)] == now[^(end + 1)]) end++;
        var came = now[start..^end];
        if (came.Length < typed.Length * 0.6 || came.Length > typed.Length * 1.4 || came.Distinct().Count() < 2) return null;

        // The longest run of characters that stand in the same order in both. A long text is judged by its beginning.
        const int most = 1500;
        var (a, b) = (typed[..Math.Min(typed.Length, most)], came[..Math.Min(came.Length, most)]);
        var row = new int[b.Length + 1];
        foreach (var c in a)
        {
            var corner = 0;
            for (var j = 1; j <= b.Length; j++)
                (corner, row[j]) = (row[j], c == b[j - 1] ? corner + 1 : Math.Max(row[j], row[j - 1]));
        }
        return (double)row[^1] / Math.Min(a.Length, Math.Max(b.Length, 1));
    }

    private static string Plain(string s) => string.Create(s.Length, s, (to, from) =>
    {
        for (var i = 0; i < from.Length; i++)
            to[i] = from[i] switch { '\u2018' or '\u2019' or '\u201A' => '\'', '\u201C' or '\u201D' or '\u201E' => '"', '\u2013' or '\u2014' => '-', var c => c };
    });
}
