using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Core.Audit;
using Windfall.Core.Macros;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Xunit;
using TextBox = System.Windows.Controls.TextBox;

namespace Windfall.Tests;

/// <summary>What is typed to Windfall means what it means when it is said, and nobody has to speak for it.</summary>
public sealed partial class VoiceSessionTests
{
    [Fact]
    public async Task WhatIsTyped_IsPassedOnAtOnce_WhetherOrNotAnybodyListens()
    {
        if (_voice is null) return;
        var passedOn = new List<VoiceUtteranceEvent>();
        _voice.UtteranceRecognized += e => { lock (passedOn) passedOn.Add(e); };
        Assert.False(_voice.IsSessionActive);
        // One that sounds unfinished is waited for when it is said. Enter has been pressed after this one.
        _voice.Write("  Put the letter in ");
        Assert.True(await _arrived.WaitAsync(1200)); // Said, it is waited for in 1.35 seconds.
        _voice.Write("Hey Windfall, open Spotify");
        Assert.True(await _arrived.WaitAsync(2000));
        await Task.Delay(50);
        lock (passedOn) Assert.Equal(["Put the letter in", "open Spotify"], passedOn.Select(e => e.Transcript));
        lock (passedOn) Assert.All(passedOn, e => Assert.True(e.IsWritten));
        Assert.False(_voice.IsSessionActive);
    }

    [Fact]
    public async Task StopYesAndThanks_MeanTheSameWhenTyped()
    {
        if (_voice is null) return;
        var (stopped, answered) = (0, new List<string>());
        _voice.LocalStopWordTriggered += _ => stopped++;
        _voice.Answers = (said, _) => { if (said != "yes") return false; answered.Add(said); return true; };
        _voice.Write("stop");
        _voice.Write("yes");
        _voice.Write("Thanks!");
        _voice.Write("   ");
        Assert.Equal(1, stopped);
        Assert.Equal(["yes"], answered);
        Assert.False(await _arrived.WaitAsync(200));
    }

    [Fact]
    public async Task WithoutAMicrophone_NothingLargeIsFetched()
    {
        if (_tts is null) return;
        var (fetched, told) = (0, 0);
        using var voice = new VoiceSessionController(_tts, new WakePhrase("Hey Windfall"), false, (_, _) => { fetched++; return Task.FromResult<ISpeechRecognizer>(new Deaf()); }) { HasMicrophone = () => false };
        voice.NoMicrophone += () => told++;
        await voice.StartSessionAsync();
        await voice.SetWakeWordEnabledAsync(true);
        Assert.Equal((0, 2), (fetched, told));
        Assert.False(voice.IsSessionActive);

        // Nor is the one that is here already read into memory.
        using var ready = new VoiceSessionController(_tts, new WakePhrase("Hey Windfall"), false, (_, _) => { fetched++; return Task.FromResult<ISpeechRecognizer>(new Deaf()); }, openMic: () => throw new InvalidOperationException(), isModelOnDisk: () => true) { HasMicrophone = () => false };
        ready.NoMicrophone += () => told++;
        await ready.StartSessionAsync();
        Assert.Equal((0, 3), (fetched, told));
        Assert.False(ready.IsSessionActive);
    }
}

public sealed class WhatIsKeptOfARequestTests
{
    [Theory]
    [InlineData("log in with the password sommar", true)]
    [InlineData("the pin is 4711", true)]
    [InlineData("pay with 4111 1111 1111 1111", true)]
    [InlineData("pin Spotify to the taskbar", false)]
    [InlineData("call 08 123 456 78 at 5", false)]
    [InlineData("open Notepad", false)]
    public void ASecret_IsKnownByWhatIsSaidOfIt(string said, bool isSecret) => Assert.Equal(isSecret, SecretFields.MayHold(said));

    [Theory]
    [InlineData(true, "enter my pin", "4711")]
    [InlineData(true, "4111 1111", "1111 1111")]
    [InlineData(true, "my password is hunter", "open Notepad")]
    [InlineData(false, "pin Spotify to the taskbar", "and open it")]
    [InlineData(false)]
    public void ASecretSaidInParts_IsKnownToo(bool isSecret, params string[] said) => Assert.Equal(isSecret, SecretFields.MayHold(said));
}

public sealed partial class CapsuleOnRealWindowTests
{
    private static TextBox Line(TypeWindow window) => (TextBox)window.FindName("Words");

    private static void Press(TypeWindow window, Key key) =>
        Line(window).RaiseEvent(new System.Windows.Input.KeyEventArgs(Keyboard.PrimaryDevice, (HwndSource)PresentationSource.FromVisual(window)!, 0, key) { RoutedEvent = Keyboard.PreviewKeyDownEvent });

    [Fact]
    public Task WhatIsWritten_IsSentWithEnter_AndCanBeFetchedBack() => OnScreen(async _ =>
    {
        var window = new TypeWindow();
        var (sent, left) = (new List<string>(), 0);
        window.Sent += sent.Add;
        window.LeftEmpty += () => left++;
        window.Open(null, 0);
        Assert.True(await Until(() => window.IsVisible));
        Press(window, Key.Enter);
        Assert.Empty(sent);
        Assert.True(window.IsVisible);

        Line(window).Text = " open Notepad ";
        Press(window, Key.Enter);
        Assert.Equal(["open Notepad"], sent);
        Assert.False(window.IsVisible);
        Assert.Equal(0, left);

        window.Open(null, 0, "No microphone was found, so type it instead.");
        Assert.True(((UIElement)window.FindName("Why")).IsVisible);
        Assert.Equal("", Line(window).Text);
        Press(window, Key.Up);
        Assert.Equal("open Notepad", Line(window).Text);
        Press(window, Key.Down);
        Assert.Equal("", Line(window).Text);
        // What they are writing is not thrown away for what they wrote before.
        Line(window).Text = "open";
        Press(window, Key.Up);
        Assert.Equal("open", Line(window).Text);
        Press(window, Key.Escape);
        Assert.False(window.IsVisible);
        Assert.Equal(1, left);
        Assert.Single(sent);
        window.Open(null, 0);
        Assert.Equal("", Line(window).Text);
        window.PutAway();
    });

    [Fact]
    public Task APasswordOrACardNumber_IsNotThereForTheNextOneWhoPressesUp() => OnScreen(async _ =>
    {
        var window = new TypeWindow();
        var sent = new List<string>();
        window.Sent += sent.Add;
        foreach (var words in new[] { "open Notepad", "my password is sommar", "pay with 4111 1111 1111 1111" })
        {
            window.Open(null, 0);
            Assert.True(await Until(() => window.IsVisible));
            Line(window).Text = words;
            Press(window, Key.Enter);
        }
        Assert.Equal(3, sent.Count);
        window.Open(null, 0);
        Press(window, Key.Up);
        Assert.Equal("open Notepad", Line(window).Text);
        window.PutAway();
    });

    [Fact]
    public Task TypingInstead_IsOfferedWhileItListens_AndUnderWhatCanBeAnswered() => OnScreen(async capsule =>
    {
        var asked = 0;
        capsule.TypeClicked += () => asked++;
        bool IsOffered() => ((UIElement)capsule.FindName("Type")).Visibility == Visibility.Visible;
        capsule.Say(Face.Listening);
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.True(IsOffered());
        Click(Find(capsule, "Type"));
        Assert.Equal(1, asked);
        Assert.True(capsule.Taken > 0);
        capsule.Say(Face.Hearing, "open");
        Assert.False(IsOffered());
        capsule.Say(Face.Listening, "Let go to write it, Esc to drop it");
        Assert.False(IsOffered());

        capsule.Answer("Weather", "For which town?", TimeSpan.Zero);
        Assert.False(Find(capsule, "Second").IsVisible);
        capsule.Answer("Weather", "For which town?", TimeSpan.Zero, mayReply: true);
        Assert.True(await Until(() => Find(capsule, "Second").IsVisible));
        Assert.Equal("Reply", Find(capsule, "Second").Content);
        Click(Find(capsule, "Second"));
        Assert.Equal(2, asked);
        // The question is still there to read.
        capsule.Say(Face.Rest);
        Assert.Equal(Face.Answer, capsule.Face);
        Assert.Equal("For which town?", capsule.BodyText);
        capsule.Dismiss();
        Assert.Equal(0, capsule.Taken);
    });
}

public sealed class HeldStillTests
{
    /// <summary>They are asked to keep their hands off only when something is really done.</summary>
    [Fact]
    public async Task ToWaitOrToOnlyLook_IsNotToUseTheScreen()
    {
        var audit = Path.Combine(Path.GetTempPath(), $"windfall-{Guid.NewGuid():N}.jsonl");
        var registry = new ElementRegistry();
        var executor = new InputExecutor(registry, new UiTreeInspector(registry), new RiskPolicyEngine(), new GlobalInputGuard(), new AuditLogger(audit), new MacroStore());
        var acts = 0;
        executor.Acts = _ => acts++;
        var click = new ActionBatchRequest([new ActionStep(ActionKind.ClickXy, X: 1, Y: 1)], DryRunOverride: true);
        var what = new ActionBatchRequest([new ActionStep(ActionKind.WaitMs, TimeoutMs: 1)]);
        try
        {
            await executor.ExecuteBatchAsync(what, SafetyMode.DryRun, new WindfallConfig());
            await executor.ExecuteBatchAsync(click, SafetyMode.TieredLive, new WindfallConfig());
            await executor.ExecuteBatchAsync(what, SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal((0, false), (acts, executor.IsOnScreen));
        }
        finally { if (File.Exists(audit)) File.Delete(audit); }
    }

    [Fact]
    public async Task NothingIsDoneOnTheScreen_WhileSomebodyWrites()
    {
        var audit = Path.Combine(Path.GetTempPath(), $"windfall-{Guid.NewGuid():N}.jsonl");
        var registry = new ElementRegistry();
        var executor = new InputExecutor(registry, new UiTreeInspector(registry), new RiskPolicyEngine(), new GlobalInputGuard(), new AuditLogger(audit), new MacroStore());
        try
        {
            var still = await executor.HoldStillAsync();
            Assert.NotNull(still);
            var batch = executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.WaitMs, TimeoutMs: 1)]), SafetyMode.DryRun, new WindfallConfig());
            await Task.Delay(150);
            Assert.False(batch.IsCompleted);
            still.Dispose();
            // Let go of twice, it would let two things be done at once.
            still.Dispose();
            // The first look at the windows takes long on a computer that has just started.
            await batch.WaitAsync(TimeSpan.FromSeconds(30));

            // A question holds everything still already, and what is written may be the answer to it.
            var answer = new TaskCompletionSource<bool>();
            var asking = executor.AskAloneAsync(() => answer.Task, CancellationToken.None);
            Assert.Null(await executor.HoldStillAsync());
            answer.SetResult(true);
            Assert.True(await asking);
            using var again = await executor.HoldStillAsync();
            Assert.NotNull(again);
        }
        finally { File.Delete(audit); }
    }
}

public sealed partial class CapsuleOnRealWindowTests
{
    [Fact]
    public Task TheLine_HasTheKeyboard_AndGivesItUp() => OnScreen(async _ =>
    {
        var window = new TypeWindow();
        window.GetReady();
        Assert.True(await Until(() => !window.IsVisible));
        var own = new WindowInteropHelper(window).Handle;
        for (var round = 0; round < 3; round++)
        {
            var clock = System.Diagnostics.Stopwatch.StartNew();
            window.Open(null, 0);
            Console.WriteLine($"opened after {clock.ElapsedMilliseconds} ms, active {window.IsActive}, front {Windfall.Native.Win32.NativeMethods.GetForegroundWindow() == own}, focused {Line(window).IsKeyboardFocused}");
            Assert.True(await Until(() => Windfall.Native.Win32.NativeMethods.GetForegroundWindow() == own, 2000));
            await Task.Delay(300);
            Assert.True(Windfall.Native.Win32.NativeMethods.GetForegroundWindow() == own);
            Assert.True(Line(window).IsKeyboardFocused);
            window.PutAway();
            Assert.True(await Until(() => Windfall.Native.Win32.NativeMethods.GetForegroundWindow() != own, 2000));
        }
    });
}
