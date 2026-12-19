using System.IO;
using Velopack;
using Windfall.Core.Assistants;
using Windfall.Core.Safety;

namespace Windfall.Daemon;

/// <summary>
/// Where Windfall begins. The installer runs the same program, for a moment and with nothing on the screen, when Windfall has been put on the computer and when it is
/// about to be taken away. See docs.velopack.io.
/// </summary>
internal static class Program
{
    private const string ShowName = @"Local\WindfallShow";

    /// <summary>Said by those who start Windfall without anybody having asked to see it.</summary>
    public const string Quietly = "--quietly";

    [STAThread]
    public static void Main()
    {
        VelopackApp.Build()
            .OnAfterInstallFastCallback(_ => StartWithWindows.Set(true, Environment.ProcessPath!))
            .OnBeforeUninstallFastCallback(_ => LeaveNothingBig())
            .Run();

        var app = new App();
        app.InitializeComponent();
        app.Run();
    }

    /// <summary>The other apps that can use Windfall.</summary>
    public static AppLinks Apps => new(AssistantDesk.ToolsFile(AppContext.BaseDirectory), Path.Combine(AppContext.BaseDirectory, "plugin"), Path.Combine(WindfallPaths.DataDir, "before"));

    /// <summary>Goes off when the user opens Windfall and it is already there. They want to see something.</summary>
    public static EventWaitHandle Shown() => new(false, EventResetMode.AutoReset, ShowName);

    /// <summary>What can be had again is taken away. Settings, routines and what the user has asked Windfall to remember stay, for those who come back.</summary>
    private static void LeaveNothingBig()
    {
        StartWithWindows.Set(false, "");
        // The installer waits for half a minute and no longer.
        Task.Run(Apps.LeaveAsync).Wait(TimeSpan.FromSeconds(20));
        foreach (var folder in new[] { WindfallPaths.ModelsDir, WindfallPaths.WorkDir })
            try { if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Something holds on to it. */ }
        try { File.Delete(WindfallPaths.AuditLogPath); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Something holds on to it. */ }
    }
}
