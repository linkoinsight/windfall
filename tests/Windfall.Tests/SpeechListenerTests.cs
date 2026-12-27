using System.IO;
using Windfall.Audio.Stt;
using Xunit;

namespace Windfall.Tests;

/// <summary>"Hey Windfall open my notes and write down that the car is ready" in one breath, spoken to a computer that is busy with something else.</summary>
public sealed class SpeechListenerTests
{
    private const string Said = "Hey Windfall open my notes and write down that the car is ready.";

    /// <summary>It takes as long as it is told to.</summary>
    private sealed class Slow(string text) : ISpeechRecognizer
    {
        public ManualResetEventSlim MayGoOn { get; } = new(false);
        public int Times;
        public string Recognize(float[] samples)
        {
            Interlocked.Increment(ref Times);
            MayGoOn.Wait(10_000);
            return text;
        }
        public void Dispose() => MayGoOn.Set();
    }

    private static IEnumerable<float[]> Sound()
    {
        using var file = typeof(SpeechListenerTests).Assembly.GetManifestResourceStream("hey-windfall-open-my-notes.raw")!;
        using var all = new MemoryStream();
        file.CopyTo(all);
        var sound = all.ToArray();
        // And then a second of quiet.
        var samples = Enumerable.Range(0, sound.Length / 2).Select(i => BitConverter.ToInt16(sound, i * 2) / 32768f).Concat(new float[16_000]).ToArray();
        return samples.Chunk(512).Where(c => c.Length == 512);
    }

    private static (List<string> Heard, Slow Recognizer) Listen(string text, bool isAwake = false, Action<SpeechListener>? then = null)
    {
        var recognizer = new Slow(text);
        var heard = new List<string>();
        using var over = new SemaphoreSlim(0);
        using (var listener = new SpeechListener(recognizer) { OnlyWakePhrase = !isAwake, MayWake = t => t.StartsWith("Hey", StringComparison.Ordinal), Wakes = t => t.StartsWith("Hey Windfall", StringComparison.Ordinal) })
        {
            // As the session does it: awake as soon as the phrase is there.
            listener.Hearing += t => { if (t.StartsWith("Hey Windfall", StringComparison.Ordinal)) listener.OnlyWakePhrase = false; };
            listener.Heard += (t, _, _) => { lock (heard) heard.Add(t); over.Release(); };
            // All of it has been said before the first look at it is ready.
            foreach (var chunk in Sound()) listener.Add(chunk);
            then?.Invoke(listener);
            recognizer.MayGoOn.Set();
            over.Wait(text == Said && then is null ? 10_000 : 700);
        }
        return (heard, recognizer);
    }

    [Fact]
    public void WhatIsSaidInTheSameBreathAsTheWakePhrase_IsHeard_AlsoWhenTheComputerIsBusy() => Assert.Equal([Said], Listen(Said).Heard);

    [Fact]
    public void WhatIsSaidToSomebodyElse_IsLookedAtOnce_AndNotTakenForAnything()
    {
        var (heard, recognizer) = Listen("And then we went to the harbour and had some ice cream.");
        Assert.Empty(heard);
        Assert.InRange(recognizer.Times, 1, 2);
    }

    /// <summary>The talk keys are pressed: what was said before that was for somebody else.</summary>
    [Fact]
    public void WhatWasSaidBeforeTheKeysWerePressed_IsNotHeard() =>
        Assert.Empty(Listen("And then we went home.", then: l => { l.ForgetAll(); l.OnlyWakePhrase = false; }).Heard);
}
