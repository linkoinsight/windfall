using System.Drawing;
using System.Drawing.Imaging;
using Windfall.Core.Models;
using Windfall.Daemon.UI;
using Windfall.Native.Capture;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;
using Rect = System.Windows.Rect;
using WpfPoint = System.Windows.Point;
using WpfSize = System.Windows.Size;

namespace Windfall.Tests;

/// <summary>
/// Deterministic multi-monitor, negative-coordinate and mixed-DPI (150% + 100%) geometry tests:
/// virtual mouse mapping, guide overlay DIP projection, capsule placement, screenshot Privacy Shield redaction,
/// Set-of-Mark badges, frame diffing, window snapping and per-monitor dialog width scaling.
/// </summary>
public sealed class MultiMonitorDpiTests
{
    // Two monitors: left secondary at 100% (1920x1080, X = -1920..0), primary at 150% (2560x1440, X = 0..2560).
    private static readonly ScreenRect Left100 = new(-1920, 0, 1920, 1080);
    private static readonly ScreenRect Primary150 = new(0, 0, 2560, 1440);
    private static readonly ScreenRect DualHorizontal = new(-1920, 0, 4480, 1440);

    // Stacked monitors: top secondary at 100% (1920x1080, Y = -1080..0), primary at 150% (1920x1080, Y = 0..1080).
    private static readonly ScreenRect Top100 = new(0, -1080, 1920, 1080);
    private static readonly ScreenRect DualStacked = new(0, -1080, 1920, 2160);

    [Theory]
    [InlineData(-1920, 0, 0, 0)]             // Far left edge of negative monitor
    [InlineData(-960, 540, 14046, 24593)]    // Center of left 100% monitor
    [InlineData(0, 0, 28093, 0)]             // Seam between negative left monitor and primary 150% monitor
    [InlineData(1280, 720, 46821, 32790)]    // Center of primary 150% monitor
    [InlineData(2559, 1439, 65535, 65535)]   // Far bottom-right pixel of primary monitor
    public void VirtualMouse_MapsNegativeAndMixedDpiMonitorsAccurately(int px, int py, int expectedNormX, int expectedNormY)
    {
        var (nx, ny) = InputExecutor.NormalizeVirtualMouse(px, py, DualHorizontal);
        Assert.Equal(expectedNormX, nx);
        Assert.Equal(expectedNormY, ny);

        // Verify Win32 SendInput inverse pixel landing is within <= 1 physical pixel across all 4480 px width.
        var landedX = DualHorizontal.X + (int)Math.Round(nx * (DualHorizontal.Width - 1) / 65535.0);
        var landedY = DualHorizontal.Y + (int)Math.Round(ny * (DualHorizontal.Height - 1) / 65535.0);
        Assert.InRange(Math.Abs(landedX - px), 0, 1);
        Assert.InRange(Math.Abs(landedY - py), 0, 1);
    }

    [Fact]
    public void VirtualMouse_HandlesStackedNegativeY_AndClampsOffscreenCoordinates()
    {
        var (nxTop, nyTop) = InputExecutor.NormalizeVirtualMouse(960, -540, DualStacked);
        var landedY = DualStacked.Y + (int)Math.Round(nyTop * (DualStacked.Height - 1) / 65535.0);
        Assert.InRange(Math.Abs(landedY - (-540)), 0, 1);
        Assert.InRange(nxTop, 32700, 32850);

        // Coordinates slightly past monitor edges must clamp cleanly into [0, 65535] instead of wrapping negative.
        var (clampedLowX, clampedLowY) = InputExecutor.NormalizeVirtualMouse(-2100, -50, DualHorizontal);
        Assert.Equal((0, 0), (clampedLowX, clampedLowY));

        var (clampedHighX, clampedHighY) = InputExecutor.NormalizeVirtualMouse(3000, 2000, DualHorizontal);
        Assert.Equal((65535, 65535), (clampedHighX, clampedHighY));
    }

    [Theory]
    [InlineData(1.5, 1.5)]  // Spanning overlay window hosted at primary 150% DPI
    [InlineData(1.0, 1.0)]  // Spanning overlay window hosted at secondary 100% DPI
    public void OverlayToCanvasDip_LandsAtExactPhysicalPixelOnBothMonitors(double windowDpiX, double windowDpiY)
    {
        var targets = new[]
        {
            new ScreenRect(-1800, 120, 160, 40),  // Button on left 100% monitor (negative X)
            new ScreenRect(-80, 500, 160, 40),    // Control straddling the X = 0 seam
            new ScreenRect(1200, 700, 240, 60)    // Button on primary 150% monitor (positive X)
        };

        foreach (var target in targets)
        {
            var dip = OverlayWindow.ToCanvasDip(target, DualHorizontal, windowDpiX, windowDpiY);

            // When WPF rasterizes the overlay window (whose HWND sits at DualHorizontal.X/Y with scale windowDpiX/Y):
            var renderedX = DualHorizontal.X + dip.X * windowDpiX;
            var renderedY = DualHorizontal.Y + dip.Y * windowDpiY;
            var renderedW = dip.Width * windowDpiX;
            var renderedH = dip.Height * windowDpiY;

            Assert.Equal(target.X, renderedX, precision: 4);
            Assert.Equal(target.Y, renderedY, precision: 4);
            Assert.Equal(target.Width, renderedW, precision: 4);
            Assert.Equal(target.Height, renderedH, precision: 4);
        }
    }

    [Fact]
    public void TheWordsAtAMark_StayOnTheScreenItIsOn()
    {
        Rect left = new(0, 0, 1280, 720), right = new(1280, 100, 1280, 720);
        var words = new WpfSize(200, 27);
        // In the middle they begin where the mark does, above it.
        Assert.Equal((400d, 267d), OverlayWindow.LabelAt(new Rect(400, 300, 28, 28), words, left));
        // The button for a new layer, in the lower right corner of a photo program.
        Assert.Equal((1074d, 617d), OverlayWindow.LabelAt(new Rect(1140, 650, 28, 28), words, left));
        Assert.Equal((2354d, 617d), OverlayWindow.LabelAt(new Rect(2530, 650, 28, 28), words, right));
        // At the left edge, and at the top of a screen that lies lower than the one beside it.
        Assert.Equal((1286d, 141d), OverlayWindow.LabelAt(new Rect(1277, 107, 28, 28), words, right));
        // Something as tall as the screen has no room above it and none below.
        Assert.Equal((6d, 687d), OverlayWindow.LabelAt(new Rect(0, 0, 300, 720), words, left));
    }

    [Fact]
    public void CapsulePlacement_AdaptsToNegativeMonitorAt100Percent_AndPrimaryAt150Percent()
    {
        const double dipW = 420, dipH = 80;

        // Top-center on primary 150% monitor (2560x1400 work area): 420 DIP -> 630 physical px wide.
        var work150 = new ScreenRect(0, 0, 2560, 1400);
        var onPrimary = CapsuleWindow.PlaceBounds(work150, new WpfPoint(0.5, 0), dipW, dipH, 1.5);
        Assert.Equal(630, onPrimary.Width);
        Assert.Equal(120, onPrimary.Height);
        Assert.Equal(work150.CenterX, onPrimary.CenterX);
        Assert.Equal(0, onPrimary.Y);

        // Moving to negative-X secondary 100% monitor (-1920..0, 1040 work area): 420 DIP -> 420 physical px wide.
        var work100 = new ScreenRect(-1920, 0, 1920, 1040);
        var onLeft = CapsuleWindow.PlaceBounds(work100, new WpfPoint(0.5, 0), dipW, dipH, 1.0);
        Assert.Equal(420, onLeft.Width);
        Assert.Equal(80, onLeft.Height);
        Assert.Equal(-960, onLeft.CenterX);
        Assert.True(onLeft.X >= work100.X && onLeft.Right <= work100.Right);

        // Bottom-anchored capsule on negative-Y stacked 100% monitor stays completely above work area bottom.
        var workTop = new ScreenRect(0, -1080, 1920, 1040);
        var onTopBottom = CapsuleWindow.PlaceBounds(workTop, new WpfPoint(0.5, 1.0), dipW, dipH, 1.0);
        Assert.Equal(workTop.Bottom, onTopBottom.Bottom);
        Assert.Equal(workTop.Bottom - 80, onTopBottom.Y);
    }

    [Theory]
    [InlineData(1.0, false, 112, 0, 296, 92)]
    [InlineData(1.0, true, 112, 548, 296, 92)]
    [InlineData(1.5, false, 168, 0, 444, 138)]
    [InlineData(1.25, true, 140, 685, 370, 115)]
    public void OnlyTheCapsuleAndItsShadow_ArePartOfItsWindow(double scale, bool isLow, int x, int y, int width, int height) =>
        Assert.Equal(new ScreenRect(x, y, width, height), CapsuleWindow.SeenPart(new System.Windows.Size(520, 640), new System.Windows.Size(220, 38), new System.Windows.Thickness(38, 10, 38, 44), isLow, scale));

    [Fact]
    public void ACardAsLargeAsTheWindow_IsAllOfIt() =>
        Assert.Equal(new ScreenRect(0, 0, 520, 640), CapsuleWindow.SeenPart(new System.Windows.Size(520, 640), new System.Windows.Size(460, 700), new System.Windows.Thickness(38, 10, 38, 44), false, 1));

    [Fact]
    public void PrivacyShieldAndSetOfMark_WorkOnNegativeCoordinateMultiMonitorCaptures()
    {
        // Downscaled virtual desktop capture spanning X = -1920..1920 (3840x200 slice for fast in-memory test).
        var captureBounds = new ScreenRect(-1920, 0, 3840, 200);
        using var bmp = new Bitmap(captureBounds.Width, captureBounds.Height, PixelFormat.Format24bppRgb);
        using (var g = Graphics.FromImage(bmp))
            g.Clear(Color.White);

        // One private window on the negative left monitor, one straddling X = 0, and one completely off-capture.
        var privateLeft = new ScreenRect(-1600, 20, 300, 120);
        var privateSeam = new ScreenRect(-150, 20, 300, 120);
        var privateElsewhere = new ScreenRect(2400, 20, 300, 120);

        var redacted = ScreenCapturer.RedactRectangles(bmp, captureBounds, [privateLeft, privateSeam, privateElsewhere]);
        Assert.Equal(2, redacted);

        // Inside negative-X private window (local x = -1450 - (-1920) = 470, y = 80) -> redacted dark slate RGB(18,22,32).
        var pLeft = bmp.GetPixel(470, 80);
        Assert.Equal(Color.FromArgb(18, 22, 32), pLeft);

        // Inside seam-straddling private window at X = +50 (local x = 1970, y = 80) -> redacted.
        var pSeam = bmp.GetPixel(1970, 80);
        Assert.Equal(Color.FromArgb(18, 22, 32), pSeam);

        // Non-private area on primary monitor at X = +800 (local x = 2720, y = 80) -> stays untouched white.
        var pClean = bmp.GetPixel(2720, 80);
        Assert.Equal(Color.FromArgb(255, 255, 255), pClean);

        // Set-of-Mark draws badges on both negative-X and positive-X elements with downscaling (0.5x).
        using var scaled = new Bitmap(1920, 100, PixelFormat.Format24bppRgb);
        using (var g = Graphics.FromImage(scaled))
            g.Clear(Color.White);
        var elements = new[]
        {
            new UiElementNode(42, "Button", "LeftBtn", null, null, new ScreenRect(-1700, 40, 120, 40), true, true, false, false, 1, null),
            new UiElementNode(43, "Button", "RightBtn", null, null, new ScreenRect(600, 40, 120, 40), true, true, false, false, 1, null),
            new UiElementNode(44, "Button", "Offscreen", null, null, new ScreenRect(3000, 40, 120, 40), true, true, false, false, 1, null)
        };
        var annotated = ScreenCapturer.DrawSetOfMark(scaled, captureBounds, 0.5, 0.5, elements);
        Assert.Equal(2, annotated);
    }

    [Fact]
    public void ScreenFrameDiff_RespectsNegativeCoordinateIgnoreRects()
    {
        var bounds = new ScreenRect(-1920, -1080, 120, 80);
        var before = new int[bounds.Width * bounds.Height];
        var after = (int[])before.Clone();

        // Paint a 30x20 changed block inside (-1900, -1060) .. (-1870, -1040).
        for (var y = 20; y < 40; y++)
            for (var x = 20; x < 50; x++)
                after[y * bounds.Width + x] = 0x00FF00;

        var f1 = new ScreenFrame(bounds, before);
        var f2 = new ScreenFrame(bounds, after);

        Assert.True(f2.DiffersFrom(f1));
        Assert.False(f2.DiffersFrom(f1, new ScreenRect(-1905, -1065, 40, 30)));
    }

    [Theory]
    [InlineData(WindowSnapPosition.Left)]
    [InlineData(WindowSnapPosition.Right)]
    [InlineData(WindowSnapPosition.TopLeft)]
    [InlineData(WindowSnapPosition.TopRight)]
    [InlineData(WindowSnapPosition.BottomLeft)]
    [InlineData(WindowSnapPosition.BottomRight)]
    [InlineData(WindowSnapPosition.Center)]
    public void SnapBounds_StayInsideNegativeCoordinateMonitor(WindowSnapPosition snap)
    {
        var negativeWork = new ScreenRect(-1920, -1080, 1920, 1040);
        var target = WindowEnumerator.ComputeSnapBounds(negativeWork, snap);

        Assert.False(target.IsEmpty);
        Assert.True(target.X >= negativeWork.X, $"{snap}: X={target.X}");
        Assert.True(target.Y >= negativeWork.Y, $"{snap}: Y={target.Y}");
        Assert.True(target.Right <= negativeWork.Right, $"{snap}: Right={target.Right}");
        Assert.True(target.Bottom <= negativeWork.Bottom, $"{snap}: Bottom={target.Bottom}");
    }

    [Fact]
    public void DialogWidthLimit_ScalesPerMonitorDpi_For100And150Percent()
    {
        Assert.Equal(760.0, LiveElementReader.DialogWidthLimit(96), precision: 2);    // 100% monitor
        Assert.Equal(1140.0, LiveElementReader.DialogWidthLimit(144), precision: 2);  // 150% monitor
        Assert.Equal(1520.0, LiveElementReader.DialogWidthLimit(192), precision: 2);  // 200% monitor
        Assert.Equal(760.0, LiveElementReader.DialogWidthLimit(0), precision: 2);     // Fallback on unknown DPI
    }

    [Fact]
    public void ScreenRect_GeometryWorksAcrossNegativeMonitorBoundaries()
    {
        var across = new ScreenRect(-200, 100, 500, 300);
        Assert.True(across.Intersects(Left100));
        Assert.True(across.Intersects(Primary150));
        Assert.Equal(new ScreenRect(-200, 100, 200, 300), across.Intersect(Left100));
        Assert.Equal(new ScreenRect(0, 100, 300, 300), across.Intersect(Primary150));
        Assert.True(Left100.Contains(-1920, 0));
        Assert.False(Left100.Contains(1, 0));
        Assert.True(Top100.Contains(500, -540));
    }
}
