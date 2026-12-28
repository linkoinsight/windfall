using System.IO;
using System.Runtime.InteropServices;
using Windfall.Core.FastPath;
using Windfall.Core.Safety;

namespace Windfall.Native.World;

/// <summary>The programs in the Start menu, kept ready so that "open Spotify" needs no looking up.</summary>
public sealed class InstalledApps : IDisposable
{
    private static readonly TimeSpan RefreshEvery = TimeSpan.FromMinutes(5);
    private readonly Timer _timer;
    private readonly List<FileSystemWatcher> _menus = [];
    private volatile IReadOnlyList<KnownApp> _current = [];
    private volatile IReadOnlyList<KnownApp> _all = [];

    public InstalledApps()
    {
        _timer = new Timer(_ => Refresh(), null, TimeSpan.Zero, RefreshEvery);
        // What was installed a moment ago is often to be opened next.
        foreach (var folder in new[] { Environment.SpecialFolder.Programs, Environment.SpecialFolder.CommonPrograms }) Watch(Environment.GetFolderPath(folder));
    }

    private void Watch(string folder)
    {
        FileSystemWatcher? menu = null;
        try
        {
            menu = new FileSystemWatcher(folder, "*.lnk") { IncludeSubdirectories = true, NotifyFilter = NotifyFilters.FileName };
            menu.Created += (_, _) => Changed();
            menu.Deleted += (_, _) => Changed();
            menu.Renamed += (_, _) => Changed();
            menu.Error += (_, _) => Changed();
            menu.EnableRaisingEvents = true;
            _menus.Add(menu);
        }
        // Then it is found within five minutes.
        catch (Exception ex) when (ex is ArgumentException or IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception) { menu?.Dispose(); }

        // Several come at once, and Windows takes a moment to list them.
        void Changed()
        {
            try { _timer.Change(TimeSpan.FromSeconds(2), RefreshEvery); }
            catch (ObjectDisposedException) { /* Windfall is closing. */ }
        }
    }

    public IReadOnlyList<KnownApp> Current => _current;

    /// <summary>All of the Start menu, also what is never offered: it tells what a program that somebody asks for really is.</summary>
    public IReadOnlyList<KnownApp> All => _all;

    private void Refresh()
    {
        var reader = new Thread(() =>
        {
            try { if (ReadAll() is { Count: > 0 } all) (_all, _current) = (all, Offered(all)); }
            catch (Exception ex) when (ex is COMException or InvalidCastException or InvalidOperationException) { /* Explorer is starting or restarting; the next round gets it. */ }
        }) { IsBackground = true, Name = "Windfall programs" };
        reader.SetApartmentState(ApartmentState.STA);
        reader.Start();
    }

    internal static IReadOnlyList<KnownApp> Read() => Offered(ReadAll());

    // Uninstallers, manuals and web links sit in the same menu.
    private static IReadOnlyList<KnownApp> Offered(IReadOnlyList<KnownApp> all) =>
        [.. all.Where(a => !a.Id.Contains("://") && RiskLexicon.MatchLabel(a.Name) is not { Tier: Core.Models.RiskTier.Destructive })];

    private static IReadOnlyList<KnownApp> ReadAll()
    {
        var type = Type.GetTypeFromProgID("Shell.Application");
        if (type is null || Activator.CreateInstance(type) is not { } shell) return [];
        try
        {
            var apps = new List<KnownApp>();
            foreach (dynamic item in ((dynamic)shell).NameSpace("shell:AppsFolder").Items())
            {
                string name = item.Name, id = item.Path;
                if (string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(id)) continue;
                apps.Add(new KnownApp(name.Trim(), id));
            }
            return apps;
        }
        finally { Marshal.FinalReleaseComObject(shell); }
    }

    public void Dispose()
    {
        foreach (var menu in _menus) menu.Dispose();
        _timer.Dispose();
    }
}
