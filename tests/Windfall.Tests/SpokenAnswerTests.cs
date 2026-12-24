using System.Windows.Controls.Primitives;
using Windfall.Daemon.UI;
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
