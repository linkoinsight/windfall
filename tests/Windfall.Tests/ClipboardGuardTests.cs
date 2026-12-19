using System.Collections.Specialized;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

/// <summary>Whatever the user had copied has to be there again after Windfall has pasted something.</summary>
public sealed class ClipboardGuardTests
{
    private static DataObject Everything()
    {
        var pixels = new byte[40 * 20 * 4];
        new Random(1).NextBytes(pixels);
        var d = new DataObject();
        d.SetText("räksmörgås", TextDataFormat.UnicodeText);
        d.SetText(@"{\rtf1\b fet}", TextDataFormat.Rtf);
        d.SetFileDropList(new StringCollection { @"C:\Windows\notepad.exe", @"C:\Windows\win.ini" });
        d.SetImage(BitmapSource.Create(40, 20, 96, 96, PixelFormats.Bgr32, null, pixels, 160));
        d.SetData("Acme Cells", new MemoryStream([1, 2, 3, 4]), false);
        return d;
    }

    private static void AssertEverything(IDataObject d)
    {
        Assert.Equal("räksmörgås", d.GetData(DataFormats.UnicodeText));
        Assert.Equal(@"{\rtf1\b fet}", d.GetData(DataFormats.Rtf));
        Assert.Equal([@"C:\Windows\notepad.exe", @"C:\Windows\win.ini"], (string[])d.GetData(DataFormats.FileDrop)!);
        Assert.Equal([1, 2, 3, 4], Assert.IsAssignableFrom<MemoryStream>(d.GetData("Acme Cells")).ToArray());
        var picture = Assert.IsAssignableFrom<BitmapSource>(d.GetData(DataFormats.Bitmap));
        Assert.Equal((40, 20), (picture.PixelWidth, picture.PixelHeight));
    }

    [Fact]
    public void TextPicturesFilesAndOtherFormats_AreAllCopied() => OnSta(() =>
    {
        Assert.True(ClipboardGuard.TryCopy(Everything(), out var saved));
        AssertEverything(saved!);
    });

    [Fact]
    public void ACopiedPicture_CanBePutBackFromAnotherThread()
    {
        IDataObject? saved = null;
        OnSta(() => Assert.True(ClipboardGuard.TryCopy(Everything(), out saved)));
        OnSta(() => Assert.Equal(40, ((BitmapSource)saved!.GetData(DataFormats.Bitmap)!).PixelWidth));
    }

    [Fact]
    public void AnEmptyClipboard_NeedsNothingPutBack()
    {
        Assert.True(ClipboardGuard.TryCopy(null, out var saved));
        Assert.Null(saved);
    }

    [Fact]
    public void SomethingThatCannotBeCopied_IsLeftAlone() => OnSta(() =>
    {
        var d = new DataObject();
        d.SetData("Object Descriptor", "only its own program understands this", false);
        Assert.False(ClipboardGuard.TryCopy(d, out _));

        // Half of it is not enough either.
        Assert.False(ClipboardGuard.TryCopy(new HalfReadable(), out _));
    });

    [Fact]
    public void ASecondNameForTheSamePicture_DoesNotStopTheCopy() => OnSta(() =>
    {
        // This is how Windows hands back a picture copied from a .NET program: listed twice, and unreadable the second time.
        Assert.True(ClipboardGuard.TryCopy(new HalfReadable("System.Drawing.Bitmap", DataFormats.Bitmap), out var saved));
        Assert.Equal([DataFormats.Bitmap], saved!.GetFormats(false));

        // Where the second name is the only one, it is contents like any other and may not be lost.
        Assert.False(ClipboardGuard.TryCopy(new HalfReadable("System.Drawing.Bitmap", DataFormats.UnicodeText), out _));
    });

    private sealed class HalfReadable(string unreadable = "Acme Cells", string readable = "UnicodeText") : IDataObject
    {
        public string[] GetFormats(bool autoConvert) => [readable, unreadable];
        public string[] GetFormats() => GetFormats(true);
        public object? GetData(string format, bool autoConvert) => format == unreadable ? null : "1\t2";
        public object? GetData(string format) => GetData(format, true);
        public object? GetData(Type format) => null;
        public bool GetDataPresent(string format, bool autoConvert) => true;
        public bool GetDataPresent(string format) => true;
        public bool GetDataPresent(Type format) => false;
        public void SetData(string format, object? data, bool autoConvert) { }
        public void SetData(string format, object? data) { }
        public void SetData(Type format, object? data) { }
        public void SetData(object? data) { }
    }

    /// <summary>Uses the real clipboard, so it runs on the build server only and never on a computer somebody is working at.</summary>
    [Fact]
    public void TheRealClipboard_IsBorrowedAndGivenBack()
    {
        if (Environment.GetEnvironmentVariable("CI") != "true") return;
        OnSta(() =>
        {
            Clipboard.SetDataObject(Everything(), true);
            Assert.True(ClipboardGuard.TryBorrow("Windfalls text", out var previous));
            Assert.Equal("Windfalls text", Clipboard.GetText());
            ClipboardGuard.GiveBack(previous);
            AssertEverything(Clipboard.GetDataObject()!);
        });
    }

    private static void OnSta(Action test)
    {
        Exception? failure = null;
        var t = new Thread(() => { try { test(); } catch (Exception ex) { failure = ex; } });
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
        t.Join();
        if (failure is not null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(failure).Throw();
    }
}
