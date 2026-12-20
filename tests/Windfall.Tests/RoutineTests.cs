using System.IO;
using Windfall.Core.Assistants;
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

    [Theory]
    [InlineData("morgonrapport")]
    [InlineData("Morgon rapport.")]
    [InlineData("kör morgonrapport")]
    [InlineData("starta morgonrapporten")]
    [InlineData("Run morgonrapport!")]
    public void ItsName_IsEnough(string said)
    {
        Save("Morgonrapport", "Ny");
        Assert.Equal("morgonrapport", _store.MatchVoiceTrigger(said)?.Name);
    }

    [Theory]
    [InlineData("vad är en morgonrapport")]
    [InlineData("skicka morgonrapport till Anna")]
    [InlineData("rapport")]
    [InlineData("")]
    public void WhatOnlyMentionsIt_IsNotIt(string said)
    {
        Save("Morgonrapport", "Ny");
        Assert.Null(_store.MatchVoiceTrigger(said));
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
}
