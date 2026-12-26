using System.Runtime.InteropServices;
using Windfall.Native.Input;
using Windfall.Native.Win32;

namespace Windfall.Native.Hooks;

/// <summary>A key combination that works everywhere, such as Ctrl+Space.</summary>
public sealed partial record Shortcut(bool Ctrl, bool Alt, bool Shift, bool Win, ushort Key, string KeyName)
{
    public static readonly Shortcut Default = Parse("Ctrl+Space")!;

    public static Shortcut? Parse(string? text)
    {
        bool ctrl = false, alt = false, shift = false, win = false;
        (ushort Key, string Name)? key = null;
        foreach (var part in (text ?? "").Split('+', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
        {
            switch (InputExecutor.ParseVirtualKey(part))
            {
                case 0: return null;
                case NativeMethods.VK_CONTROL: ctrl = true; break;
                case NativeMethods.VK_MENU: alt = true; break;
                case NativeMethods.VK_SHIFT: shift = true; break;
                case NativeMethods.VK_LWIN: win = true; break;
                case var vk when key is null: key = (vk, part.Length == 1 ? part.ToUpperInvariant() : char.ToUpperInvariant(part[0]) + part[1..]); break;
                default: return null;
            }
        }
        // A letter alone would be lost to typing. F-keys are nobody's letters.
        return key is { } k && (ctrl || alt || win || k.Key is >= 0x70 and <= 0x7B) ? new Shortcut(ctrl, alt, shift, win, k.Key, k.Name) : null;
    }

    public bool IsPressed(uint key, Func<ushort, bool> isDown) =>
        key == Key && isDown(NativeMethods.VK_CONTROL) == Ctrl && isDown(NativeMethods.VK_MENU) == Alt && isDown(NativeMethods.VK_SHIFT) == Shift &&
        (isDown(NativeMethods.VK_LWIN) || isDown(NativeMethods.VK_RWIN)) == Win;

    /// <summary>Whether the keys that go with it are down, for one that has such keys. The key itself is kept from everybody, Windows included, so nobody else knows about that one.</summary>
    public bool? IsHeldDown(Func<ushort, bool> isDown) => !(Ctrl || Alt || Shift || Win) ? null :
        (!Ctrl || isDown(NativeMethods.VK_CONTROL)) && (!Alt || isDown(NativeMethods.VK_MENU)) && (!Shift || isDown(NativeMethods.VK_SHIFT)) && (!Win || isDown(NativeMethods.VK_LWIN) || isDown(NativeMethods.VK_RWIN));

    /// <summary>Whether this key is one of them.</summary>
    public bool Has(uint key) => key == Key || key switch
    {
        NativeMethods.VK_CONTROL or NativeMethods.VK_LCONTROL or NativeMethods.VK_RCONTROL => Ctrl,
        NativeMethods.VK_MENU or NativeMethods.VK_LMENU or NativeMethods.VK_RMENU => Alt,
        NativeMethods.VK_SHIFT or NativeMethods.VK_LSHIFT or NativeMethods.VK_RSHIFT => Shift,
        NativeMethods.VK_LWIN or NativeMethods.VK_RWIN => Win,
        _ => false
    };

    /// <summary>True when another program has told Windows that the combination is its own.</summary>
    public bool IsTaken()
    {
        const int id = 0x57F;
        var modifiers = (Alt ? 1u : 0) | (Ctrl ? 2u : 0) | (Shift ? 4u : 0) | (Win ? 8u : 0);
        if (!RegisterHotKey(0, id, modifiers, Key)) return true;
        UnregisterHotKey(0, id);
        return false;
    }

    public override string ToString() => string.Join('+', new[] { Ctrl ? "Ctrl" : null, Alt ? "Alt" : null, Shift ? "Shift" : null, Win ? "Win" : null, KeyName }.Where(p => p is not null));

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool RegisterHotKey(nint window, int id, uint modifiers, uint key);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool UnregisterHotKey(nint window, int id);
}
