using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Microsoft.Win32;
using Windfall.Native.Win32;
using Color = System.Windows.Media.Color;
using ColorConverter = System.Windows.Media.ColorConverter;
using SystemColors = System.Windows.SystemColors;

namespace Windfall.Daemon.UI;

/// <summary>The few colours and the one way of moving that everything Windfall shows has in common. Follows light, dark and high contrast.</summary>
public static class Look
{
    // Windows' own "decelerate": quick to come, and settles without a bounce.
    private static readonly KeySpline Settle = Frozen(new KeySpline(0, 0, 0, 1));

    // Otherwise it keeps hold of every animation that has ever used it.
    private static T Frozen<T>(T thing) where T : Freezable { thing.Freeze(); return thing; }

    public static bool Moves => SystemParameters.ClientAreaAnimation;

    public static bool IsDark { get; set; } = ReadIsDark();

    public static bool ReadIsDark() =>
        Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1) is 0;

    /// <summary>Puts the colours into a window's resources: Surface, Line, Edge, Ink, Soft, Wash, Firm, Card, Leaf, OnLeaf, Ask and Wrong.</summary>
    public static void Dress(FrameworkElement window)
    {
        if (SystemParameters.HighContrast)
            Set(window, SystemColors.WindowColor, SystemColors.WindowTextColor, SystemColors.WindowTextColor, SystemColors.WindowTextColor, SystemColors.ControlColor, SystemColors.ControlColor, SystemColors.HighlightColor, SystemColors.HighlightColor, SystemColors.HighlightColor);
        else if (IsDark)
            Set(window, Of("#FB1E1E21"), Of("#24FFFFFF"), Of("#F6F6F7"), Of("#B3B3BB"), Of("#1CFFFFFF"), Of("#33FFFFFF"), Of("#43D488"), Of("#F6B73C"), Of("#FF7A72"));
        else
            Set(window, Of("#FCFFFFFF"), Of("#1A000000"), Of("#1B1B1D"), Of("#5A5A62"), Of("#0F000000"), Of("#1C000000"), Of("#12935A"), Of("#A86200"), Of("#C42B27"));

        static Color Of(string hex) => (Color)ColorConverter.ConvertFromString(hex);
    }

    private static void Set(FrameworkElement window, Color surface, Color line, Color ink, Color soft, Color wash, Color firm, Color leaf, Color ask, Color wrong)
    {
        foreach (var (name, color) in new[] { ("Surface", surface), ("Line", line), ("Ink", ink), ("Soft", soft), ("Wash", wash), ("Firm", firm), ("Leaf", leaf), ("Ask", ask), ("Wrong", wrong) })
        {
            var brush = new SolidColorBrush(color);
            brush.Freeze();
            window.Resources[name] = brush;
        }
        // What stands on the green, and the cards in the settings.
        window.Resources["OnLeaf"] = Frozen(new SolidColorBrush(SystemParameters.HighContrast ? SystemColors.HighlightTextColor : IsDark ? Color.FromRgb(0x10, 0x24, 0x19) : Colors.White));
        window.Resources["Card"] = SystemParameters.HighContrast ? window.Resources["Surface"] : Frozen(new SolidColorBrush(IsDark ? Color.FromArgb(0x10, 255, 255, 255) : Color.FromArgb(0xC8, 255, 255, 255)));
        // Light falls on it from above: the upper edge is brighter than the lower one.
        window.Resources["Edge"] = SystemParameters.HighContrast
            ? window.Resources["Line"]
            : Frozen(new LinearGradientBrush(IsDark ? Color.FromArgb(0x46, 255, 255, 255) : Color.FromArgb(0x12, 0, 0, 0), IsDark ? Color.FromArgb(0x16, 255, 255, 255) : Color.FromArgb(0x2C, 0, 0, 0), 90));
    }

    public static AnimationTimeline To(double value, int ms) => new DoubleAnimationUsingKeyFrames
    {
        KeyFrames = { new SplineDoubleKeyFrame(value, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(ms)), Settle) }
    };

    /// <summary>Never takes the keyboard, is not in the task switcher, and is left out of the pictures the assistant sees.</summary>
    public static void StayOutOfTheWay(Window window, bool clicksPassThrough = false) => window.SourceInitialized += (_, _) =>
    {
        var hwnd = new WindowInteropHelper(window).Handle;
        var style = NativeMethods.GetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE) | NativeMethods.WS_EX_TOOLWINDOW | NativeMethods.WS_EX_NOACTIVATE;
        if (clicksPassThrough) style |= NativeMethods.WS_EX_LAYERED | NativeMethods.WS_EX_TRANSPARENT;
        NativeMethods.SetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE, style);
        // Set by somebody who wants to film Windfall at work.
        if (Environment.GetEnvironmentVariable("WINDFALL_IN_RECORDINGS") != "1")
            NativeMethods.SetWindowDisplayAffinity(hwnd, NativeMethods.WDA_EXCLUDEFROMCAPTURE);
    };
}
