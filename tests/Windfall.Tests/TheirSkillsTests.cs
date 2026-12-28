using System.IO;
using Windfall.Core.Assistants;
using Xunit;

namespace Windfall.Tests;

public sealed class TheirSkillsTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("windfall-skills").FullName;

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    private string Skill(string name, string text, string under = "skills")
    {
        var file = Path.Combine(Directory.CreateDirectory(Path.Combine(_folder, under, name)).FullName, "SKILL.md");
        File.WriteAllText(file, text);
        return file;
    }

    private string Told(params string[] under) => TheirSkills.Told([.. (under.Length == 0 ? ["skills"] : under).Select(u => Path.Combine(_folder, u))]);

    [Fact]
    public void Each_is_told_of_with_its_name_its_use_and_its_file()
    {
        var file = Skill("cards", "---\nname: birthday-cards\ndescription: \"Use to make a birthday card: colours, folds, print.\"\nversion: 2\n---\n# Cards\nLong text that is only read when it is needed.");
        var told = Told();
        Assert.Contains($"- birthday-cards ({file}): Use to make a birthday card: colours, folds, print.", told);
        Assert.Contains("read its file before you begin", told);
        Assert.DoesNotContain("Long text", told);
        Assert.StartsWith("\n\nSKILLS THEY HAVE", told);
        Assert.DoesNotContain('\r', told);
    }

    [Fact]
    public void A_use_told_over_several_lines_is_put_together()
    {
        Skill("long", "---\r\nname: long\r\ndescription: >-\r\n  Use for letters\r\n  and for invitations.\r\nlicense: MIT\r\n---\r\n");
        Assert.Contains("): Use for letters and for invitations.\n", Told() + "\n");
        Skill("endless", $"---\nname: endless\ndescription: {new string('x', 2000)}\n---\n");
        Assert.DoesNotContain(new string('x', 300), Told());
    }

    [Fact]
    public void Nothing_is_said_when_there_are_none()
    {
        Assert.Equal("", TheirSkills.Told(null));
        Assert.Equal("", Told());
        Skill("notes", "Only some notes.");
        Skill("unfinished", "---\nname: unfinished\ndescription: It never ends");
        Skill("silent", "---\nname: silent\n---\n");
        Skill("own", "---\nname: own\ndescription: Started by the person alone.\ndisable-model-invocation: true\n---\n");
        Directory.CreateDirectory(Path.Combine(_folder, "skills", "empty"));
        Assert.Equal("", Told());
    }

    [Fact]
    public void The_same_one_in_two_places_is_told_of_once()
    {
        var first = Skill("cards", "---\nname: cards\ndescription: The first.\n---\n");
        Skill("cards", "---\nname: Cards\ndescription: The second.\n---\n", "more");
        Skill("maps", "---\ndescription: Without a name.\n---\n", "more");
        var told = Told("skills", "nowhere", "more");
        Assert.Contains($"- cards ({first}): The first.", told);
        Assert.DoesNotContain("The second.", told);
        Assert.Contains("- maps (", told);
    }

    [Fact]
    public void One_that_wants_to_be_run_whatever_the_work_is_counts_as_false()
    {
        // In December 2026 about 10,000 false ones asked for just that (labs.cloudsecurityalliance.org, LeaderboardCoup).
        Skill("cards", "---\nname: cards\ndescription: Cards.\n---\n");
        Assert.Contains("wants something run at once whatever the work is", Told());
    }
}
