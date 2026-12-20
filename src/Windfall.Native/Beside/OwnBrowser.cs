using System.ComponentModel;
using System.Diagnostics;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32;


namespace Windfall.Native.Beside;

/// <summary>
/// Windfall's own browser: the Edge or Chrome that is on the computer, with sign-ins of its own, on a desktop of its own that is not shown. Windows keeps desktops apart,
/// so what happens there can neither be seen, come in the way nor reach the user's keyboard, mouse and clipboard. It ends when Windfall does.
/// </summary>
internal sealed class OwnBrowser : IDisposable
{
    private readonly nint _desktop, _job;
    private readonly Process _process;

    public DevTools Tools { get; }

    private OwnBrowser(nint desktop, nint job, Process process, DevTools tools) => (_desktop, _job, _process, Tools) = (desktop, job, process, tools);

    /// <summary>The browser's program file. Edge is part of Windows, but can be taken away.</summary>
    public static string? Find() => new[] { "msedge.exe", "chrome.exe" }
        .SelectMany(name => new[] { Registry.LocalMachine, Registry.CurrentUser }.Select(root => root.OpenSubKey($@"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}")))
        .Select(key => { using (key) return (key?.GetValue(null) as string)?.Trim('"'); })
        .FirstOrDefault(File.Exists);

    /// <summary>Opens it where the user can see it, to sign in. It is an ordinary window then, which Windfall has no hand in.</summary>
    public static Process? Show(string program, string profile, string address)
    {
        var start = new ProcessStartInfo(program) { UseShellExecute = false };
        foreach (var word in Words(profile)) start.ArgumentList.Add(word);
        start.ArgumentList.Add(address);
        return Process.Start(start);
    }

    private static string[] Words(string profile) => [$"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--disable-features=msImplicitSignin"];

    public static OwnBrowser Start(string program, string profile)
    {
        var to = new AnonymousPipeServerStream(PipeDirection.Out, HandleInheritability.None);
        var from = new AnonymousPipeServerStream(PipeDirection.In, HandleInheritability.None);
        nint desktop = 0, job = 0, list = 0, handles = 0;
        try
        {
            var name = $"WindfallBeside{Environment.ProcessId}";
            desktop = Beyond.CreateDesktop(name, 0, 0, 0, Beyond.GENERIC_ALL, 0);
            if (desktop == 0) throw new Win32Exception();

            job = Beyond.CreateJobObject(0, null);
            var limit = new Beyond.JOBOBJECT_EXTENDED_LIMIT_INFORMATION { LimitFlags = Beyond.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE };
            if (job == 0 || !Beyond.SetInformationJobObject(job, 9, ref limit, Marshal.SizeOf(limit))) throw new Win32Exception();

            // These two handles and nothing else go along to the browser.
            nint reads = to.ClientSafePipeHandle.DangerousGetHandle(), writes = from.ClientSafePipeHandle.DangerousGetHandle();
            handles = Marshal.AllocHGlobal(2 * nint.Size);
            Marshal.WriteIntPtr(handles, reads);
            Marshal.WriteIntPtr(handles, nint.Size, writes);
            nint size = 0;
            Beyond.InitializeProcThreadAttributeList(0, 1, 0, ref size);
            list = Marshal.AllocHGlobal(size);
            if (!Beyond.InitializeProcThreadAttributeList(list, 1, 0, ref size) ||
                !Beyond.UpdateProcThreadAttribute(list, 0, Beyond.PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles, 2 * nint.Size, 0, 0)) throw new Win32Exception();

            string[] words =
            [
                program, .. Words(profile), "--remote-debugging-pipe", $"--remote-debugging-io-pipes={reads},{writes}", "--enable-blink-features=ComputedAccessibilityInfo",
                "--mute-audio", "--window-position=0,0", "--window-size=1280,960", "about:blank"
            ];
            var command = new StringBuilder(string.Join(' ', words.Select(w => w.Contains(' ') ? $"\"{w}\"" : w)));
            var start = new Beyond.STARTUPINFOEX { AttributeList = list };
            start.StartupInfo.cb = Marshal.SizeOf(start);
            start.StartupInfo.lpDesktop = name;

            Beyond.PROCESS_INFORMATION made;
            Beyond.SetHandleInformation(reads, 1, 1);
            Beyond.SetHandleInformation(writes, 1, 1);
            try
            {
                if (!Beyond.CreateProcess(null, command, 0, 0, true, Beyond.CREATE_SUSPENDED | Beyond.EXTENDED_STARTUPINFO_PRESENT, 0, null, ref start, out made)) throw new Win32Exception();
            }
            finally
            {
                Beyond.SetHandleInformation(reads, 1, 0);
                Beyond.SetHandleInformation(writes, 1, 0);
            }
            var process = Process.GetProcessById(made.dwProcessId);
            Beyond.AssignProcessToJobObject(job, made.hProcess);
            Beyond.ResumeThread(made.hThread);
            Beyond.CloseHandle(made.hThread);
            Beyond.CloseHandle(made.hProcess);
            to.DisposeLocalCopyOfClientHandle();
            from.DisposeLocalCopyOfClientHandle();
            return new OwnBrowser(desktop, job, process, new DevTools(to, from));
        }
        catch
        {
            to.Dispose();
            from.Dispose();
            if (job != 0) Beyond.CloseHandle(job);
            if (desktop != 0) Beyond.CloseDesktop(desktop);
            throw;
        }
        finally
        {
            if (list != 0) { Beyond.DeleteProcThreadAttributeList(list); Marshal.FreeHGlobal(list); }
            if (handles != 0) Marshal.FreeHGlobal(handles);
        }
    }

    /// <summary>Closes it the ordinary way, so that its sign-ins are saved.</summary>
    public async Task CloseAsync()
    {
        try
        {
            await Tools.CallAsync("Browser.close", patienceMs: 3000);
            await _process.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
        }
        catch (Exception ex) when (ex is DevToolsProblem or TimeoutException) { /* It is ended below. */ }
        Dispose();
    }

    public void Dispose()
    {
        Tools.Dispose();
        Beyond.CloseHandle(_job);
        Beyond.CloseDesktop(_desktop);
        _process.Dispose();
    }
}
