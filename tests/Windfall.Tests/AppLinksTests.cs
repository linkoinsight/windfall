using System.IO;
using Windfall.Core.Assistants;
using Xunit;

namespace Windfall.Tests;

/// <summary>Windfall is put into other apps' settings and taken out again, and the rest of those settings is left as it was.</summary>
public sealed class AppLinksTests : IDisposable
{
    private const string Tools = @"C:\Program Files\Windfall åäö\Windfall.Mcp.exe";
    private readonly string _root = Directory.CreateTempSubdirectory("windfall-apps").FullName;
    private string? _claude, _codex, _agy;

    private string At(params string[] parts) => Path.Combine([_root, .. parts]);

    private string Put(string text, params string[] parts)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(At(parts))!);
        File.WriteAllText(At(parts), text);
        return At(parts);
    }

    private AppLinks Links(string tools = Tools) => new(tools, At("program", "plugin"), At("before"), At("home"), At("roaming"), At("local"),
        command => command switch { "claude" => _claude, "codex" => _codex, "agy" => _agy, _ => null });

    private AppLink One(string id) => Links().Here.Single(a => a.Id == id);

    public void Dispose() => Directory.Delete(_root, recursive: true);

    [Fact]
    public void OnlyAppsOnTheComputer_AreShown()
    {
        Assert.Empty(Links().Here);
        Directory.CreateDirectory(At("home", ".cursor"));
        Directory.CreateDirectory(At("roaming", "Code"));
        _codex = "codex.exe";
        Assert.Equal(["codex", "cursor", "copilot"], Links().Here.Select(a => a.Id));
        Assert.All(Links().Here, a => Assert.Null(a.Target));
    }

    [Theory]
    [InlineData("{\r\n\t\"theme\": \"mörkt\",\r\n\t\"mcpServers\": {\r\n\t\t\"other\": {\r\n\t\t\t\"command\": \"a && b\"\r\n\t\t}\r\n\t},\r\n\t\"size\": 1.50\r\n}\r\n")]
    [InlineData("{\n    \"mcpServers\": {},\n    \"z\": [\n        1,\n        2\n    ]\n}\n")]
    public async Task WhatElseIsInTheFile_IsLeftAsItWas(string before)
    {
        var file = Put(before, "home", ".cursor", "mcp.json");
        await One("cursor").SetAsync(true);
        Assert.Equal(Tools, One("cursor").Target);
        Assert.Contains("åäö", File.ReadAllText(file));
        Assert.Equal(before, File.ReadAllText(At("before", "cursor-mcp.json")));

        await One("cursor").SetAsync(false);
        Assert.Null(One("cursor").Target);
        Assert.Equal(before.ReplaceLineEndings("\n"), File.ReadAllText(file).ReplaceLineEndings("\n"));
        Assert.Equal(["mcp.json"], Directory.GetFiles(At("home", ".cursor")).Select(Path.GetFileName));
    }

    [Fact]
    public async Task AnAppWithoutAFile_GetsOne()
    {
        Directory.CreateDirectory(At("roaming", "Code"));
        await One("copilot").SetAsync(true);
        var text = File.ReadAllText(At("home", ".copilot", "mcp-config.json"));
        Assert.Contains("\"type\": \"stdio\"", text);
        Assert.Contains("\"tools\"", text);
    }

    [Theory]
    [InlineData("{ // a note\n  \"mcpServers\": {} }")]
    [InlineData("{ \"mcpServers\": [] }")]
    [InlineData("[]")]
    [InlineData("{ \"mcpServers\": {")]
    public async Task AFileThatCannotBeRead_IsNotTouched(string before)
    {
        var file = Put(before, "roaming", "Claude", "claude_desktop_config.json");
        var problem = await Assert.ThrowsAsync<AppLinkProblem>(() => One("claude").SetAsync(true));
        Assert.Contains("nothing was changed", problem.Message);
        Assert.Equal(before, File.ReadAllText(file));
    }

    [Fact]
    public async Task ClaudeFromMicrosoftsStore_HasAFolderOfItsOwn()
    {
        var own = At("local", "Packages", "Claude_abc", "LocalCache", "Roaming", "Claude");
        Directory.CreateDirectory(own);
        await One("claude").SetAsync(true);
        Assert.True(File.Exists(Path.Combine(own, "claude_desktop_config.json")));
    }

    [Theory]
    [InlineData("[mcp_servers.windfall]\r\ncommand = 'C:\\W\\Windfall.Mcp.exe'\r\n", @"C:\W\Windfall.Mcp.exe")]
    [InlineData("model = \"x\"\n\n[mcp_servers.\"windfall\"]\nargs = []\ncommand = \"C:\\\\W\\\\Windfall.Mcp.exe\"\n", @"C:\W\Windfall.Mcp.exe")]
    [InlineData("[mcp_servers.windfall]\nenabled = true\ncommand = \"C:\\\\W\\\\Windfall.Mcp.exe\"\n", @"C:\W\Windfall.Mcp.exe")]
    [InlineData("[mcp_servers.other]\ncommand = 'windfall'\n", null)]
    [InlineData("[mcp_servers.windfall]\nenabled = true\n[mcp_servers.other]\ncommand = 'x'\n", null)]
    public void WhereCodexHasIt_IsRead(string toml, string? target) =>
        Assert.Equal(target, CommandLink.TargetInToml(Put(toml, "home", ".codex", "config.toml")));

    [Fact]
    public async Task AnAppThatWritesItsOwnSettings_IsAskedTo()
    {
        // Stands in for the real one: puts the file there when it is told to add, and takes it away when it is told to remove.
        Put($"{{ \"mcpServers\": {{ \"windfall\": {{ \"command\": {System.Text.Json.JsonSerializer.Serialize(Tools)} }} }} }}", "with.json");
        _claude = Put("@echo off\r\necho %*>>\"%~dp0told.txt\"\r\nif \"%2\"==\"add\" copy /y \"%~dp0with.json\" \"%~dp0home\\.claude.json\" >nul\r\nif \"%2\"==\"remove\" del \"%~dp0home\\.claude.json\"\r\n", "claude.cmd");
        Directory.CreateDirectory(At("home"));
        await One("claude-code").SetAsync(true);
        await One("claude-code").SetAsync(true);
        await One("claude-code").SetAsync(false);
        Assert.Null(One("claude-code").Target);
        var told = File.ReadAllLines(At("told.txt"));
        Assert.Equal(["add", "remove", "add", "remove"], told.Select(t => t.Split(' ')[1]));
        Assert.Contains("--scope user windfall --", told[0]);

        _claude = Put("@exit /b 1", "broken.cmd");
        await Assert.ThrowsAsync<AppLinkProblem>(() => One("claude-code").SetAsync(true));
        // One that keeps the old address has not accepted the new one.
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"C:/old/Windfall.Mcp.exe\" } } }", "home", ".claude.json");
        await Assert.ThrowsAsync<AppLinkProblem>(() => One("claude-code").SetAsync(true));
    }

    [Fact]
    public async Task APluginSwitchedOffInAntigravity_StaysOff_UntilItsSwitchIsPressedHere()
    {
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"__WINDFALL_MCP__\" } } }", "program", "plugin", "mcp_config.json");
        var mine = Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"C:/old/Windfall.Mcp.exe\" } } }", "home", ".gemini", "config", "plugins", "windfall", "mcp_config.json");
        Put("{ \"plugins\": { \"windfall\": { \"enabled\": false } } }", "home", ".gemini", "config", "config.json");
        await Links().FollowAsync();
        Assert.Contains("C:/old", File.ReadAllText(mine));
        Assert.Null(One("antigravity").Target);

        // Without a program of its own to ask, the user is told where to do it.
        await One("antigravity").SetAsync(true);
        Assert.Null(One("antigravity").Target);
        Assert.Contains("Enable", One("antigravity").Then);

        Put("{ \"plugins\": { \"windfall\": { \"enabled\": true } } }", "on.json");
        _agy = Put("@if \"%1 %2 %3\"==\"plugin enable windfall\" copy /y \"%~dp0on.json\" \"%~dp0home\\.gemini\\config\\config.json\" >nul\r\n", "agy.cmd");
        await One("antigravity").SetAsync(true);
        Assert.Equal(Tools.Replace('\\', '/'), One("antigravity").Target);
        Assert.DoesNotContain("Enable", One("antigravity").Then);
    }

    [Fact]
    public async Task AntigravityGetsTheWholePlugin_AndWhatAnEarlierWindfallLeftIsCleared()
    {
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"__WINDFALL_MCP__\" } } }", "program", "plugin", "mcp_config.json");
        Put("rules", "program", "plugin", "rules", "AGENTS.md");
        var plugin = new[] { "home", ".gemini", "config", "plugins", "windfall" };
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"C:/old/Windfall.Mcp.exe\" } } }", [.. plugin, "mcp_config.json"]);
        Put("{}", [.. plugin, "sidecars", "voice-overlay", "sidecar.json"]);
        Put("{}", [.. plugin, "hooks.json"]);
        Put("free", [.. plugin, "bin", "free.dll"]);
        var inUse = Put("in use", [.. plugin, "bin", "mcp", "Windfall.Mcp.exe"]);
        using (File.Open(inUse, FileMode.Open, FileAccess.Read, FileShare.None))
        {
            await Links().FollowAsync();
            Assert.Equal(Tools.Replace('\\', '/'), One("antigravity").Target);
            Assert.True(File.Exists(At([.. plugin, "rules", "AGENTS.md"])));
            Assert.False(Directory.Exists(At([.. plugin, "sidecars"])));
            Assert.False(File.Exists(At([.. plugin, "hooks.json"])));
            Assert.False(File.Exists(At([.. plugin, "bin", "free.dll"])));
        }
        await Links().LeaveAsync();
        Assert.False(Directory.Exists(At(plugin)));
    }

    [Fact]
    public async Task OnlyAppsThatHaveWindfall_Follow_AndOnlyThoseThatHaveThisOne_AreLeft()
    {
        Put("{}", "home", ".cursor", "mcp.json");
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"C:\\\\old\\\\Windfall.Mcp.exe\" } } }", "roaming", "Claude", "claude_desktop_config.json");
        await Links().LeaveAsync();
        Assert.Equal(@"C:\old\Windfall.Mcp.exe", One("claude").Target);
        await Links().FollowAsync();
        Assert.Equal(Tools, One("claude").Target);
        Assert.Null(One("cursor").Target);
        await Links().LeaveAsync();
        Assert.Null(One("claude").Target);
    }

    [Fact]
    public async Task SomethingElseWithTheSameName_AndWhatWasSwitchedOffInTheApp_AreLeftAlone()
    {
        const string other = "{ \"mcpServers\": { \"windfall\": { \"command\": \"C:\\\\trees\\\\felled.exe\" } } }";
        const string off = "{ \"mcpServers\": { \"windfall\": { \"command\": \"C:\\\\old\\\\Windfall.Mcp.exe\", \"disabled\": true, \"env\": { \"A\": \"b\" } } } }";
        var first = Put(other, "home", ".cursor", "mcp.json");
        var second = Put(off, "roaming", "Claude", "claude_desktop_config.json");
        await Links().FollowAsync();
        await Links().LeaveAsync();
        Assert.Equal(other, File.ReadAllText(first));
        Assert.Equal(off, File.ReadAllText(second));
        Assert.Null(One("claude").Target);

        // The switch is the user's own word, and what else they have said about it stays.
        await One("claude").SetAsync(true);
        Assert.Equal(Tools, One("claude").Target);
        Assert.Contains("\"env\"", File.ReadAllText(second));
        Assert.DoesNotContain("disabled", File.ReadAllText(second));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task APluginThatIsOnlyALink_IsUnlinked_AndWhatItLeadsToStays(bool whole)
    {
        Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"__WINDFALL_MCP__\" } } }", "program", "plugin", "mcp_config.json");
        var mine = Put("{ \"mcpServers\": { \"windfall\": { \"command\": \"C:/old/Windfall.Mcp.exe\" } } }", "work", "mcp_config.json");
        var source = Put("my work", "work", "source", "a.cs");
        var plugin = At("home", ".gemini", "config", "plugins", "windfall");
        if (whole) Link(plugin, At("work"));
        else
        {
            Put("{}", "home", ".gemini", "config", "plugins", "windfall", "mcp_config.json");
            Link(Path.Combine(plugin, "rules"), At("work"));
            Link(Path.Combine(plugin, "bin", "mcp"), At("work"));
        }
        await One("antigravity").SetAsync(true);
        Assert.True(File.Exists(source));
        Assert.Contains("C:/old", File.ReadAllText(mine));
        Assert.Equal(Tools.Replace('\\', '/'), One("antigravity").Target);
        await One("antigravity").SetAsync(false);
        Assert.True(File.Exists(source));
    }

    // A junction needs no rights of its own, unlike a symbolic link.
    private static void Link(string from, string to)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(from)!);
        using var made = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("cmd.exe", $"/c mklink /J \"{from}\" \"{to}\"") { CreateNoWindow = true, UseShellExecute = false, RedirectStandardOutput = true })!;
        made.WaitForExit();
        Assert.Equal(0, made.ExitCode);
    }

    [Fact]
    public void WhatIsCopiedForOtherApps_IsJsonTheyCanRead()
    {
        var all = System.Text.Json.Nodes.JsonNode.Parse(Links().ForOthers)!;
        Assert.Equal(Tools, all["mcpServers"]!["windfall"]!["command"]!.ToString());
    }
}
