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

    /// <summary>Puts the colours into a window's resources: Surface, Line, Ink, Soft, Wash, Leaf, Ask and Wrong.</summary>
    public static void Dress(FrameworkElement window)
    {
        if (SystemParameters.HighContrast)
            Set(window, SystemColors.WindowColor, SystemColors.WindowTextColor, SystemColors.WindowTextColor, SystemColors.WindowTextColor, SystemColors.ControlColor, SystemColors.HighlightColor, SystemColors.HighlightColor, SystemColors.HighlightColor);
        else if (IsDark)
            Set(window, Of("#FB1C1C1F"), Of("#24FFFFFF"), Of("#F4F4F5"), Of("#A0A0A8"), Of("#1CFFFFFF"), Of("#43D488"), Of("#F6B73C"), Of("#FF6F66"));
        else
            Set(window, Of("#FCFFFFFF"), Of("#1A000000"), Of("#1B1B1D"), Of("#66666E"), Of("#0F000000"), Of("#16A05D"), Of("#C77700"), Of("#C9302C"));

        static Color Of(string hex) => (Color)ColorConverter.ConvertFromString(hex);
    }

    private static void Set(FrameworkElement window, Color surface, Color line, Color ink, Color soft, Color wash, Color leaf, Color ask, Color wrong)
    {
        foreach (var (name, color) in new[] { ("Surface", surface), ("Line", line), ("Ink", ink), ("Soft", soft), ("Wash", wash), ("Leaf", leaf), ("Ask", ask), ("Wrong", wrong) })
        {
            var brush = new SolidColorBrush(color);
            brush.Freeze();
            window.Resources[name] = brush;
        }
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
