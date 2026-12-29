using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.FastPath;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>Offline voice typing across all 26 spoken languages ("skriv: …", "diktera …", "dictate until I say stop"), while keeping Ctrl+Space single-purpose.</summary>
[Collection("RealWindow")]
public sealed class MultilingualDictationTests
{
    [Fact]
    public void EverySpokenLanguage_SupportsColonDictation_DictateVerb_AndContinuousStartStop()
    {
        using var file = typeof(SpokenCommands).Assembly.GetManifestResourceStream("spoken.json")!;
        using var doc = JsonDocument.Parse(file);

        var languages = 0;
        foreach (var lang in doc.RootElement.EnumerateObject())
        {
            languages++;
            var typeVerbs = lang.Value.GetProperty("type").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var dictateVerbs = lang.Value.GetProperty("dictate").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var starts = lang.Value.GetProperty("dictateStart").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var stops = lang.Value.GetProperty("dictateStop").EnumerateArray().Select(e => e.GetString()!).ToArray();

            Assert.NotEmpty(typeVerbs);
            Assert.NotEmpty(dictateVerbs);
            Assert.NotEmpty(starts);
            Assert.NotEmpty(stops);

            // "<type-verb>: <literal>" works in every language, even when the payload mentions an email.
            var colonMatch = LocalIntentRouter.TryMatch($"{typeVerbs[0]}: Hej Anna, vi ses kl 15.");
            Assert.NotNull(colonMatch);
            Assert.Equal(ActionKind.SetValueOrType, Assert.Single(colonMatch!.Steps).Kind);
            Assert.Equal("Hej Anna, vi ses kl 15.", colonMatch.Steps[0].Text);

            // "<dictate-verb> <literal>" works in every language verbatim.
            foreach (var verb in dictateVerbs)
            {
                var dMatch = LocalIntentRouter.TryMatch($"{verb} Turn left and right, note book!");
                Assert.NotNull(dMatch);
                Assert.Equal("Turn left and right, note book!", Assert.Single(dMatch!.Steps).Text);
            }

            // Every continuous dictation start phrase is recognised and never misrouted as one-shot typing.
            foreach (var start in starts)
            {
                Assert.True(SpokenCommands.TryMatchStartDictation(start, out var initial), $"{lang.Name}: '{start}' did not start dictation");
                Assert.Null(initial);
                Assert.Null(LocalIntentRouter.TryMatch(start));
            }

            // Start phrase with initial text after a colon starts dictation and keeps the initial text.
            Assert.True(SpokenCommands.TryMatchStartDictation($"{starts[0]}: Första meningen.", out var first), $"{lang.Name}: '{starts[0]}: ...'");
            Assert.Equal("Första meningen.", first);

            // Every stop dictation phrase is recognised.
            foreach (var stop in stops)
                Assert.True(SpokenCommands.IsStopDictation(stop), $"{lang.Name}: '{stop}' did not stop dictation");
        }

        Assert.Equal(26, languages);
    }

    [Fact]
    public void ColonAndDictateVerb_TypeLiterally_WhileOrdinaryCompositionStillGoesToAssistant()
    {
        // Without a colon, composition requests go to the assistant.
        Assert.Null(LocalIntentRouter.TryMatch("skriv ett mejl till Anna om mötet"));
        Assert.Null(LocalIntentRouter.TryMatch("write an email to Anna"));
        Assert.Null(LocalIntentRouter.TryMatch("schreibe eine Nachricht an Peter"));

        // With an explicit colon or dictate verb, the exact text is typed offline with zero AI tokens.
        Assert.Equal("ett mejl till Anna om mötet", LocalIntentRouter.TryMatch("skriv: ett mejl till Anna om mötet")!.Steps[0].Text);
        Assert.Equal("an email to Anna", LocalIntentRouter.TryMatch("type: an email to Anna")!.Steps[0].Text);
        Assert.Equal("eine Nachricht an Peter", LocalIntentRouter.TryMatch("schreibe: eine Nachricht an Peter")!.Steps[0].Text);
        Assert.Equal("ett mejl till Anna", LocalIntentRouter.TryMatch("Snälla diktera ett mejl till Anna")!.Steps[0].Text);
        Assert.Equal("something polite", LocalIntentRouter.TryMatch("Please dictate: something polite")!.Steps[0].Text);

        // Existing compound "skriv ... och tryck på enter" without colon keeps working.
        var enterMatch = LocalIntentRouter.TryMatch("skriv Hej på dig och tryck på enter");
        Assert.NotNull(enterMatch);
        Assert.Equal(2, enterMatch!.Steps.Count);
        Assert.Equal("Hej på dig", enterMatch.Steps[0].Text);
        Assert.Equal("Enter", enterMatch.Steps[1].Keys);
    }

    [Fact]
    public void DictationChunkFormatting_SpacesSentencesCleanly()
    {
        Assert.Equal("Hej Anna.", SpokenCommands.FormatDictationChunk("  Hej Anna.  ", isFirstChunk: true));
        Assert.Equal(" Vi ses imorgon.", SpokenCommands.FormatDictationChunk("Vi ses imorgon.", isFirstChunk: false));
        Assert.Equal("!", SpokenCommands.FormatDictationChunk("!", isFirstChunk: false));
        Assert.Equal("", SpokenCommands.FormatDictationChunk("   ", isFirstChunk: false));
    }

    private sealed class Deaf : ISpeechRecognizer
    {
        public string Recognize(float[] samples) => string.Empty;
        public void Dispose() { }
    }

    [Fact]
    public async Task ContinuousDictation_PassesGoodbyesThrough_AndStopsCleanlyWithoutEmergencyStop()
    {
        LocalTtsEngine? tts;
        try { tts = new LocalTtsEngine { Enabled = false }; }
        catch (Exception) { return; }

        using (tts)
        {
            var dictating = false;
            var emergencyStops = 0;
            var dictationStops = 0;
            var emitted = new List<string>();
            var arrived = new SemaphoreSlim(0);

            using var voice = new VoiceSessionController(tts, new WakePhrase("Hey Windfall"), true, (_, _) => Task.FromResult<ISpeechRecognizer>(new Deaf()))
            {
                EndAfterSilence = TimeSpan.Zero,
                IsDictating = () => dictating
            };
            voice.LocalStopWordTriggered += _ => emergencyStops++;
            voice.DictationStopRequested += () => { dictationStops++; dictating = false; };
            voice.UtteranceRecognized += e => { lock (emitted) emitted.Add(e.Transcript); arrived.Release(); };

            voice.OnHeard("Hey Windfall.", TimeSpan.FromSeconds(1));
            Assert.True(voice.IsSessionActive);

            dictating = true;
            // Goodbyes and sentences containing "stop" must be typed verbatim while dictating.
            voice.OnHeard("Thanks, that's all.", TimeSpan.FromSeconds(1));
            Assert.True(await arrived.WaitAsync(TimeSpan.FromSeconds(20)));
            voice.OnHeard("I told her stop running.", TimeSpan.FromSeconds(1));
            Assert.True(await arrived.WaitAsync(TimeSpan.FromSeconds(20)));
            Assert.True(voice.IsSessionActive);

            // Saying "stop" or "sluta diktera" ends dictation without latching Emergency Stop or typing the word.
            voice.OnHeard("Stopp.", TimeSpan.FromSeconds(1));
            Assert.Equal(1, dictationStops);
            Assert.Equal(0, emergencyStops);
            Assert.False(dictating);

            dictating = true;
            voice.OnHeard("Sluta diktera.", TimeSpan.FromSeconds(1));
            Assert.Equal(2, dictationStops);
            Assert.Equal(0, emergencyStops);
            Assert.False(dictating);

            Assert.Equal(["Thanks, that's all.", "I told her stop running."], emitted);
        }
    }

    [Fact]
    public void DictationFocusLock_StopsWithMessage_WhenWindowFieldOrPasswordChanges()
    {
        var session = new DictationSession();

        // Refuses to start without a valid editable non-password target.
        Assert.False(session.Start(null));
        Assert.False(session.Start(new DictationTarget(0, "42.1", "Edit", "body", "Body")));
        Assert.False(session.Start(new DictationTarget(100, "42.1", "Edit", "pw", "Password", IsPassword: true)));
        Assert.False(session.IsActive);

        var draftField = new DictationTarget(100, "42.100.1", "Edit", "draft", "Draft");
        Assert.True(session.Start(draftField));
        Assert.True(session.IsActive);

        // Same window & field types cleanly with sentence spacing.
        var first = session.NextChunk("First sentence.", draftField);
        Assert.Equal(DictationStepKind.Type, first.Kind);
        Assert.Equal("First sentence.", first.Text);

        var second = session.NextChunk("Second sentence.", draftField);
        Assert.Equal(DictationStepKind.Type, second.Kind);
        Assert.Equal(" Second sentence.", second.Text);

        // Switching to a different window (e.g. a chat popping up) stops immediately without typing.
        var chatWindow = new DictationTarget(200, "42.200.1", "Edit", "chat", "Message");
        var leftWindow = session.NextChunk("Should never enter chat", chatWindow);
        Assert.Equal(DictationStepKind.Stopped, leftWindow.Kind);
        Assert.Null(leftWindow.Text);
        Assert.Equal(DictationTarget.LeftFieldMessage, leftWindow.Message);
        Assert.False(session.IsActive);

        // Switching to a different field in the SAME window also stops immediately without typing.
        Assert.True(session.Start(draftField));
        var otherFieldSameWindow = new DictationTarget(100, "42.100.2", "Edit", "subject", "Subject");
        var leftField = session.NextChunk("Should never enter subject", otherFieldSameWindow);
        Assert.Equal(DictationStepKind.Stopped, leftField.Kind);
        Assert.Null(leftField.Text);
        Assert.Equal(DictationTarget.LeftFieldMessage, leftField.Message);
        Assert.False(session.IsActive);

        // Focus lost (e.g. private window or desktop) stops cleanly.
        Assert.True(session.Start(draftField));
        var lostFocus = session.NextChunk("Should never type", null);
        Assert.Equal(DictationStepKind.Stopped, lostFocus.Kind);
        Assert.Null(lostFocus.Text);
        Assert.Equal(DictationTarget.LeftFieldMessage, lostFocus.Message);

        // Fallback matching when UIA omits RuntimeKey still catches field swaps by AutomationId/Name/ControlType.
        var noKeyA = new DictationTarget(300, null, "Edit", "fieldA", "Notes");
        var noKeyB = new DictationTarget(300, null, "Edit", "fieldB", "Search");
        Assert.True(session.Start(noKeyA));
        Assert.Equal(DictationStepKind.Type, session.NextChunk("Still in A.", noKeyA).Kind);
        var swapped = session.NextChunk("Must not land in B.", noKeyB);
        Assert.Equal(DictationStepKind.Stopped, swapped.Kind);
        Assert.Null(swapped.Text);
        Assert.Equal(DictationTarget.LeftFieldMessage, swapped.Message);
    }

    [Fact]
    public void DictationFocusLock_RealWindow_DistinguishesTwoFieldsInSameWindow()
    {
        var ready = new ManualResetEventSlim();
        Window form = null!;
        long handle = 0;

        var thread = new Thread(() =>
        {
            NativeMethods.EnablePerMonitorDpiV2();
            var panel = new StackPanel();
            var draft = new TextBox { Name = "DraftBox", Margin = new Thickness(4) };
            System.Windows.Automation.AutomationProperties.SetName(draft, "Draft");
            var chat = new TextBox { Name = "ChatBox", Margin = new Thickness(4) };
            System.Windows.Automation.AutomationProperties.SetName(chat, "Chat");
            panel.Children.Add(draft);
            panel.Children.Add(chat);

            form = new Window
            {
                Title = "Windfall dictation lock test",
                Content = panel,
                Width = 260,
                Height = 160,
                ShowActivated = false,
                ShowInTaskbar = false,
                WindowStartupLocation = WindowStartupLocation.Manual,
                Left = 40,
                Top = 40
            };
            form.ContentRendered += (_, _) =>
            {
                handle = new WindowInteropHelper(form).Handle.ToInt64();
                ready.Set();
            };
            form.Closed += (_, _) => System.Windows.Threading.Dispatcher.CurrentDispatcher.InvokeShutdown();
            form.Show();
            System.Windows.Threading.Dispatcher.Run();
        }) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        Assert.True(ready.Wait(TimeSpan.FromSeconds(120)), "Dictation test window did not open.");

        try
        {
            var registry = new ElementRegistry();
            var inspector = new UiTreeInspector(registry);
            // The first time anybody asks in a process, Windows can need longer than anybody waits.
            var snap = inspector.InspectWindow(handle, new WindfallConfig());
            for (var again = 0; again < 5 && snap.RanOutOfTime; again++) snap = inspector.InspectWindow(handle, new WindfallConfig());
            var draftNode = snap.Elements.Single(e => e.Name == "Draft");
            var chatNode = snap.Elements.Single(e => e.Name == "Chat");

            var draftHandle = registry.GetHandle(draftNode.Id)!;
            var chatHandle = registry.GetHandle(chatNode.Id)!;

            var draftTarget = DictationFocus.FromLiveElement(handle, new LiveElement(draftNode, draftHandle, new nint(handle)));
            var chatTarget = DictationFocus.FromLiveElement(handle, new LiveElement(chatNode, chatHandle, new nint(handle)));

            var session = new DictationSession();
            Assert.True(session.Start(draftTarget));
            Assert.Equal(DictationStepKind.Type, session.NextChunk("Hej Anna.", draftTarget).Kind);

            // Moving keyboard focus to the second field in the same window must stop dictation immediately.
            var stopped = session.NextChunk("Skicka detta i chatten", chatTarget);
            Assert.Equal(DictationStepKind.Stopped, stopped.Kind);
            Assert.Null(stopped.Text);
            Assert.Equal(DictationTarget.LeftFieldMessage, stopped.Message);
            Assert.False(session.IsActive);
        }
        finally
        {
            form.Dispatcher.Invoke(form.Close);
            thread.Join(TimeSpan.FromSeconds(5));
        }
    }
}
