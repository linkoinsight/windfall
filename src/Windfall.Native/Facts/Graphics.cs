using System.Runtime.InteropServices;
using Microsoft.Win32;
using Windfall.Native.Win32;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>The graphics cards, the screens, and whether Windows is light or dark.</summary>
internal static class Graphics
{
    public static string? Cards()
    {
        Marshal.ThrowExceptionForHR(CreateDXGIFactory1(typeof(IFactory).GUID, out var made));
        var factory = (IFactory)made;
        try
        {
            var cards = new List<string>();
            for (uint i = 0; factory.EnumAdapters1(i, out var card) == 0; i++)
            {
                card.GetDesc1(out var about);
                Marshal.ReleaseComObject(card);
                // Windows' own way of drawing without a card, and the one of a computer somewhere else.
                if ((about.Flags & 3) != 0) continue;
                // One that is part of the processor has next to nothing of its own, and that alone would sound as if it could do nothing.
                var own = about.OwnMemory / 1024.0 / 1024 / 1024;
                cards.Add(FormattableString.Invariant($"{Named(about.Description)} ({(own >= 1 ? $"{own:0.#} GB memory of its own" : $"hardly any memory of its own, shares up to {about.SharedMemory / 1024.0 / 1024 / 1024:0.#} GB of the computer's")})"));
            }
            return cards.Count == 0 ? null : $"Graphics: {string.Join("; ", cards.Distinct())}";
        }
        finally { Marshal.ReleaseComObject(factory); }
    }

    public static string? Screens()
    {
        var screens = new List<string>();
        EnumDisplayMonitors(0, 0, (screen, _, _, _) =>
        {
            var about = new NativeMethods.MONITORINFO { cbSize = Marshal.SizeOf<NativeMethods.MONITORINFO>() };
            if (!NativeMethods.GetMonitorInfo(screen, ref about)) return true;
            var scale = GetDpiForMonitor(screen, 0, out var dpi, out _) == 0 ? $" at {dpi * 100 / 96} %" : "";
            screens.Add($"{about.rcMonitor.Right - about.rcMonitor.Left}x{about.rcMonitor.Bottom - about.rcMonitor.Top}{scale}{((about.dwFlags & 1) != 0 ? " (the main one)" : "")}");
            return true;
        }, 0);
        using var look = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        var (programs, taskbar) = (IsLight("AppsUseLightTheme"), IsLight("SystemUsesLightTheme"));
        var mode = programs == taskbar ? $"{programs} mode" : $"programs {programs}, taskbar {taskbar}";
        return $"Screens: {(screens.Count == 0 ? "none" : string.Join("; ", screens))}. Look: {mode}";

        // Light until somebody has chosen.
        string IsLight(string what) => look?.GetValue(what) is 0 ? "dark" : "light";
    }

    private delegate bool EachScreen(nint screen, nint hdc, nint bounds, nint given);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool EnumDisplayMonitors(nint hdc, nint clip, EachScreen each, nint given);

    [DllImport("shcore.dll")]
    private static extern int GetDpiForMonitor(nint screen, int kind, out uint across, out uint down);

    [DllImport("dxgi.dll")]
    private static extern int CreateDXGIFactory1(in Guid kind, [MarshalAs(UnmanagedType.IUnknown)] out object factory);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Card
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
        public uint Vendor, Device, SubSystem, Revision;
        public nuint OwnMemory, OwnSystemMemory, SharedMemory;
        public long Id;
        public uint Flags;
    }

    // Only the last function of each is used here. Those before it stand for their places.
    [ComImport, Guid("770aae78-f26f-4dba-a829-253c83d1b387"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IFactory
    {
        void A(); void B(); void C(); void D(); void E(); void F(); void G(); void H(); void I();
        [PreserveSig] int EnumAdapters1(uint number, out ICard card);
    }

    [ComImport, Guid("29038f61-3839-4626-91fd-086879011a05"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ICard
    {
        void A(); void B(); void C(); void D(); void E(); void F(); void G();
        void GetDesc1(out Card about);
    }
}
