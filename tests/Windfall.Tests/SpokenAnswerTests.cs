using System.Windows.Controls.Primitives;
using Windfall.Daemon.UI;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

public sealed partial class CapsuleOnRealWindowTests
{
    [Fact]
    public Task AQuestion_CanBeAnsweredByVoice_ButNotASeriousOne() => OnScreen(async capsule =>
    {
        var answer = capsule.AskAsync("Use your screen?", "For a while.", "Let it", aloud: "yes");
        // Begun before the question was there, it was about something else.
        Assert.True(capsule.Hear("yes", DateTime.UtcNow - TimeSpan.FromSeconds(1)));
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Assert.False(answer.IsCompleted);
        Assert.False(capsule.Hear("open Paint", DateTime.UtcNow));
        // Words that are a yes only in a language that nobody here speaks.
        Assert.False(capsule.Hear("tak", DateTime.UtcNow, ["da", "en"]));
        Assert.True(capsule.Hear("yes", DateTime.UtcNow));
        Assert.True(await answer);
        Assert.False(capsule.Hear("yes", DateTime.UtcNow));

        answer = capsule.AskAsync("Run this?", "It may cost you money.", "Run it", serious: true, aloud: "yes");
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Assert.True(capsule.Hear("yes", DateTime.UtcNow));
        await Task.Delay(200);
        Assert.False(answer.IsCompleted);
        Assert.True(capsule.Hear("no", DateTime.UtcNow));
        Assert.False(await answer);
    });

    [Fact]
    public Task ASeriousQuestion_IsAnsweredAloudWithTheNumberBesideIt() => OnScreen(async capsule =>
    {
        var spell = new[] { SpelledNumbers.In("en"), SpelledNumbers.In("sv") };
        var answer = capsule.AskAsync("Delete these files?", "Something may be lost for good.", "Delete them", serious: true, aloud: "yes", spell: spell);
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        var number = NumberShown(capsule);
        Assert.InRange(number, 21, 98);
        // Without the number, and with another one, it is heard and stays open.
        Assert.True(capsule.Hear("yes", DateTime.UtcNow, ["en"]));
        Assert.True(capsule.Hear($"{number}", DateTime.UtcNow, ["en"]));
        Assert.True(capsule.Hear($"yes, {(number == 47 ? 48 : 47)}", DateTime.UtcNow, ["en"]));
        // Begun before the question could be read.
        Assert.True(capsule.Hear($"yes, {number}", DateTime.UtcNow - TimeSpan.FromMinutes(1), ["en"]));
        await Task.Delay(200);
        Assert.False(answer.IsCompleted);
        Assert.True(capsule.Hear($"Yes, {SpelledNumbers.In("en")(number)}.", DateTime.UtcNow, ["en"]));
        Assert.True(await answer.WaitAsync(TimeSpan.FromSeconds(10)));

        // A no is one with a number as well, whichever it is. And the number of the question before is not the one of this.
        answer = capsule.AskAsync("Delete these files?", "", "Delete them", serious: true, aloud: "yes", spell: spell);
        Assert.True(await Until(() => Find(capsule, "Second").IsEnabled));
        Assert.True(capsule.Hear($"yes, {number}", DateTime.UtcNow, ["en"]));
        await Task.Delay(200);
        Assert.False(answer.IsCompleted);
        number = NumberShown(capsule);
        Assert.True(capsule.Hear($"no, {number}", DateTime.UtcNow, ["en"]));
        Assert.False(await answer.WaitAsync(TimeSpan.FromSeconds(10)));

        // Never the same one twice running, and none at all when nobody can be heard.
        answer = capsule.AskAsync("Delete these files?", "", "Delete them", serious: true, aloud: "yes", spell: spell);
        Assert.NotEqual(number, NumberShown(capsule));
        capsule.Deny();
        Assert.False(await answer);
        answer = capsule.AskAsync("Delete these files?", "", "Delete them", serious: true, spell: spell);
        Assert.Equal(0, NumberShown(capsule));
        capsule.Deny();
        Assert.False(await answer);
    });

    private static int NumberShown(CapsuleWindow capsule) =>
        ((System.Windows.Controls.Panel)capsule.FindName("Body")).Children.OfType<System.Windows.Controls.TextBlock>()
            .Select(t => System.Text.RegularExpressions.Regex.Match(new System.Windows.Documents.TextRange(t.ContentStart, t.ContentEnd).Text, @"“.*, (\d+)”")).FirstOrDefault(m => m.Success) is { } found ? int.Parse(found.Groups[1].Value) : 0;

    [Fact]
    public Task AnAnswer_CanHaveAButtonForWhatItIsAbout() => OnScreen(async capsule =>
    {
        var opened = 0;
        capsule.Answer("The film", "It is ready.", TimeSpan.Zero, ("Open", () => opened++));
        Assert.True(await Until(() => IsSeen(capsule)));
        Assert.Equal("Open", Find(capsule, "Second").Content);
        Click(Find(capsule, "Second"));
        Assert.Equal(1, opened);
        capsule.Answer("Weather", "Sunny.", TimeSpan.Zero);
        Assert.NotEqual(System.Windows.Visibility.Visible, Find(capsule, "Second").Visibility);
    });
}
