using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;
using Windfall.Native.Win32;

namespace Windfall.Daemon.UI;

/// <summary>
/// What is behind the capsule, blurred, so that it belongs to the screen it is on. Windows has a way of its own for this, but not for a window that draws its own
/// round corners and grows. The picture is so small that nothing can be read in it, is never saved, and goes nowhere but to the capsule.
/// </summary>
internal static class Glass
{
    // The width, in the pixels of the screen, of what becomes one point of the picture.
    private const int Coarse = 12;

    /// <summary>False when the user has turned transparency off, and when Windfall is being filmed: then it can see itself, and the picture would feed on itself.</summary>
    public static bool IsOn => !SystemParameters.HighContrast && Environment.GetEnvironmentVariable("WINDFALL_IN_RECORDINGS") != "1" &&
        Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", 1) is not 0;

    /// <summary>Where the pictures come from. Replaced by the program that takes pictures of the capsule itself.</summary>
    internal static Func<Int32Rect, BitmapSource?> Source { get; set; } = FromScreen;

    private static BitmapSource? FromScreen(Int32Rect place)
    {
        var (width, height) = (Math.Max(3, place.Width / Coarse), Math.Max(3, place.Height / Coarse));
        var points = new byte[width * height * 4];
        var screen = NativeMethods.GetDC(0);
        if (screen == 0) return null;
        nint memory = 0, bitmap = 0, before = 0;
        try
        {
            memory = NativeMethods.CreateCompatibleDC(screen);
            bitmap = NativeMethods.CreateCompatibleBitmap(screen, width, height);
            if (memory == 0 || bitmap == 0) return null;
            before = NativeMethods.SelectObject(memory, bitmap);
            // Makes each point the average of what it stands for.
            NativeMethods.SetStretchBltMode(memory, NativeMethods.HALFTONE);
            if (!NativeMethods.StretchBlt(memory, 0, 0, width, height, screen, place.X, place.Y, place.Width, place.Height, NativeMethods.SRCCOPY)) return null;
            NativeMethods.SelectObject(memory, before);
            before = 0;
            var info = new NativeMethods.BITMAPINFOHEADER { biSize = Marshal.SizeOf<NativeMethods.BITMAPINFOHEADER>(), biWidth = width, biHeight = -height, biPlanes = 1, biBitCount = 32 };
            if (NativeMethods.GetDIBits(memory, bitmap, 0, (uint)height, points, ref info, 0) == 0) return null;
        }
        finally
        {
            if (before != 0) NativeMethods.SelectObject(memory, before);
            if (bitmap != 0) NativeMethods.DeleteObject(bitmap);
            if (memory != 0) NativeMethods.DeleteDC(memory);
            NativeMethods.ReleaseDC(0, screen);
        }
        return Blurred(points, width, height);
    }

    /// <summary>Evens out the points, and gives back some of the colour that is lost by it.</summary>
    internal static BitmapSource Blurred(byte[] points, int width, int height)
    {
        // Evening out with the nearest ones a few times over comes close to a real blur.
        for (var i = 0; i < 3; i++) points = Even(Even(points, width, height, 1, 0), width, height, 0, 1);
        for (var i = 0; i < points.Length; i += 4)
        {
            var grey = 0.114 * points[i] + 0.587 * points[i + 1] + 0.299 * points[i + 2];
            for (var c = 0; c < 3; c++) points[i + c] = (byte)Math.Clamp(grey + (points[i + c] - grey) * 1.35, 0, 255);
        }
        var picture = BitmapSource.Create(width, height, 96, 96, PixelFormats.Bgr32, null, points, width * 4);
        picture.Freeze();
        return picture;
    }

    private static byte[] Even(byte[] from, int width, int height, int dx, int dy)
    {
        var to = new byte[from.Length];
        for (var y = 0; y < height; y++)
            for (var x = 0; x < width; x++)
                for (var c = 0; c < 3; c++)
                {
                    var sum = 0;
                    for (var d = -1; d <= 1; d++)
                        sum += from[(Math.Clamp(y + d * dy, 0, height - 1) * width + Math.Clamp(x + d * dx, 0, width - 1)) * 4 + c];
                    to[(y * width + x) * 4 + c] = (byte)(sum / 3);
                }
        return to;
    }

    public static bool AreAlike(BitmapSource? a, BitmapSource b)
    {
        if (a is null || a.PixelWidth != b.PixelWidth || a.PixelHeight != b.PixelHeight) return false;
        var (x, y) = (new byte[a.PixelWidth * a.PixelHeight * 4], new byte[b.PixelWidth * b.PixelHeight * 4]);
        a.CopyPixels(x, a.PixelWidth * 4, 0);
        b.CopyPixels(y, b.PixelWidth * 4, 0);
        return x.AsSpan().SequenceEqual(y);
    }
}
