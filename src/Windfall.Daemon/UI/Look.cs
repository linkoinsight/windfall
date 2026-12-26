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

    /// <summary>
    /// Puts the colours into a window's resources. Surface is what things stand on, and Tint the same when the screen shines through it. Ink and Soft are for words,
    /// Wash and Firm for what lies on the surface, Line between things and Trim around a button, Calm for the button that is safe to press, Leaf for what goes well, Ask for what needs care and Wrong for what is serious.
    /// </summary>
    public static void Dress(FrameworkElement window)
    {
        var colours = SystemParameters.HighContrast ? Contrast() : IsDark ? Dark : Light;
        foreach (var (name, colour) in colours) window.Resources[name] = Frozen(new SolidColorBrush(colour));
        // Light falls on it from above: the upper edge is brighter than the lower one.
        window.Resources["Edge"] = SystemParameters.HighContrast
            ? window.Resources["Line"]
            : Frozen(new LinearGradientBrush(Of(IsDark ? "#40FFFFFF" : "#12000000"), Of(IsDark ? "#14FFFFFF" : "#26000000"), 90));
    }

    private static Color Of(string hex) => (Color)ColorConverter.ConvertFromString(hex);

    private static Dictionary<string, Color> All(params (string Name, string Hex)[] colours) => colours.ToDictionary(c => c.Name, c => Of(c.Hex));

    private static readonly Dictionary<string, Color> Dark = All(
        ("Surface", "#1E1E21"), ("Tint", "#DE1A1A1E"), ("Card", "#10FFFFFF"), ("Line", "#16FFFFFF"), ("Trim", "#26FFFFFF"), ("Ink", "#F6F6F7"), ("Soft", "#C6C6CE"), ("Wash", "#17FFFFFF"), ("Firm", "#2BFFFFFF"), ("Rim", "#6BFFFFFF"),
        ("Calm", "#DCDCE2"), ("OnCalm", "#141416"), ("Leaf", "#43D488"), ("Switch", "#1C9A5F"),
        ("FullLive", "#F97066"), ("FullLiveEdge", "#99F97066"),
        ("Ask", "#F7C664"), ("AskWash", "#29F5A623"), ("AskLine", "#59F5A623"), ("Amber", "#F6B73C"), ("OnAmber", "#2A1B00"),
        ("Wrong", "#FFBDB8"), ("WrongWash", "#2EE5484D"), ("WrongLine", "#99E5686C"));

    private static readonly Dictionary<string, Color> Light = All(
        ("Surface", "#FFFFFF"), ("Tint", "#D9FAFAFC"), ("Card", "#C8FFFFFF"), ("Line", "#14000000"), ("Trim", "#22000000"), ("Ink", "#1B1B1D"), ("Soft", "#55555D"), ("Wash", "#0F000000"), ("Firm", "#1A000000"), ("Rim", "#6B000000"),
        ("Calm", "#1C1C1F"), ("OnCalm", "#FFFFFF"), ("Leaf", "#0F8551"), ("Switch", "#0F8551"),
        ("FullLive", "#D92D20"), ("FullLiveEdge", "#88D92D20"),
        ("Ask", "#824700"), ("AskWash", "#24D98200"), ("AskLine", "#52B46900"), ("Amber", "#E9A21B"), ("OnAmber", "#2A1B00"),
        ("Wrong", "#A81A16"), ("WrongWash", "#12D92020"), ("WrongLine", "#70C82323"));

    /// <summary>The user's own colours, and nothing in between.</summary>
    private static Dictionary<string, Color> Contrast()
    {
        var colours = Dark.Keys.ToDictionary(name => name, _ => SystemColors.WindowTextColor);
        foreach (var name in new[] { "Surface", "Tint", "Card", "OnAmber" }) colours[name] = SystemColors.WindowColor;
        foreach (var name in new[] { "Wash", "Firm", "AskWash", "WrongWash" }) colours[name] = SystemColors.ControlColor;
        foreach (var name in new[] { "Calm", "Leaf", "Switch", "FullLive", "FullLiveEdge" }) colours[name] = SystemColors.HighlightColor;
        colours["OnCalm"] = SystemColors.HighlightTextColor;
        return colours;
    }

    public static AnimationTimeline To(double value, int ms) => new DoubleAnimationUsingKeyFrames
    {
        KeyFrames = { new SplineDoubleKeyFrame(value, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(ms)), Settle) }
    };

    /// <summary>Never takes the keyboard, is not in the task switcher, and is left out of the pictures the assistant sees.</summary>
    /// <param name="takesKeyboard">For the one that is there to be written in.</param>
    public static void StayOutOfTheWay(Window window, bool clicksPassThrough = false, bool takesKeyboard = false) => window.SourceInitialized += (_, _) =>
    {
        var hwnd = new WindowInteropHelper(window).Handle;
        var style = NativeMethods.GetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE) | NativeMethods.WS_EX_TOOLWINDOW;
        if (!takesKeyboard) style |= NativeMethods.WS_EX_NOACTIVATE;
        if (clicksPassThrough) style |= NativeMethods.WS_EX_LAYERED | NativeMethods.WS_EX_TRANSPARENT;
        NativeMethods.SetWindowLong(hwnd, NativeMethods.GWL_EXSTYLE, style);
        lock (Hidden) Hidden.Add(hwnd);
        window.Closed += (_, _) => { lock (Hidden) Hidden.Remove(hwnd); };
        NativeMethods.SetWindowDisplayAffinity(hwnd, _isInRecordings ? NativeMethods.WDA_NONE : NativeMethods.WDA_EXCLUDEFROMCAPTURE);
    };

    private static readonly HashSet<nint> Hidden = [];
    private static volatile bool _isInRecordings;

    /// <summary>For somebody who films Windfall at work. It lasts until it is changed, or Windfall is closed.</summary>
    public static bool IsInRecordings
    {
        get => _isInRecordings;
        set
        {
            _isInRecordings = value;
            lock (Hidden) foreach (var window in Hidden) NativeMethods.SetWindowDisplayAffinity(window, value ? NativeMethods.WDA_NONE : NativeMethods.WDA_EXCLUDEFROMCAPTURE);
        }
    }
}
