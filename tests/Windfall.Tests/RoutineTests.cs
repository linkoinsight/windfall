using System.IO;
using Windfall.Core.Assistants;
using Windfall.Core.Languages;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Xunit;

namespace Windfall.Tests;

/// <summary>What has been done once can be saved under a name, and is done again when the name is said.</summary>
public sealed class RoutineTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("windfall-routines").FullName;
    private readonly MacroStore _store;

    public RoutineTests() => _store = new MacroStore(_folder);

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    private static ActionStep Press(string name) => new(ActionKind.InvokeOrClickId, TargetName: name, Program: "OUTLOOK");

    private MacroDefinition Save(string phrase, params string[] buttons) => _store.SaveMacro(phrase, "", [phrase], [.. buttons.Select(Press)]);

    private string[] Last(int requests = 1) => [.. _store.LastSteps(requests).Select(s => s.TargetName ?? "")];

    [Fact]
    public void ARoutine_IsWhatWasDoneForTheLastRequest()
    {
        Assert.Empty(_store.LastSteps());
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("Other")]);
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("New"), Press("To")]);
        _store.RecordSuccessfulSteps([Press("Send")]);
        // "Save that" is a request too, and nothing has been done for it.
        _store.NewRequest();
        Assert.Equal(["New", "To", "Send"], Last());
        Assert.Equal(["Other", "New", "To", "Send"], Last(requests: 2));
        Assert.Equal(4, Last(requests: 99).Length);
    }

    [Fact]
    public void AfterAQuestion_ThereIsNothingToSave()
    {
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("Send")]);
        _store.NewRequest();
        _store.NewRequest();
        Assert.Empty(Last());
        Assert.Equal(["Send"], Last(requests: 2));
    }

    [Fact]
    public void ANameThatDidNotWork_CanBeFollowedByAnother()
    {
        _store.NewRequest();
        _store.RecordSuccessfulSteps([Press("Send")]);
        // Windfall takes care of "save the routine as …" itself, and does not count it as a request.
        Assert.Single(_store.LastSteps(isAskedFor: false));
        Assert.Single(_store.LastSteps(isAskedFor: false));
        _store.NewRequest();
        Assert.Empty(_store.LastSteps(isAskedFor: false));
    }

    [Theory]
    [InlineData("morgonrapport")]
    [InlineData("Morgon rapport.")]
    [InlineData("MORGONRAPPORT!")]
    public void ItsName_IsEnough(string said)
    {
        Save("Morgonrapport", "Ny");
        Assert.Equal("morgonrapport", _store.MatchVoiceTrigger(said)?.Name);
    }

    [Theory]
    [InlineData("vad är en morgonrapport")]
    [InlineData("skicka morgonrapport till Anna")]
    [InlineData("rapport")]
    [InlineData("morgonrapporten")]
    [InlineData("kör morgonrapport")]
    [InlineData("")]
    public void WhatOnlyMentionsIt_IsNotIt(string said)
    {
        Save("Morgonrapport", "Ny");
        Assert.Null(_store.MatchVoiceTrigger(said));
    }

    [Theory]
    [InlineData("kör morgonrapport")]
    [InlineData("Run morgonrapport!")]
    [InlineData("starta morgonrapport")]
    [InlineData("Open morgon rapport.")]
    public void ItCanBeStartedLikeAProgram(string said)
    {
        Save("Morgonrapport", "Ny");
        Assert.Equal("morgonrapport", _store.MatchStarted(said)?.Name);
        Assert.Null(_store.MatchStarted(said + " till Anna"));
    }

    [Theory]
    [InlineData("save the routine as morning report", "morning report")]
    [InlineData("Spara rutinen som Morgonrapport.", "Morgonrapport")]
    [InlineData("save that as a routine called morning report", "morning report")]
    [InlineData("spara som rutin som heter morgonrapport", "morgonrapport")]
    [InlineData("speichere das als Routine namens Morgenbericht", "Morgenbericht")]
    [InlineData("save that as draft", null)]
    [InlineData("spara det som offert 2026", null)]
    [InlineData("speichere das als Entwurf", null)]
    [InlineData("save the routine as", null)]
    [InlineData("save the file", null)]
    public void ItsNameIsSaidWhenItIsSaved(string said, string? name) => Assert.Equal(name, SpokenCommands.RoutineName(said));

    [Fact]
    public void ItCanBeSavedInEveryLanguage()
    {
        using var all = System.Text.Json.JsonDocument.Parse(typeof(SpokenCommands).Assembly.GetManifestResourceStream(
            typeof(SpokenCommands).Assembly.GetManifestResourceNames().Single(n => n.EndsWith("spoken.json")))!);
        var count = 0;
        foreach (var language in all.RootElement.EnumerateObject())
            foreach (var phrase in language.Value.GetProperty("saveAs").EnumerateArray())
            {
                count++;
                Assert.True(SpokenCommands.RoutineName($"{phrase.GetString()} Xylofon") == "Xylofon", $"{language.Name}: {phrase}");
            }
        Assert.True(count >= 26);
    }

    [Fact]
    public void ANameLikeAnother_IsNotTheOther()
    {
        Save("skicka till Anna", "Ny");
        Assert.Null(_store.MatchVoiceTrigger("skicka till Anne"));
        Assert.NotNull(_store.MatchVoiceTrigger("Skicka till Anna."));
    }

    [Fact]
    public void TheSameName_IsOneRoutine()
    {
        _store.SaveMacro("first", "", ["morgonrapport"], [Press("Ny")]);
        _store.SaveMacro("second", "", ["Morgon rapport"], [Press("Spara")]);
        Assert.Equal("second", Assert.Single(_store.ListAll()).Name);
        Save("Morgonrapport", "Skicka");
        Assert.Equal("Skicka", Assert.Single(_store.ListAll()).Steps[0].TargetName);
    }

    [Fact]
    public void ANameThatGivesTheSameFile_LeavesTheOtherAlone()
    {
        _store.SaveMacro("morning-report", "", ["daily numbers"], [Press("Ny")]);
        var other = Save("morning report", "Spara");
        Assert.Equal("morning-report-2", other.Name);
        Assert.Equal("Ny", _store.MatchVoiceTrigger("daily numbers")!.Steps[0].TargetName);
        Assert.Equal("Spara", _store.MatchVoiceTrigger("morning report")!.Steps[0].TargetName);
        // Saved again it stays where it is.
        Assert.Equal("morning-report-2", Save("morning report", "Skicka").Name);
        Assert.Equal(2, _store.ListAll().Count);
    }

    [Fact]
    public void WhatWasSaved_CanBeTakenBack()
    {
        var first = Save("Morgonrapport", "Ny");
        var second = _store.SaveMacro("other file", "", ["morgonrapport"], [Press("Spara")]);
        Assert.True(_store.TakeBack(second, first));
        Assert.Equal("Ny", Assert.Single(_store.ListAll()).Steps[0].TargetName);

        var third = Save("Morgonrapport", "Skicka");
        Save("Morgonrapport", "Stäng");
        // It has been saved once more since, and that is not to be lost.
        Assert.False(_store.TakeBack(third, first));
        Assert.Equal("Stäng", Assert.Single(_store.ListAll()).Steps[0].TargetName);

        var only = Save("Veckans lista", "Ny");
        Assert.True(_store.TakeBack(only, null));
        Assert.Single(_store.ListAll());
    }

    [Fact]
    public void OneWhoseFileHasCapitals_ComesBackToo()
    {
        Save("Morgonrapport", "Ny");
        var file = Path.Combine(_folder, "morgonrapport.json");
        File.Move(file, Path.Combine(_folder, "Morgonrapport.json"));
        var before = _store.MatchVoiceTrigger("morgonrapport");
        Assert.Equal("Morgonrapport", before!.Name);
        Assert.True(_store.TakeBack(Save("Morgonrapport", "Spara"), before));
        Assert.Equal("Ny", Assert.Single(_store.ListAll()).Steps[0].TargetName);
    }

    [Fact]
    public void ManyAtOnce_LeaveOneAndNoLitter()
    {
        Parallel.For(0, 40, i => _store.SaveMacro($"file {i % 4}", "", ["morgonrapport"], [Press($"{i}")]));
        Assert.Single(_store.ListAll());
        Assert.Single(Directory.GetFiles(_folder));
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("{\"name\":\"x\",\"steps\":[null]}")]
    [InlineData("{\"name\":\"x\",\"steps\":[")]
    public void ADamagedFile_DoesNotStopTheOthers(string content)
    {
        File.WriteAllText(Path.Combine(_folder, "aaa.json"), content);
        Save("Morgonrapport", "Ny");
        Assert.Single(_store.ListAll());
        Assert.NotNull(_store.MatchVoiceTrigger("morgonrapport"));
    }

    [Fact]
    public void AFileThatCallsItselfSomethingElse_IsCalledWhatTheFileIs()
    {
        Save("Morgonrapport", "Ny");
        var file = Path.Combine(_folder, "morgonrapport.json");
        File.WriteAllText(file, File.ReadAllText(file).Replace("\"name\": \"morgonrapport\"", "\"name\": \"../../config\""));
        Assert.Contains("../../config", File.ReadAllText(file));
        Assert.Equal("morgonrapport", _store.ListAll()[0].Name);
    }

    [Theory]
    [InlineData("con", "routine-con")]
    [InlineData("LPT1.old", "routine-lpt1.old")]
    [InlineData("a/b: c?", "a-b--c")]
    [InlineData("...", "routine")]
    public void AnyName_CanBeAFile(string name, string file)
    {
        Assert.Equal(file, _store.SaveMacro(name, "", ["xylofon"], [Press("Ny")]).Name);
        Assert.Equal(file, Assert.Single(_store.ListAll()).Name);
    }

    [Fact]
    public void ALongName_IsCutShort()
    {
        var saved = _store.SaveMacro(new string('å', 300), "", ["xylofon"], [Press("Ny")]);
        Assert.Equal(80, saved.Name.Length);
        Assert.Single(_store.ListAll());
    }

    [Fact]
    public void OfTwoThatAreAlike_TheOneThatWasSaidIsTaken()
    {
        Save("månadsrapport maj", "Ny");
        Save("månadsrapport mars", "Ny");
        Assert.Equal("månadsrapport-mars", _store.MatchVoiceTrigger("månadsrapport mars")?.Name);
        Assert.Equal("månadsrapport-maj", _store.MatchVoiceTrigger("Månadsrapport maj.")?.Name);
        Assert.Null(_store.MatchVoiceTrigger("månadsrapport juni"));
    }

    [Fact]
    public void AShortName_HasToBeHeardExactly()
    {
        Save("plan", "Ny");
        Assert.NotNull(_store.MatchVoiceTrigger("plan"));
        Assert.Null(_store.MatchVoiceTrigger("plans"));
    }

    [Theory]
    [InlineData("morgonrapport", true)]
    [InlineData("stopp", false)]
    [InlineData("that's all", false)]
    [InlineData("a b", false)]
    public void AName_MustNotMeanSomethingElse(string phrase, bool works) => Assert.Equal(works, MacroStore.Problem(phrase) is null);

    [Fact]
    public void OneThatIsRemoved_CanBePutBack()
    {
        var outside = Path.Combine(Path.GetDirectoryName(_folder)!, $"{Path.GetFileName(_folder)}.json");
        File.WriteAllText(outside, "{}");
        try
        {
            var saved = Save("Veckans lista", "Ny", "Spara");
            _store.Delete($"..\\{Path.GetFileName(_folder)}");
            Assert.True(File.Exists(outside));
            _store.Delete(saved.Name);
            Assert.Empty(_store.ListAll());
            _store.Restore(saved);
            Assert.Equal(["Ny", "Spara"], _store.MatchVoiceTrigger("veckans lista")!.Steps.Select(s => s.TargetName));
            Assert.All(_store.ListAll()[0].Steps, s => Assert.Equal("OUTLOOK", s.Program));
        }
        finally { File.Delete(outside); }
    }

    [Fact]
    public void WhereItStopped_IsToldToTheAssistant()
    {
        var rest = AssistantPrompt.Rest("morgonrapport", [Press("Ny"), Press("Skicka"), new(ActionKind.TypeText, Text: "Hej å hå")], 1, "no control called 'Skicka'.");
        Assert.Contains("step 2 of 3", rest);
        Assert.Contains("not to be done again: steps 1 to 1", rest);
        Assert.DoesNotContain("\"Ny\"", rest);
        Assert.Contains("\"Skicka\"", rest);
        Assert.Contains("Hej å hå", rest);
        Assert.DoesNotContain("again", AssistantPrompt.Rest("x", [Press("Ny")], 0, "why"));
    }

    [Fact]
    public void AStepThatMayHaveBeenDone_IsToldApart()
    {
        var rest = AssistantPrompt.Rest("morgonrapport", [Press("Ny"), Press("Skicka"), Press("Stäng")], 2, "the window went away", unsure: 1);
        Assert.Contains("Nobody could see whether step 2 was done", rest);
        Assert.Contains("Look before you do it again", rest);
    }

    /// <summary>One that was saved by 0.16.1 says nothing of whose text it is for. It adds to what stands there, and does not take the place of it.</summary>
    [Theory]
    [InlineData(true, "{\"kind\":\"SetValueOrType\",\"text\":\"30 December\"}")]
    [InlineData(true, "{\"kind\":\"KeyCombo\",\"keys\":\"Ctrl+End\"}", "{\"kind\":\"KeyCombo\",\"keys\":\"Enter\"}")]
    [InlineData(true, "{\"kind\":\"KeyCombo\",\"keys\":\"Ctrl+A\"}", "{\"kind\":\"KeyCombo\",\"keys\":\"Ctrl+End\"}", "{\"kind\":\"KeyCombo\",\"keys\":\"Ctrl+V\"}")]
    [InlineData(false, "{\"kind\":\"SetValueOrType\",\"text\":\"30 December\",\"clearFirst\":true}")]
    [InlineData(false, "{\"kind\":\"KeyCombo\",\"keys\":\"Ctrl+A\"}", "{\"kind\":\"KeyCombo\",\"keys\":\"Delete\"}")]
    [InlineData(false, "{\"kind\":\"KeyCombo\",\"keys\":\"control + a\"}", "{\"kind\":\"WaitMs\",\"timeoutMs\":200}", "{\"kind\":\"TypeText\",\"text\":\"30 December\"}")]
    public void ASavedRoutine_IsMeantForTheTextThatStandsThere_ButNotToTakeAllOfItAway(bool isMeant, params string[] steps)
    {
        File.WriteAllText(Path.Combine(_folder, "my-log.json"),
            $"{{\"name\":\"my-log\",\"description\":\"\",\"scope\":\"global\",\"voiceTriggers\":[\"my log\"],\"parameters\":[],\"steps\":[{{\"kind\":\"OpenOrFocusApp\",\"appOrTitle\":\"notepad.exe\"}},{string.Join(',', steps)}],\"createdAtUtc\":\"2026-12-20T08:00:00+00:00\"}}");
        var bound = MacroStore.BindParameters(_store.MatchVoiceTrigger("my log")!, null);
        Assert.Equal(steps.Length + 1, bound.Count);
        Assert.Equal(isMeant, MacroStore.IsForTheirText(bound, bound.Count - 1));
    }

    [Fact]
    public void TheWakePhrase_IsNotAName() => Assert.NotNull(MacroStore.Problem("Hey Windfall", "hey windfall"));
}
