using System.Collections.Concurrent;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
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

    private readonly System.Collections.Concurrent.ConcurrentDictionary<string, PictureTaken> _sent = new();

    /// <summary>The picture that was asked for last, also when it was the same as the one before.</summary>
    public PictureTaken? Last { get; internal set; }

    /// <summary>Reads the window again when what is known of it is from before. Numbers from before a page was scrolled would lie beside what they belong to.</summary>
    public UiTreeInspector? Reader { get; init; }

    /// <param name="controls">What was read from the window just before, when nothing has changed in it since.</param>
    public ScreenshotResult Capture(ScreenshotRequest request, WindfallConfig config, UiTreeSnapshot? controls = null)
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

        // Asked before the picture is taken: what comes meanwhile is perhaps not in it.
        var over = targetWindow is null ? null : WindowEnumerator.ListOver(new nint(targetWindow.Handle));
        using var rawBitmap = CaptureRegionBitmap(sourceBounds);

        // 1. Privacy Shield: blackout any overlapping privacy-excluded windows in RAM before hashing/encoding.
        var redactedCount = ApplyPrivacyShield(rawBitmap, sourceBounds, config);

        // 2. The same picture is not sent twice.
        var hash = Fingerprint(rawBitmap);
        var hashHex = hash.ToString("x16");

        if (request.SkipIfUnchanged &&
            _lastHashes.TryGetValue(cacheKey, out var prevHash) && prevHash == hash && _sent.TryGetValue(cacheKey, out var same) && same.Of == sourceBounds)
        {
            if (targetWindow is not { IsPrivacyExcluded: true }) Last = same;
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

        var taken = _sent[cacheKey] = new PictureTaken(sourceBounds, targetW, targetH, targetWindow?.Handle, over);
        // Of a private window there is nothing to point at.
        if (targetWindow is not { IsPrivacyExcluded: true }) Last = taken;

        // 4. Optional Set-of-Mark (SoM) numeric overlay tags painted in memory.
        var annotatedCount = 0;
        string? numbers = null;
        // Numbers belong on a picture only when they were read from the window in it.
        if (request.AnnotateSetOfMark && Known(targetWindow, config, controls) is { } snap)
        {
            // A number on something that is covered would stand on whatever covers it.
            var covered = WindowEnumerator.ListCovered(new nint(snap.TargetWindow.Handle));
            var seen = snap.Elements.Where(e => !e.Bounds.IsEmpty && e.Bounds.Intersects(sourceBounds) && (e.IsOnTop || !covered.Any(c => c.Contains(e.Bounds.CenterX, e.Bounds.CenterY)))).ToArray();
            annotatedCount = DrawSetOfMark(finalBitmap, sourceBounds, scaleX, scaleY, seen);
            numbers = UiTreeFormatter.NumbersInPicture(seen);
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
            TargetWindow: targetWindow,
            Numbers: numbers);
    }

    private const int StillTrueMs = 400;

    private UiTreeSnapshot? Known(WindowInfo? window, WindfallConfig config, UiTreeSnapshot? controls)
    {
        var last = _registry.LatestSnapshot;
        var wanted = window?.Handle ?? NativeMethods.GetForegroundWindow().ToInt64();
        var isIt = last is not null && last.TargetWindow.Handle == wanted;
        if (Reader is null) return isIt || window is null ? last : null;
        if (isIt)
        {
            var hasMenu = last!.Elements.Any(e => e.IsOnTop);
            var isMenuOver = Islands.MenusOver(new nint(wanted), last.TargetWindow.ProcessId).Count > 0;
            // What was read since anything changed holds the menu that is open as well.
            if (last.SnapshotId == controls?.SnapshotId && hasMenu == isMenuOver) return last;
            if (DateTimeOffset.UtcNow - last.CapturedAtUtc < TimeSpan.FromMilliseconds(StillTrueMs) && !hasMenu && !isMenuOver) return last;
        }
        if (wanted == 0 || WindowEnumerator.GetWindowInfo(new nint(wanted), config) is not { IsPrivacyExcluded: false, IsMinimized: false }) return null;
        // A picture is waited for as it is, so a slow program gets no longer than it gets in the background.
        // Somebody else can have needed the program just then. What was known before is mostly still true, and it is drawn where it is.
        return Reader.InspectWindow(wanted, config, inBackground: true) is { SnapshotId: > 0 } read ? read : _registry.LatestSnapshot is { } since && since.TargetWindow.Handle == wanted ? since : isIt ? last : null;
    }

    /// <summary>The pixels of a part of the screen, kept in memory only, to tell whether a click changed anything.</summary>
    /// <param name="reuse">A list of pixels nobody needs any more, written over when it has the right size.</param>
    public static ScreenFrame CaptureFrame(ScreenRect bounds, int[]? reuse = null)
    {
        using var bmp = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppRgb);
        using (var g = Graphics.FromImage(bmp))
            g.CopyFromScreen(bounds.X, bounds.Y, 0, 0, new Size(bounds.Width, bounds.Height), CopyPixelOperation.SourceCopy);

        var pixels = reuse?.Length == bounds.Width * bounds.Height ? reuse : new int[bounds.Width * bounds.Height];
        var data = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
        try { System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length); }
        finally { bmp.UnlockBits(data); }
        return new ScreenFrame(bounds, pixels);
    }

    private static Bitmap CaptureRegionBitmap(ScreenRect bounds)
    {
        var bmp = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format24bppRgb);
        try
        {
            using var g = Graphics.FromImage(bmp);
            g.CopyFromScreen(bounds.X, bounds.Y, 0, 0, new Size(bounds.Width, bounds.Height), CopyPixelOperation.SourceCopy);
            return bmp;
        }
        catch (Exception ex)
        {
            bmp.Dispose();
            if (ex is System.ComponentModel.Win32Exception && SecureScreen.IsShown) throw new InvalidOperationException(AssistantPrompt.ShutOut, ex);
            throw;
        }
    }

    private static int ApplyPrivacyShield(Bitmap bitmap, ScreenRect captureBounds, WindfallConfig config) =>
        RedactRectangles(bitmap, captureBounds, WindowEnumerator.ListPrivatePlaces(config));

    /// <summary>Blacks out every private rectangle overlapping <paramref name="captureBounds"/> in bitmap-local coordinates (supporting negative-origin monitors).</summary>
    internal static int RedactRectangles(Bitmap bitmap, ScreenRect captureBounds, IReadOnlyList<ScreenRect> privatePlaces)
    {
        var places = privatePlaces.Where(p => p.Intersects(captureBounds)).ToArray();

        if (places.Length == 0)
            return 0;

        using var g = Graphics.FromImage(bitmap);
        using var fillBrush = new SolidBrush(Color.FromArgb(18, 22, 32));
        using var borderPen = new Pen(Color.FromArgb(245, 158, 11), 2);
        using var textBrush = new SolidBrush(Color.FromArgb(245, 158, 11));
        using var font = new Font("Segoe UI", 12, FontStyle.Bold, GraphicsUnit.Pixel);

        foreach (var place in places)
        {
            var inter = captureBounds.Intersect(place);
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

        return places.Length;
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

    /// <summary>
    /// A number that is the same only when every point of the picture is. One that only told pictures apart roughly said "unchanged" when another document had come up in
    /// the same program, and whoever had asked for the picture had to ask again.
    /// </summary>
    public static ulong Fingerprint(Bitmap picture)
    {
        var data = picture.LockBits(new Rectangle(0, 0, picture.Width, picture.Height), ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
        try
        {
            var row = new byte[picture.Width * 3];
            var hash = 14695981039346656037UL;
            for (var y = 0; y < picture.Height; y++)
            {
                System.Runtime.InteropServices.Marshal.Copy(data.Scan0 + (y * data.Stride), row, 0, row.Length);
                foreach (var eight in System.Runtime.InteropServices.MemoryMarshal.Cast<byte, ulong>(row)) hash = (hash ^ eight) * 1099511628211UL;
                for (var rest = row.Length - (row.Length % 8); rest < row.Length; rest++) hash = (hash ^ row[rest]) * 1099511628211UL;
            }
            return hash;
        }
        finally { picture.UnlockBits(data); }
    }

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

}

public sealed record ScreenFrame(ScreenRect Bounds, int[] Pixels)
{
    /// <summary>
    /// Whether a thin upright line has come, or gone, in the line of text at a place, and nothing else has changed there. It can stand far from the place: a click
    /// beside a line puts the cursor at its end.
    /// </summary>
    /// <param name="within">Where it can stand, when that is known.</param>
    /// <param name="except">Where the one that was there before blinks on.</param>
    public bool ShowsCursorAt(ScreenFrame other, int x, int y, ScreenRect? within = null, ScreenRect? except = null)
    {
        const int near = 30, thin = 6, atLeast = 9;
        if (other.Bounds != Bounds || !Bounds.Contains(x, y)) return false;
        int top = Math.Max(0, y - Bounds.Y - near), bottom = Math.Min(Bounds.Height - 1, y - Bounds.Y + near);
        var lines = new List<(int Left, int Right, int First, int Last, int Count)>();
        for (var row = top; row <= bottom; row++)
        {
            for (var at = row * Bounds.Width; at < (row + 1) * Bounds.Width; at++)
            {
                if (((Pixels[at] ^ other.Pixels[at]) & 0xFFFFFF) == 0) continue;
                var column = at - (row * Bounds.Width);
                if (within?.Contains(Bounds.X + column, y) == false || except?.Contains(Bounds.X + column, Bounds.Y + row) == true) continue;
                var i = lines.FindIndex(l => column >= l.Left - 1 && column <= l.Right + 1);
                if (i < 0) lines.Add((column, column, row, row, 1));
                else lines[i] = (Math.Min(lines[i].Left, column), Math.Max(lines[i].Right, column), lines[i].First, row, lines[i].Count + 1);
                // The old place and the new one can lie in the same line. More than that is something else.
                if (lines.Count > 2 || (i >= 0 && lines[i].Right - lines[i].Left >= thin)) return false;
            }
        }
        var here = y - Bounds.Y;
        // What goes on above or below is the edge of something, or a scroll bar.
        return lines.TrueForAll(l => l.First > top && l.Last < bottom) && lines.Exists(l => l.Last - l.First + 1 >= atLeast && l.Count >= l.Last - l.First + 1 && l.First <= here + 4 && l.Last >= here - 4);
    }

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
