using System.IO;
using Windfall.Audio.Stt;
using Xunit;

namespace Windfall.Tests;

/// <summary>"Hey Windfall open my notes and write down that the car is ready" in one breath, spoken to a computer that is busy with something else.</summary>
public sealed class SpeechListenerTests
{
    private const string Said = "Hey Windfall open my notes and write down that the car is ready.", ToSomebodyElse = "And then we went to the harbour and had some ice cream.";

    /// <summary>It takes as long as it is told to.</summary>
    private sealed class Slow(Func<int, string> hears) : ISpeechRecognizer
    {
        public ManualResetEventSlim MayGoOn { get; } = new(false);
        public int Times;
        public string Recognize(float[] samples)
        {
            Interlocked.Increment(ref Times);
            MayGoOn.Wait(10_000);
            return hears(samples.Length);
        }
        public void Dispose() => MayGoOn.Set();
    }

    /// <summary>The sentence and a second of quiet.</summary>
    private static IEnumerable<float[]> Sound(int most = int.MaxValue)
    {
        using var file = typeof(SpeechListenerTests).Assembly.GetManifestResourceStream("hey-windfall-open-my-notes.raw")!;
        using var all = new MemoryStream();
        file.CopyTo(all);
        var sound = all.ToArray();
        return Enumerable.Range(0, Math.Min(most, sound.Length / 2)).Select(i => BitConverter.ToInt16(sound, i * 2) / 32768f).Concat(new float[16_000]).Chunk(512).Where(c => c.Length == 512);
    }

    /// <param name="sounds">All of it has been said before the first look at it is ready.</param>
    private static (List<string> Heard, int Times) Listen(Func<int, string> hears, IEnumerable<float[]> sounds, Action<SpeechListener>? then = null)
    {
        static bool IsWoken(string text) => text.StartsWith("Hey Windfall", StringComparison.Ordinal);
        using var recognizer = new Slow(hears);
        var heard = new List<string>();
        var last = Environment.TickCount64;
        using (var listener = new SpeechListener(recognizer) { OnlyWakePhrase = true, MayWake = t => t.StartsWith("Hey", StringComparison.Ordinal), Wakes = IsWoken })
        {
            // As the session does it: awake as soon as the phrase is there.
            listener.Hearing += t => { if (IsWoken(t)) listener.OnlyWakePhrase = false; };
            listener.Heard += (t, _, _) => { if (IsWoken(t)) listener.OnlyWakePhrase = false; lock (heard) if (!listener.OnlyWakePhrase) heard.Add(t); };
            foreach (var chunk in sounds) listener.Add(chunk);
            then?.Invoke(listener);
            recognizer.MayGoOn.Set();
            for (var (times, quiet) = (-1, 0); quiet < 15; Thread.Sleep(20)) (times, quiet) = (recognizer.Times, times == recognizer.Times ? quiet + 1 : 0);
        }
        return (heard, recognizer.Times);
    }

    [Fact]
    public void WhatIsSaidInTheSameBreathAsTheWakePhrase_IsHeard_AlsoWhenTheComputerIsBusy()
    {
        var (heard, times) = Listen(_ => Said, Sound());
        Assert.Equal([Said], heard);
        // Once to be woken by it, and once for what was said.
        Assert.Equal(2, times);
    }

    /// <summary>The first look has only got as far as "Hey", and somebody has said more by the time it is ready.</summary>
    [Fact]
    public void WhatIsSaidAfterIt_DoesNotMakeItForgotten() =>
        Assert.Equal([Said, "Hey"], Listen(length => length > 32_000 ? Said : "Hey", [.. Sound(), .. Sound(9_000)]).Heard);

    [Fact]
    public void WhatIsSaidToSomebodyElse_IsLookedAtOnce_AndNotTakenForAnything()
    {
        var (heard, times) = Listen(_ => ToSomebodyElse, Sound());
        Assert.Empty(heard);
        Assert.Equal(1, times);
    }

    [Fact]
    public void AConversationInTheRoom_IsNotKept_WhenTheComputerCannotKeepUpWithIt() =>
        Assert.InRange(Listen(_ => ToSomebodyElse, Enumerable.Range(0, 12).SelectMany(_ => Sound())).Times, 1, 4);

    /// <summary>The talk keys or the leaf are pressed: what was said before that was for somebody else.</summary>
    [Fact]
    public void WhatWasSaidBeforeTheyAskedToBeListenedTo_IsNotHeard() =>
        Assert.Empty(Listen(_ => ToSomebodyElse, Sound(), l => { l.ForgetAll(); l.OnlyWakePhrase = false; }).Heard);
}
