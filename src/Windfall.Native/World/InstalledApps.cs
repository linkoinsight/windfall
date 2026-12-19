using System.Runtime.InteropServices;
using Windfall.Core.FastPath;
using Windfall.Core.Safety;

namespace Windfall.Native.World;

/// <summary>The programs in the Start menu, kept ready so that "open Spotify" needs no looking up.</summary>
public sealed class InstalledApps : IDisposable
{
    private static readonly TimeSpan RefreshEvery = TimeSpan.FromMinutes(5);
    private readonly Timer _timer;
    private volatile IReadOnlyList<KnownApp> _current = [];

    public InstalledApps() => _timer = new Timer(_ => Refresh(), null, TimeSpan.Zero, RefreshEvery);

    public IReadOnlyList<KnownApp> Current => _current;

    private void Refresh()
    {
        var reader = new Thread(() =>
        {
            try { if (Read() is { Count: > 0 } apps) _current = apps; }
            catch (Exception ex) when (ex is COMException or InvalidCastException or InvalidOperationException) { /* Explorer is starting or restarting; the next round gets it. */ }
        }) { IsBackground = true, Name = "Windfall programs" };
        reader.SetApartmentState(ApartmentState.STA);
        reader.Start();
    }

    internal static IReadOnlyList<KnownApp> Read()
    {
        var type = Type.GetTypeFromProgID("Shell.Application");
        if (type is null || Activator.CreateInstance(type) is not { } shell) return [];
        try
        {
            var apps = new List<KnownApp>();
            foreach (dynamic item in ((dynamic)shell).NameSpace("shell:AppsFolder").Items())
            {
                string name = item.Name, id = item.Path;
                // Uninstallers, manuals and web links sit in the same menu.
                if (string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(id) || id.Contains("://") ||
                    RiskLexicon.MatchLabel(name) is { Tier: Core.Models.RiskTier.Destructive }) continue;
                apps.Add(new KnownApp(name.Trim(), id));
            }
            return apps;
        }
        finally { Marshal.FinalReleaseComObject(shell); }
    }

    public void Dispose() => _timer.Dispose();
}
