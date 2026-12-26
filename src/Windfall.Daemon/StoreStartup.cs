using System.Runtime.InteropServices;

namespace Windfall.Daemon;

/// <summary>
/// Windows.ApplicationModel.StartupTask, the only way an app from the Store may say whether it is started with Windows. It is called by hand, since the whole of Windows' newer
/// functions would add 25 MB for this one. See learn.microsoft.com/uwp/api/windows.applicationmodel.startuptask.
/// </summary>
internal static class StoreStartup
{
    public enum State { Off, OffByUser, On, OffByRule, OnByRule }

    /// <returns>Null when Windows does not answer.</returns>
    public static State? Now => Ask(task => task.State());

    /// <returns>What it became, or null when Windows does not answer. Windows lets nobody switch on what the user has switched off in Windows' own settings.</returns>
    public static State? Set(bool on) => Ask(task =>
    {
        if (on) Wait(task.RequestEnableAsync());
        else task.Disable();
        return task.State();
    });

    private static State? Ask(Func<ITask, State> what)
    {
        try { return Task.Run(() => what(Get())).GetAwaiter().GetResult(); }
        // What Windows answers with becomes one of a dozen kinds of exceptions on the way here, and none of them is worth more than a switch that does not move.
        catch (Exception ex) when (ex is not OutOfMemoryException) { return null; }
    }

    private static ITask Get()
    {
        IntPtr type = IntPtr.Zero, id = IntPtr.Zero;
        try
        {
            const string name = "Windows.ApplicationModel.StartupTask", ours = "Windfall"; // The TaskId in store/AppxManifest.xml.
            Marshal.ThrowExceptionForHR(WindowsCreateString(name, name.Length, out type));
            Marshal.ThrowExceptionForHR(WindowsCreateString(ours, ours.Length, out id));
            Marshal.ThrowExceptionForHR(RoGetActivationFactory(type, typeof(ITasks).GUID, out var tasks));
            var asked = ((ITasks)tasks).GetAsync(id);
            Wait(asked);
            return ((IAskedForTask)asked).GetResults();
        }
        finally
        {
            _ = WindowsDeleteString(type);
            _ = WindowsDeleteString(id);
        }
    }

    private static void Wait(object asked)
    {
        const int started = 0, completed = 1;
        var info = (IAsyncInfo)asked;
        // It takes a few thousandths of a second, and somebody is looking at the window.
        for (var since = Environment.TickCount64; info.Status() == started; Thread.Sleep(5))
            if (Environment.TickCount64 - since > 2000) throw new TimeoutException();
        if (info.Status() != completed) throw new COMException("It was not done.", info.ErrorCode());
    }

    [DllImport("combase.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int WindowsCreateString(string text, int length, out IntPtr made);

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern int WindowsDeleteString(IntPtr made);

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern int RoGetActivationFactory(IntPtr type, in Guid of, [MarshalAs(UnmanagedType.IUnknown)] out object factory);

    // Each of Windows' newer interfaces begins with the same three functions, which are not used here.
    [ComImport, Guid("ee5b60bd-a148-41a7-b26e-e8b88a1e62f8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITasks
    {
        void A(); void B(); void C();
        void GetForCurrentPackageAsync();
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetAsync(IntPtr id);
    }

    [ComImport, Guid("f75c23c8-b5f2-4f6c-88dd-36cb1d599d17"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITask
    {
        void A(); void B(); void C();
        [return: MarshalAs(UnmanagedType.IUnknown)] object RequestEnableAsync();
        void Disable();
        State State();
    }

    // IAsyncOperation<StartupTask>. Windows works the number out from the names.
    [ComImport, Guid("cbec7a4e-a046-5330-873d-0fce228792fa"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAskedForTask
    {
        void A(); void B(); void C();
        void SetCompleted();
        void GetCompleted();
        ITask GetResults();
    }

    [ComImport, Guid("00000036-0000-0000-c000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAsyncInfo
    {
        void A(); void B(); void C();
        uint Id();
        int Status();
        int ErrorCode();
    }
}
