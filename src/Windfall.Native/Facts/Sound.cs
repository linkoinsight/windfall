using System.Collections.Concurrent;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using Microsoft.Win32;
using NAudio.CoreAudioApi;
using NAudio.CoreAudioApi.Interfaces;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>What the computer plays sound on and hears with, and how loud it is.</summary>
internal static class Sound
{
    // Windows takes a twentieth of a second to tell what one is called, and everything else about it at once.
    private static readonly ConcurrentDictionary<string, string> Names = new();

    public static string Now()
    {
        using var devices = new MMDeviceEnumerator();
        return $"Sound: {Playing(devices) ?? "no sound device"}. Microphone: {Name(devices, DataFlow.Capture) ?? "none"}";
    }

    private static string? Playing(MMDeviceEnumerator devices)
    {
        if (!devices.HasDefaultAudioEndpoint(DataFlow.Render, Role.Multimedia)) return null;
        using var device = devices.GetDefaultAudioEndpoint(DataFlow.Render, Role.Multimedia);
        return $"volume {Math.Round(device.AudioEndpointVolume.MasterVolumeLevelScalar * 100)} %{(device.AudioEndpointVolume.Mute ? ", MUTED" : ", not muted")}, on {Name(device)}";
    }

    private static string? Name(MMDeviceEnumerator devices, DataFlow which)
    {
        if (!devices.HasDefaultAudioEndpoint(which, Role.Multimedia)) return null;
        using var device = devices.GetDefaultAudioEndpoint(which, Role.Multimedia);
        return Name(device);
    }

    private static string Name(MMDevice device) => Names.GetOrAdd(device.ID, _ => $"\"{Named(device.FriendlyName, 80)}\"");
}

/// <summary>Who uses the microphone and the camera, and who has. Windfall itself listens when it is spoken to, and is not counted.</summary>
internal static class Listeners
{
    private sealed record Use(string Program, bool IsFromStore, DateTime Began, DateTime? Ended);

    public static string Now() => $"In use by programs just now: microphone {(Hearing().Count > 0 ? "YES" : "no")}, camera {(Seeing().Any() ? "YES" : "no")}";

    public static string Lately(Func<string, bool> isPrivate)
    {
        return $"Microphone in use now by: {Programs.Listed(Hearing(), isPrivate, 10)}\nCamera in use now by: {Programs.Listed([.. Seeing()], isPrivate, 10)}\n" +
            $"{Rows("Microphone", "microphone")}\n{Rows("Camera", "webcam")}";

        string Rows(string what, string kind) => string.Join('\n', Used(kind).Where(u => !isPrivate(u.Program)).OrderByDescending(u => u.Began).Take(10)
            .Select(u => $"{what} used by {Named(u.Program, 60)}: from {Time(u.Began)}{(u.Ended is { } end ? $" to {Time(end)}" : "")}")) is { Length: > 0 } rows ? rows : $"{what}: no program has used it, as far as Windows has kept";

        static string Time(DateTime at) => at.ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture);
    }

    // Asked of the microphones themselves: Windows' list of who uses what still names a program that has crashed.
    private static List<string> Hearing()
    {
        var names = new List<string>();
        using var devices = new MMDeviceEnumerator();
        foreach (var device in devices.EnumerateAudioEndPoints(DataFlow.Capture, DeviceState.Active))
        {
            using (device)
            {
                var sessions = device.AudioSessionManager.Sessions;
                for (var i = 0; i < sessions.Count; i++)
                {
                    using var session = sessions[i];
                    if (session.State != AudioSessionState.AudioSessionStateActive || session.GetProcessID is 0 || session.GetProcessID == Environment.ProcessId) continue;
                    try { names.Add(Process.GetProcessById((int)session.GetProcessID).ProcessName); }
                    catch (ArgumentException) { /* It has just ended. */ }
                }
            }
        }
        return [.. names.Distinct(StringComparer.OrdinalIgnoreCase)];
    }

    // Nothing else tells of the camera. One that has crashed is not running, and none has kept it since before the computer was started.
    private static IEnumerable<string> Seeing()
    {
        var started = DateTime.Now - TimeSpan.FromMilliseconds(Environment.TickCount64);
        return Used("webcam").Where(u => u.Ended is null && u.Began > started && (u.IsFromStore || IsRunning(u.Program))).Select(u => u.Program);
    }

    private static bool IsRunning(string program)
    {
        var running = Process.GetProcessesByName(program);
        foreach (var one in running) one.Dispose();
        return running.Length > 0;
    }

    private static List<Use> Used(string what)
    {
        var used = new List<Use>();
        using var list = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\" + what);
        // Those from the Store stand here by their own name, and the others below NonPackaged by the place of their file, with # for \.
        foreach (var name in list?.GetSubKeyNames() ?? []) if (name != "NonPackaged") Add(list!, name, name.Split('_')[0], true);
        using var others = list?.OpenSubKey("NonPackaged");
        foreach (var name in others?.GetSubKeyNames() ?? []) Add(others!, name, Path.GetFileNameWithoutExtension(name.Split('#')[^1]), false);
        return used;

        void Add(RegistryKey from, string key, string program, bool isFromStore)
        {
            using var one = from.OpenSubKey(key);
            if (one?.GetValue("LastUsedTimeStart") is not (long and not 0 and var began)) return;
            used.Add(new Use(program, isFromStore, DateTime.FromFileTime(began), one.GetValue("LastUsedTimeStop") is long and not 0 and var ended ? DateTime.FromFileTime(ended) : null));
        }
    }
}
