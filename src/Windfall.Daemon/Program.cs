using System.IO;
using Velopack;
using Windfall.Core.Assistants;
using Windfall.Core.Safety;
using Windfall.Core.Undo;

namespace Windfall.Daemon;

/// <summary>
/// Where Windfall begins. The installer runs the same program, for a moment and with nothing on the screen, when Windfall has been put on the computer and when it is
/// about to be taken away. See docs.velopack.io.
/// </summary>
internal static class Program
{
    private const string ShowName = @"Local\WindfallShow";

    /// <summary>There is one Windfall at a time, and this is how the others know.</summary>
    public const string OneName = @"Local\WindfallDesktopDaemon";

    /// <summary>Said by those who start Windfall without anybody having asked to see it.</summary>
    public const string Quietly = "--quietly";

    /// <summary>Said, with the version there was, when a new one has been put in its place. If it is still the same one, that went wrong.</summary>
    public const string InsteadOf = "--instead-of=";

    /// <summary>Said when the user has switched the microphone off, and Windfall is started again for a reason of its own.</summary>
    public const string MicrophoneOff = "--microphone-off";

    [STAThread]
    public static void Main()
    {
        // A new version takes over when Windfall starts, and that closes the one that is running. Somebody who only opens the settings does not mean that, and
        // somebody who has switched it off does not either, also when it has been fetched already.
        var isRunning = Mutex.TryOpenExisting(OneName, out var other);
        other?.Dispose();
        VelopackApp.Build()
            .SetAutoApplyOnStartup(!isRunning && ConfigLoader.LoadEffective().KeepUpToDate)
            .OnAfterInstallFastCallback(_ => StartWithWindows.Set(true, Environment.ProcessPath!))
            .OnBeforeUninstallFastCallback(_ => LeaveNothingBig())
            .Run();

        var app = new App();
        app.InitializeComponent();
        app.Run();
    }

    /// <summary>The other apps that can use Windfall.</summary>
    public static AppLinks Apps => AppsWith(IsInstalled && File.Exists(ToolsCopy) ? ToolsCopy : Tools);

    private static AppLinks AppsWith(string tools) => new(tools, Path.Combine(AppContext.BaseDirectory, "plugin"), SettingsBefore);

    /// <summary>The settings of other apps as they were before Windfall was added to them, which can hold keys.</summary>
    private static string SettingsBefore => Path.Combine(WindfallPaths.DataDir, "before");

    private static string Tools => AssistantDesk.ToolsFile(AppContext.BaseDirectory);

    private static string ToolsCopy => Path.Combine(WindfallPaths.ToolsDir, Path.GetFileName(Tools));

    // One that was built and not installed is not replaced either, and leaves the copy of the installed one alone.
    private static bool IsInstalled => StoreApp.Family is not null || File.Exists(Path.Combine(AppContext.BaseDirectory, "..", "Update.exe"));

    /// <summary>What other apps are given is there after this.</summary>
    /// <returns>Whether it is the one that came with this Windfall.</returns>
    public static bool HaveToolsForApps()
    {
        if (!IsInstalled) return true;
        var isNew = ToolsProgram.CopyTo(WindfallPaths.ToolsDir, Tools);
        _ = ToolsProgram.ReadyAsync(ToolsCopy);
        return isNew;
    }

    /// <summary>Those that use Windfall go on with the one there is now.</summary>
    public static async Task LetAppsFollowAsync()
    {
        // Somebody can have put it in an app that Windfall does not know.
        if (!IsInstalled || (!ToolsFolders.Any(Directory.Exists) && !Apps.AreUsed)) return;
        while (true)
        {
            var isNew = HaveToolsForApps();
            await Apps.FollowAsync();
            if (isNew) return;
            // An app has it open. One day it is closed.
            await Task.Delay(TimeSpan.FromMinutes(10));
        }
    }

    // The two others are there for a moment, while a new one takes the place of the one before.
    private static string[] ToolsFolders => [WindfallPaths.ToolsDir, WindfallPaths.ToolsDir + ".new", WindfallPaths.ToolsDir + ".old"];

    /// <summary>Goes off when the user opens Windfall and it is already there. They want to see something.</summary>
    public static EventWaitHandle Shown() => new(false, EventResetMode.AutoReset, ShowName);

    /// <summary>What can be had again is taken away, and so are the sign-ins in Windfall's own browser, which nobody would look for. Settings, routines and what the user has asked Windfall to remember stay, for those who come back.</summary>
    private static void LeaveNothingBig()
    {
        StartWithWindows.Set(false, "");
        // The installer waits for half a minute and no longer. Programs that are started for this are not left behind.
        using var patience = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        Task.Run(async () => { foreach (var tools in new[] { ToolsCopy, Tools }) await AppsWith(tools).LeaveAsync(patience.Token); }).Wait(TimeSpan.FromSeconds(20));
        foreach (var program in ToolsProgram.Copies(WindfallPaths.ToolsDir))
            try { program.Kill(); }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException) { /* It has ended by itself. */ }
        // What is private goes first, should the time run out.
        UndoStore.Clear(WindfallPaths.UndoDir);
        foreach (var file in new[] { WindfallPaths.AuditLogPath, WindfallPaths.TaskTimingsPath })
            try { File.Delete(file); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Something holds on to it. */ }
        foreach (var folder in ToolsFolders.Prepend(SettingsBefore).Concat([WindfallPaths.ModelsDir, WindfallPaths.WorkDir, WindfallPaths.BrowserDir, WindfallPaths.AdaptersDir, WindfallPaths.NodeDir]))
            // The browser in the background ends with Windfall, but takes a moment to let go of its files.
            for (var i = 0; i < 20 && Directory.Exists(folder); i++)
                try { Directory.Delete(folder, recursive: true); }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Thread.Sleep(150); }
    }
}
