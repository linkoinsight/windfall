using System.Diagnostics;
using System.Windows.Threading;
using Windfall.Core.Audit;
using Windfall.Core.Models;
using Windfall.Daemon.UI;
using Windfall.Native.Win32;

namespace Windfall.Daemon;

/// <summary>Asking in writing. What is typed goes the same way as what is said, from the window that was in front.</summary>
public partial class App
{
    // From one press to the next. Longer, and somebody who starts and ends listening gets a line to write in.
    private const int TwiceWithinMs = 400;
    private long _pressedMs;

    private TypeWindow? _typing;
    private int _isTyping, _isToldOfNone;
    private IDisposable? _still;
    // The one who asked last did it in writing, so that is how they answer too.
    private volatile bool _isWritten;
    // A question that was asked in the morning is not what somebody types about in the afternoon. Whoever speaks has ended the conversation long before.
    private static readonly TimeSpan StaysOpen = TimeSpan.FromMinutes(15);
    private long _openedMs;

    private string TypeKeysText => $"{TalkKeysText} twice";

    /// <param name="why">Why it comes up, when it is not what they asked for.</param>
    private async Task TypeAsync(string? why = null)
    {
        var clock = Stopwatch.StartNew();
        if (Interlocked.Exchange(ref _isTyping, 1) == 1)
        {
            await Dispatcher.InvokeAsync(() => _typing?.TakeKeyboard(), DispatcherPriority.Send);
            return;
        }
        _handsBefore = (_inputGuard.UsedAtMs, _inputGuard.TypedAtMs);
        // Before anything else: what they type until it has the keyboard ends up in the window they are in.
        var still = HoldStillAsync();
        if (await Task.WhenAny(still, Task.Delay(400)) != still) Say(Face.Working, "One moment, then you can type");
        await still;
        await Dispatcher.InvokeAsync(() =>
        {
            GetTypingReady();
            _typing!.IsFullLive = _safetyMode == SafetyMode.FullLive;
            _typing.Open(_capsule.Spot, _capsule.Taken, why);
        }, DispatcherPriority.Send);
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "typing_opened", _safetyMode.ToString(), "", "", why ?? "", true, $"{clock.ElapsedMilliseconds}ms"));

        if (_inputGuard.IsEmergencyStopped) Resume();
        _tts.Stop();
        // What is said in the room is not for Windfall while somebody types. A question it asked before that can be answered in writing all the same.
        var (asked, open) = (_hasAsked, _isOpen);
        _voice.StopSession();
        (_hasAsked, _isOpen) = (asked, open);
        _assistant.GetReady();
        _ = _facts.Refresh();
    }

    /// <summary>Making a window takes longer than showing one, and somebody who has pressed the keys is typing already.</summary>
    private void GetTypingReady()
    {
        if (_typing is not null) return;
        _typing = new TypeWindow();
        _typing.Sent += words => _ = Task.Run(() => SentAsync(words));
        _typing.LeftEmpty += () => _ = Task.Run(GiveBackAsync);
        _typing.WentElsewhere += MoveAgain;
        _typing.Came += () => _ = Task.Run(HoldStillAsync);
        _typing.GetReady();
    }

    private async Task SentAsync(string words)
    {
        _lastUsed = Environment.TickCount64;
        await GiveBackAsync();
        _ = Dispatcher.BeginInvoke(() => _capsule.Say(Face.Hearing, words, TimeSpan.FromSeconds(8)));
        _voice.Write(words);
    }

    /// <summary>The keyboard goes back to the window it came from, before anything is done there.</summary>
    private async Task GiveBackAsync()
    {
        try
        {
            var over = await Dispatcher.InvokeAsync(() => { _typing?.PutAway(); return _typing?.Over ?? nint.Zero; });
            // Windows does it by itself as a rule. A window that has just come back needs a moment to find its cursor again.
            for (var clock = Stopwatch.StartNew(); over != nint.Zero && NativeMethods.GetForegroundWindow() != over && clock.ElapsedMilliseconds < 600; await Task.Delay(20))
                if (clock.ElapsedMilliseconds > 60) WindowEnumerator.FocusWindow(over);
            await Task.Delay(40);
        }
        finally
        {
            MoveAgain();
            Volatile.Write(ref _isTyping, 0);
        }
    }

    // Whether they are in the line just now. It can be over before the screen has come to rest for it.
    private volatile bool _isWriting;

    private async Task HoldStillAsync()
    {
        _isWriting = true;
        if (Volatile.Read(ref _still) is not null || await _executor.HoldStillAsync() is not { } still) return;
        // Somebody else got there first, or they have gone again meanwhile.
        if (Interlocked.CompareExchange(ref _still, still, null) is not null) still.Dispose();
        else if (!_isWriting && Interlocked.CompareExchange(ref _still, null, still) == still) still.Dispose();
    }

    /// <summary>Nothing is held still while a question is on the screen, and it is only just being taken away.</summary>
    private void HoldStillAgain() => _ = Task.Run(async () =>
    {
        await Task.Delay(100);
        // With words begun they may have gone to another window, and the line stays where it is.
        if (_isWriting) await HoldStillAsync();
    });

    private void MoveAgain()
    {
        _isWriting = false;
        Interlocked.Exchange(ref _still, null)?.Dispose();
    }
}
