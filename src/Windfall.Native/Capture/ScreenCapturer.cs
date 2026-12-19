using System.Collections.Concurrent;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Numerics;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Native.Capture;

public sealed class ScreenCapturer
{
    private readonly ElementRegistry _registry;
    private readonly ConcurrentDictionary<string, ulong> _lastHashes = new();

    public ScreenCapturer(ElementRegistry registry)
    {
        _registry = registry;
    }

    public ScreenshotResult Capture(ScreenshotRequest request, WindfallConfig config)
    {
        WindowInfo? targetWindow = null;
        ScreenRect sourceBounds;
        string cacheKey;

        if (request.Scope.Equals("full_desktop", StringComparison.OrdinalIgnoreCase))
        {
            sourceBounds = WindowEnumerator.GetVirtualScreenBounds();
            cacheKey = "full_desktop";
        }
        else
        {
            var hWnd = request.WindowHandle is > 0
                ? new nint(request.WindowHandle.Value)
                : NativeMethods.GetForegroundWindow();

            targetWindow = WindowEnumerator.GetWindowInfo(hWnd, config);
            if (targetWindow is not null && !targetWindow.Bounds.IsEmpty)
            {
                sourceBounds = targetWindow.Bounds;
                cacheKey = $"win:{targetWindow.Handle}";
            }
            else
            {
                sourceBounds = WindowEnumerator.GetVirtualScreenBounds();
                cacheKey = "full_desktop";
            }
        }

        if (sourceBounds.IsEmpty)
            sourceBounds = new ScreenRect(0, 0, 1280, 720);

        using var rawBitmap = CaptureRegionBitmap(sourceBounds);

        // 1. Privacy Shield: blackout any overlapping privacy-excluded windows in RAM before hashing/encoding.
        var redactedCount = ApplyPrivacyShield(rawBitmap, sourceBounds, config);

        // 2. Perceptual dHash change-gating (0 image tokens when unchanged).
        var hash = ComputeDHash64(rawBitmap);
        var hashHex = hash.ToString("x16");

        if (request.SkipIfUnchanged &&
            _lastHashes.TryGetValue(cacheKey, out var prevHash) &&
            HammingDistance(prevHash, hash) <= 2)
        {
            return new ScreenshotResult(
                Unchanged: true,
                ImageBase64: null,
                MimeType: "image/jpeg",
                ImageWidth: 0,
                ImageHeight: 0,
                SourceBounds: sourceBounds,
                ScaleX: 1.0,
                ScaleY: 1.0,
                HashHex: hashHex,
                RedactedWindowCount: redactedCount,
                AnnotatedElementCount: 0,
                TargetWindow: targetWindow);
        }

        _lastHashes[cacheKey] = hash;

        // 3. Smart downscaling (long edge <= MaxEdge, default 1280px).
        var maxEdge = Math.Clamp(request.MaxEdge, 320, 2560);
        var (targetW, targetH) = ComputeScaledDimensions(rawBitmap.Width, rawBitmap.Height, maxEdge);
        var scaleX = (double)targetW / rawBitmap.Width;
        var scaleY = (double)targetH / rawBitmap.Height;

        using var finalBitmap = targetW == rawBitmap.Width && targetH == rawBitmap.Height
            ? (Bitmap)rawBitmap.Clone()
            : ResizeBitmap(rawBitmap, targetW, targetH);

        // 4. Optional Set-of-Mark (SoM) numeric overlay tags painted in memory.
        var annotatedCount = 0;
        // Numbers belong on a picture only when they were read from the window in it.
        if (request.AnnotateSetOfMark && _registry.LatestSnapshot is { } snap &&
            (targetWindow is null || snap.TargetWindow.Handle == targetWindow.Handle))
        {
            annotatedCount = DrawSetOfMark(finalBitmap, sourceBounds, scaleX, scaleY, snap.Elements);
        }

        var jpegBytes = EncodeJpeg(finalBitmap, Math.Clamp(request.JpegQuality, 40, 95));

        return new ScreenshotResult(
            Unchanged: false,
            ImageBase64: Convert.ToBase64String(jpegBytes),
            MimeType: "image/jpeg",
            ImageWidth: finalBitmap.Width,
            ImageHeight: finalBitmap.Height,
            SourceBounds: sourceBounds,
            ScaleX: scaleX,
            ScaleY: scaleY,
            HashHex: hashHex,
            RedactedWindowCount: redactedCount,
            AnnotatedElementCount: annotatedCount,
            TargetWindow: targetWindow);
    }

    public ulong CaptureCurrentHash(ScreenRect bounds)
    {
        if (bounds.IsEmpty)
            bounds = WindowEnumerator.GetVirtualScreenBounds();
        using var bmp = CaptureRegionBitmap(bounds);
        return ComputeDHash64(bmp);
    }

    /// <summary>The pixels of a part of the screen, kept in memory only, to tell whether a click changed anything.</summary>
    public static ScreenFrame CaptureFrame(ScreenRect bounds)
    {
        using var bmp = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppRgb);
        using (var g = Graphics.FromImage(bmp))
            g.CopyFromScreen(bounds.X, bounds.Y, 0, 0, new Size(bounds.Width, bounds.Height), CopyPixelOperation.SourceCopy);

        var pixels = new int[bounds.Width * bounds.Height];
        var data = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
        try { System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length); }
        finally { bmp.UnlockBits(data); }
        return new ScreenFrame(bounds, pixels);
    }

    private static Bitmap CaptureRegionBitmap(ScreenRect bounds)
    {
        var bmp = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format24bppRgb);
        using var g = Graphics.FromImage(bmp);
        g.CopyFromScreen(bounds.X, bounds.Y, 0, 0, new Size(bounds.Width, bounds.Height), CopyPixelOperation.SourceCopy);
        return bmp;
    }

    private static int ApplyPrivacyShield(Bitmap bitmap, ScreenRect captureBounds, WindfallConfig config)
    {
        var excludedWindows = WindowEnumerator.ListVisibleWindows(config)
            .Where(w => w.IsPrivacyExcluded && !w.IsMinimized && w.Bounds.Intersects(captureBounds))
            .ToArray();

        if (excludedWindows.Length == 0)
            return 0;

        using var g = Graphics.FromImage(bitmap);
        using var fillBrush = new SolidBrush(Color.FromArgb(18, 22, 32));
        using var borderPen = new Pen(Color.FromArgb(245, 158, 11), 2);
        using var textBrush = new SolidBrush(Color.FromArgb(245, 158, 11));
        using var font = new Font("Segoe UI", 12, FontStyle.Bold, GraphicsUnit.Pixel);

        foreach (var win in excludedWindows)
        {
            var inter = captureBounds.Intersect(win.Bounds);
            if (inter.IsEmpty) continue;

            var localRect = new Rectangle(
                inter.X - captureBounds.X,
                inter.Y - captureBounds.Y,
                inter.Width,
                inter.Height);

            g.FillRectangle(fillBrush, localRect);
            g.DrawRectangle(borderPen, localRect);
            g.DrawString("REDACTED — WINDFALL PRIVACY SHIELD", font, textBrush, localRect.X + 12, localRect.Y + 12);
        }

        return excludedWindows.Length;
    }

    public static int DrawSetOfMark(
        Bitmap bitmap,
        ScreenRect sourceBounds,
        double scaleX,
        double scaleY,
        IReadOnlyList<UiElementNode> elements)
    {
        var count = 0;
        using var g = Graphics.FromImage(bitmap);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        using var boxPen = new Pen(Color.FromArgb(200, 56, 189, 248), 1.5f);
        using var pwdPen = new Pen(Color.FromArgb(220, 239, 68, 68), 2.0f);
        using var badgeBg = new SolidBrush(Color.FromArgb(230, 15, 23, 42));
        using var pwdBg = new SolidBrush(Color.FromArgb(230, 185, 28, 28));
        using var textBrush = new SolidBrush(Color.White);
        using var font = new Font("Consolas", 10, FontStyle.Bold, GraphicsUnit.Pixel);

        foreach (var el in elements)
        {
            if (el.Bounds.IsEmpty || !el.Bounds.Intersects(sourceBounds))
                continue;

            var rx = (int)Math.Round((el.Bounds.X - sourceBounds.X) * scaleX);
            var ry = (int)Math.Round((el.Bounds.Y - sourceBounds.Y) * scaleY);
            var rw = Math.Max(4, (int)Math.Round(el.Bounds.Width * scaleX));
            var rh = Math.Max(4, (int)Math.Round(el.Bounds.Height * scaleY));

            if (rx < -rw || ry < -rh || rx >= bitmap.Width || ry >= bitmap.Height)
                continue;

            g.DrawRectangle(el.IsPassword ? pwdPen : boxPen, rx, ry, rw, rh);

            var label = el.IsPassword ? $"[{el.Id}:PWD]" : $"[{el.Id}]";
            var sz = g.MeasureString(label, font);
            var bx = Math.Clamp(rx, 0, Math.Max(0, bitmap.Width - (int)sz.Width - 2));
            var by = Math.Clamp(ry - (int)sz.Height, 0, Math.Max(0, bitmap.Height - (int)sz.Height - 2));

            g.FillRectangle(el.IsPassword ? pwdBg : badgeBg, bx, by, sz.Width + 2, sz.Height);
            g.DrawString(label, font, textBrush, bx + 1, by);
            count++;
        }

        return count;
    }

    public static ulong ComputeDHash64(Bitmap source)
    {
        // Hybrid 32-bit horizontal + 32-bit vertical difference hash (catches both scrolling & layout shifts).
        using var tiny = new Bitmap(9, 9, PixelFormat.Format24bppRgb);
        using (var g = Graphics.FromImage(tiny))
        {
            g.InterpolationMode = InterpolationMode.Bilinear;
            g.DrawImage(source, 0, 0, 9, 9);
        }

        ulong hash = 0;
        var bit = 0;

        // 32 horizontal gradient bits (8 cols x 4 rows sampled across height)
        for (var row = 0; row < 4; row++)
        {
            var y = row * 2;
            for (var x = 0; x < 8; x++)
            {
                if (Luma(tiny.GetPixel(x, y)) > Luma(tiny.GetPixel(x + 1, y)))
                    hash |= 1UL << bit;
                bit++;
            }
        }

        // 32 vertical gradient bits (4 cols sampled across width x 8 rows)
        for (var col = 0; col < 4; col++)
        {
            var x = col * 2;
            for (var y = 0; y < 8; y++)
            {
                if (Luma(tiny.GetPixel(x, y)) > Luma(tiny.GetPixel(x, y + 1)))
                    hash |= 1UL << bit;
                bit++;
            }
        }

        return hash;
    }

    public static int HammingDistance(ulong a, ulong b) => BitOperations.PopCount(a ^ b);

    public static (int Width, int Height) ComputeScaledDimensions(int width, int height, int maxEdge)
    {
        var longest = Math.Max(width, height);
        if (longest <= maxEdge)
            return (width, height);

        var ratio = (double)maxEdge / longest;
        return (Math.Max(1, (int)Math.Round(width * ratio)), Math.Max(1, (int)Math.Round(height * ratio)));
    }

    private static Bitmap ResizeBitmap(Bitmap source, int width, int height)
    {
        var dest = new Bitmap(width, height, PixelFormat.Format24bppRgb);
        using var g = Graphics.FromImage(dest);
        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
        g.DrawImage(source, 0, 0, width, height);
        return dest;
    }

    private static byte[] EncodeJpeg(Bitmap bmp, int quality)
    {
        var codec = ImageCodecInfo.GetImageEncoders().First(c => c.FormatID == ImageFormat.Jpeg.Guid);
        using var encParams = new EncoderParameters(1);
        encParams.Param[0] = new EncoderParameter(Encoder.Quality, quality);
        using var ms = new MemoryStream();
        bmp.Save(ms, codec, encParams);
        return ms.ToArray();
    }

    private static int Luma(Color c) => (c.R * 299 + c.G * 587 + c.B * 114) / 1000;
}

public sealed record ScreenFrame(ScreenRect Bounds, int[] Pixels)
{
    /// <summary>
    /// True when the two pictures differ by more than a blinking text cursor. The caller leaves out the pressed control itself:
    /// a button that only lights up under the press has not done anything.
    /// </summary>
    public bool DiffersFrom(ScreenFrame other, params ScreenRect[] ignore)
    {
        if (other.Bounds != Bounds)
            return true;

        int count = 0, minX = int.MaxValue, maxX = -1;
        for (var y = 0; y < Bounds.Height; y++)
        {
            var a = Pixels.AsSpan(y * Bounds.Width, Bounds.Width);
            var b = other.Pixels.AsSpan(y * Bounds.Width, Bounds.Width);
            if (a.SequenceEqual(b)) continue;

            for (var x = 0; x < a.Length; x++)
            {
                if (((a[x] ^ b[x]) & 0xFFFFFF) == 0 || IsIgnored(Bounds.X + x, Bounds.Y + y)) continue;
                count++;
                minX = Math.Min(minX, x);
                maxX = Math.Max(maxX, x);
                if (count >= 24 && maxX - minX > 8) return true;
            }
        }
        return false;

        bool IsIgnored(int px, int py)
        {
            foreach (var area in ignore)
                if (area.Contains(px, py)) return true;
            return false;
        }
    }
}
