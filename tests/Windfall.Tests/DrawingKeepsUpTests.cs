using System.Runtime.InteropServices;
using System.Windows.Interop;
using System.Windows.Threading;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// On a busy computer the circles Windfall drew got a flat side: the program had not looked at the mouse since the line began, and when it did, the mouse was somewhere else.
/// </summary>
public sealed class DrawingKeepsUpTests
{
    private const int MouseMove = 0x0200;

    [Fact]
    public async Task TheProgramHasSeenTheMouse_BeforeItMovesOn()
    {
        using var canvas = new Canvas(busyFor: 120);
        for (var corner = 1; corner <= 3; corner++)
        {
            PostMessage(canvas.Handle, MouseMove, 0, 0);
            Assert.True(await WindowEnumerator.HasReadTheMouseAsync(canvas.Handle, 5000, default));
            Assert.Equal(corner, canvas.Seen);
        }
    }

    [Fact]
    public async Task AProgramThatIsStuck_IsNotWaitedForLongerThanSaid()
    {
        using var canvas = new Canvas(busyFor: 3000);
        PostMessage(canvas.Handle, MouseMove, 0, 0);
        canvas.Began.Wait(5000);
        Assert.False(await WindowEnumerator.HasReadTheMouseAsync(canvas.Handle, 50, default));
        Assert.Equal(0, canvas.Seen);
    }

    [Fact]
    public async Task WhereThereIsNoWindow_ThereIsNothingToWaitFor() => Assert.True(await WindowEnumerator.HasReadTheMouseAsync(0, 50, default));

    /// <summary>A window nobody sees, that takes its time over each move of the mouse.</summary>
    private sealed class Canvas : IDisposable
    {
        private readonly Thread _thread;
        private Dispatcher _dispatcher = null!;
        private int _seen;
        public nint Handle { get; private set; }
        public int Seen => Volatile.Read(ref _seen);
        public ManualResetEventSlim Began { get; } = new();

        public Canvas(int busyFor)
        {
            using var ready = new ManualResetEventSlim();
            _thread = new Thread(() =>
            {
                using var source = new HwndSource(new HwndSourceParameters("Canvas") { WindowStyle = 0, Width = 10, Height = 10 });
                source.AddHook((nint _, int what, nint _, nint _, ref bool _) =>
                {
                    if (what != MouseMove) return 0;
                    Began.Set();
                    Thread.Sleep(busyFor);
                    Interlocked.Increment(ref _seen);
                    return 0;
                });
                Handle = source.Handle;
                _dispatcher = Dispatcher.CurrentDispatcher;
                ready.Set();
                Dispatcher.Run();
            }) { IsBackground = true };
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.Start();
            ready.Wait();
            // It has begun to look at what comes in.
            _dispatcher.Invoke(() => { }, DispatcherPriority.ApplicationIdle);
        }

        public void Dispose()
        {
            _dispatcher.BeginInvokeShutdown(DispatcherPriority.Send);
            _thread.Join(5000);
            Began.Dispose();
        }
    }

    [DllImport("user32.dll", EntryPoint = "PostMessageW")]
    private static extern bool PostMessage(nint window, int what, nint first, nint second);
}
