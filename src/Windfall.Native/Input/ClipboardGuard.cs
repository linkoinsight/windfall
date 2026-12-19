using System.IO;
using System.Runtime.InteropServices;
using System.Windows;

namespace Windfall.Native.Input;

/// <summary>
/// Borrows the clipboard to paste a text and puts back what the user had copied: text, pictures, files and formatted contents alike.
/// </summary>
internal static class ClipboardGuard
{
    private const int SlowestMs = 2000;

    // Formats Windows derives from the others, or that only mean something to the program that put them there.
    private static readonly HashSet<string> Derived = new(StringComparer.OrdinalIgnoreCase)
    {
        DataFormats.Locale, DataFormats.OemText, "System.String", "EnhancedMetafile", "MetaFilePict", "Ole Private Data", "DataObject", "Object Descriptor", "Link Source", "Link Source Descriptor", "Embed Source"
    };

    // The same contents once more under another name. Not always readable, and made anew by Windows when the first one is put back.
    private static readonly Dictionary<string, string> Twins = new(StringComparer.OrdinalIgnoreCase)
    {
        ["System.Drawing.Bitmap"] = DataFormats.Bitmap, ["System.Windows.Media.Imaging.BitmapSource"] = DataFormats.Bitmap,
        ["FileName"] = DataFormats.FileDrop, ["FileNameW"] = DataFormats.FileDrop
    };

    // Windows reads these before it stores or sends what is on the clipboard. All of them hold the number 0.
    private static readonly string[] Private = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

    /// <returns>False when the clipboard is in use, or holds something that could not be put back. It is then left as it was.</returns>
    public static bool TryBorrow(string text, out IDataObject? previous)
    {
        const int waiting = 0, replacing = 1, done = 2, givenUp = 3;
        var stage = waiting;
        IDataObject? saved = null;
        var borrowing = RunSta(() =>
        {
            if (!TryCopy(Clipboard.GetDataObject(), out saved)) return;
            // A program can be slow to hand over what was copied from it. Once nobody is waiting, the clipboard is no longer ours to change.
            if (Interlocked.CompareExchange(ref stage, replacing, waiting) != waiting) return;
            try
            {
                Clipboard.SetDataObject(OutOfHistory(new DataObject(DataFormats.UnicodeText, text)), true);
                if (Interlocked.CompareExchange(ref stage, done, replacing) == replacing) return;
            }
            catch (ExternalException) { /* Either nothing was changed, or the text is there all the same. */ }
            // Only Windfall's own text is replaced: another program may have put something new there meanwhile.
            if (Clipboard.ContainsText() && Clipboard.GetText() == text) PutBack(saved);
        });

        previous = null;
        if (!borrowing.Join(SlowestMs) && Interlocked.CompareExchange(ref stage, givenUp, waiting) == waiting)
            return false;

        // Still not finished: then the thread itself puts back what was there, as soon as it can.
        borrowing.Join(SlowestMs);
        if (Interlocked.CompareExchange(ref stage, givenUp, replacing) != done) return false;
        previous = saved;
        return true;
    }

    public static void GiveBack(IDataObject? previous) => RunSta(() => PutBack(previous)).Join(SlowestMs);

    private static void PutBack(IDataObject? previous)
    {
        if (previous is null) Clipboard.Clear();
        else Clipboard.SetDataObject(previous is DataObject data ? OutOfHistory(data) : previous, true);
    }

    /// <summary>
    /// Keeps a borrowed or returned text out of the clipboard history (Win+V) and off the user's other devices: the user did not copy it just now.
    /// </summary>
    private static DataObject OutOfHistory(DataObject data)
    {
        foreach (var format in Private)
            data.SetData(format, new MemoryStream(new byte[4]), false);
        return data;
    }

    /// <returns>False when there is something there that could not be copied.</returns>
    internal static bool TryCopy(IDataObject? current, out IDataObject? saved)
    {
        saved = null;
        var formats = current?.GetFormats(false) ?? [];
        if (formats.Length == 0)
            return true;

        var copy = new DataObject();
        var kept = 0;
        foreach (var format in formats.Where(f => !Derived.Contains(f) && !Private.Contains(f) && !(Twins.TryGetValue(f, out var first) && formats.Contains(first, StringComparer.OrdinalIgnoreCase))))
        {
            // Half of what was copied is not what was copied. Then the clipboard is left alone and the text is typed instead.
            object? data;
            try { data = Read(current!, format); }
            catch (Exception ex) when (ex is ExternalException or NotSupportedException or OutOfMemoryException) { return false; }
            if (data is null) return false;

            // Streams belong to the program that copied them and close with it.
            if (data is Stream stream)
            {
                var own = new MemoryStream();
                stream.CopyTo(own);
                own.Position = 0;
                data = own;
            }
            // A picture belongs to the thread that read it, and it is put back from another one.
            if (data is Freezable { IsFrozen: false } picture)
            {
                if (!picture.CanFreeze) return false;
                picture.Freeze();
            }
            copy.SetData(format, data, false);
            kept++;
        }
        if (kept == 0)
            return false;
        saved = copy;
        return true;
    }

    private static object? Read(IDataObject from, string format)
    {
        const int cannotOpen = unchecked((int)0x800401D0);
        for (var attempt = 0; ; attempt++)
        {
            // Clipboard history and remote desktops look at every new copy for a moment, and the clipboard is closed to others meanwhile.
            try { return from.GetData(format, false); }
            catch (COMException ex) when (ex.HResult == cannotOpen && attempt < 8) { Thread.Sleep(40); }
        }
    }

    private static Thread RunSta(Action action)
    {
        var t = new Thread(() =>
        {
            try { action(); }
            catch (Exception ex) when (ex is ExternalException or InvalidOperationException) { /* The clipboard is in use by another program. */ }
        }) { IsBackground = true };
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
        return t;
    }
}
