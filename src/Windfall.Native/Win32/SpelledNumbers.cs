using System.Runtime.InteropServices;

namespace Windfall.Native.Win32;

/// <summary>Numbers as they are said, in any language: Windows has the words for them itself (ICU, https://learn.microsoft.com/windows/win32/intl/international-components-for-unicode--icu-).</summary>
public static class SpelledNumbers
{
    private const int SpelledOut = 5;

    /// <returns>Null when Windows does not know how they are said in that language.</returns>
    public static Func<int, string?> In(string language) => number =>
    {
        var error = 0;
        nint format;
        try { format = unum_open(SpelledOut, null, 0, language, nint.Zero, ref error); }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException) { return null; }
        // Below zero is only a remark, such as that Swedish is taken for Swedish in Sweden.
        if (format == nint.Zero || error > 0) return null;
        try
        {
            var said = new char[128];
            var length = unum_format(format, number, said, said.Length, nint.Zero, ref error);
            // Where the language is not known it answers in English.
            return error > 0 || length <= 0 || length > said.Length ? null : new string(said, 0, length);
        }
        finally { unum_close(format); }
    };

    [DllImport("icu.dll", CharSet = CharSet.Unicode, CallingConvention = CallingConvention.Cdecl)]
    private static extern nint unum_open(int style, string? pattern, int patternLength, [MarshalAs(UnmanagedType.LPStr)] string locale, nint parseError, ref int error);

    [DllImport("icu.dll", CharSet = CharSet.Unicode, CallingConvention = CallingConvention.Cdecl)]
    private static extern int unum_format(nint format, int number, [Out] char[] result, int resultLength, nint position, ref int error);

    [DllImport("icu.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern void unum_close(nint format);
}
