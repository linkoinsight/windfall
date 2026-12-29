using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Windfall.Core.Assistants;
using Windfall.Daemon.UI;
using Xunit;

namespace Windfall.Tests;

public sealed class ConnectorTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("windfall-connect-").FullName;
    private readonly HashSet<string> _here = [];
    private readonly List<string> _ran = [], _told = [];

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    private static Connectable Known(string id) => Connector.All.Single(c => c.Id == id);

    private Connector Here(Func<string, (int, string)>? comes = null, Action? node = null) => new(
        find: command => _here.Contains(command) ? Path.Combine(_folder, command + ".exe") : null,
        run: (file, arguments, _) =>
        {
            var line = $"{Path.GetFileNameWithoutExtension(file)} {string.Join(' ', arguments)}";
            _ran.Add(line);
            var came = comes?.Invoke(line) ?? (0, "");
            if (line.StartsWith("npm install") && came.Item1 == 0) LayDown(arguments[2], arguments[^1]);
            return Task.FromResult(came);
        },
        fetchNode: (progress, _) =>
        {
            progress.Report(0.5);
            node?.Invoke();
            _here.Add("npx");
            return Task.CompletedTask;
        },
        show: (file, arguments, _) =>
        {
            _ran.Add($"[{Path.GetFileNameWithoutExtension(file)} {string.Join(' ', arguments)}]");
            return Task.CompletedTask;
        },
        adapters: Adapters);

    private string Adapters => Path.Combine(_folder, "adapters");

    // As npm does it.
    private static string LayDown(string folder, string adapter, string? version = null)
    {
        var at = adapter.LastIndexOf('@');
        var package = Directory.CreateDirectory(Path.Combine(folder, "node_modules", adapter[..at], "dist")).Parent!.FullName;
        File.WriteAllText(Path.Combine(package, "package.json"), $$"""{"version":"{{version ?? adapter[(at + 1)..]}}","bin":{"its-name":"dist/index.js"} }""");
        File.WriteAllText(Path.Combine(package, "dist", "index.js"), "");
        return Path.Combine(package, "dist", "index.js");
    }

    [Fact]
    public async Task WhatIsMissing_IsFetched_InTheOrderItIsNeeded()
    {
        _here.Add("winget");
        await Here(line => { if (line.StartsWith("winget")) _here.Add("claude"); return (0, ""); }).GetAsync(Known("claude"), _told.Add, default);
        Assert.Equal(2, _ran.Count);
        Assert.StartsWith("winget install --id Anthropic.ClaudeCode --exact --source winget --silent", _ran[0]);
        Assert.StartsWith("npx -y --package=@agentclientprotocol/claude-agent-acp@", _ran[1]);
        Assert.StartsWith("Getting Claude Code from Anthropic", _told[0]);
        Assert.StartsWith("Getting what Windfall needs", _told[1]);
        Assert.Contains("50", _told[2]);
        Assert.Equal("Getting Claude Code ready…", _told[3]);
    }

    [Fact]
    public async Task WhatIsThereAlready_IsNotFetchedAgain()
    {
        _here.UnionWith(["codex", "npx"]);
        await Here(node: () => Assert.Fail("Node is there")).GetAsync(Known("codex"), _told.Add, default);
        Assert.Matches("^npm install --prefix .+ @agentclientprotocol/codex-acp@[0-9.]+$", Assert.Single(_ran));
        // This adapter runs the copy it brings along.
        Assert.DoesNotContain("--omit", _ran[0]);
        await Here().GetAsync(Known("codex"), _told.Add, default);
        await Here().KeepAtHandAsync("codex", default);
        await Here().KeepAtHandAsync("antigravity", default);
        Assert.Single(_ran);
    }

    [Fact]
    public async Task AnAdapter_IsKeptWhole_AndOnlyTheNewest()
    {
        const string adapter = "@agentclientprotocol/claude-agent-acp@0.119.2";
        var asked = new List<string>();
        Func<IReadOnlyList<string>, Task<int>> Npm(int code, string? version = null, bool isEmpty = false) => arguments =>
        {
            asked.Add(string.Join(' ', arguments));
            if (!isEmpty) LayDown(arguments[2], arguments[^1], version);
            return Task.FromResult(code);
        };
        string[] Kept() => [.. Directory.EnumerateDirectories(Adapters).Select(f => Path.GetFileName(f)!).Order()];
        foreach (var other in new[] { "claude-agent-acp@0.118.0", "codex-acp@2.16.1", "claude-agent-acp@0.119.2.new" }) Directory.CreateDirectory(Path.Combine(Adapters, other, "node_modules"));

        // There was no connection, and nothing is taken for the whole.
        Assert.False(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(1)));
        Assert.Null(AdapterAtHand.Script(Adapters, adapter));
        Assert.Equal(["claude-agent-acp@0.118.0", "codex-acp@2.16.1"], Kept());
        // Something came, and it is not what was asked for.
        Assert.False(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(0, version: "0.119.3")));
        Assert.False(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(0, isEmpty: true)));

        asked.Clear();
        Assert.True(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(0)));
        Assert.True(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(0)));
        Assert.Contains("--omit=optional", Assert.Single(asked));
        Assert.Equal(["claude-agent-acp@0.119.2", "codex-acp@2.16.1"], Kept());

        // One that has lost something is fetched again.
        File.Delete(AdapterAtHand.Script(Adapters, adapter)!);
        Assert.Null(AdapterAtHand.Script(Adapters, adapter));
        Assert.True(await AdapterAtHand.FetchAsync(Adapters, adapter, true, Npm(0)));
        Assert.NotNull(AdapterAtHand.Script(Adapters, adapter));
    }

    [Fact]
    public void AnAdapterAtHand_IsRunByNodeItself()
    {
        foreach (var file in new[] { "npx.cmd", "node.exe", "codex.exe", "claude.exe" }) File.WriteAllText(Path.Combine(_folder, file), "");
        var both = AssistantCatalog.Installed([_folder]);
        Assistant codex = both.Single(a => a.Id == "codex"), claude = both.Single(a => a.Id == "claude");
        (string Node, string Script)? Started(Assistant who) => AssistantCatalog.Straight(who, Adapters, [_folder]);
        Assert.Null(Started(codex));

        var script = LayDown(Path.Combine(Adapters, codex.Arguments[^1].Split('/')[1]), codex.Arguments[^1]);
        Assert.Equal((Path.Combine(_folder, "node.exe"), script), Started(codex));
        // Whoever wants it started in another way has a reason for it.
        Assert.Null(Started(codex with { Arguments = ["-y", "somebody-elses-acp@1.0.0"] }));

        // This one says no version, so it is not used, and the adapter needs the copy that was left out.
        LayDown(Path.Combine(Adapters, claude.Arguments[^1].Split('/')[1]), claude.Arguments[^1]);
        Assert.Null(Started(claude));
        File.Copy(Path.Combine(Environment.SystemDirectory, "notepad.exe"), Path.Combine(_folder, "claude.exe"), overwrite: true);
        Assert.NotNull(Started(AssistantCatalog.Installed([_folder]).Single(a => a.Id == "claude")));

        File.Delete(Path.Combine(_folder, "node.exe"));
        Assert.Null(Started(codex));
    }

    [Fact]
    public async Task OneThatSpeaksForItself_NeedsNoNode()
    {
        _here.Add("winget");
        await Here(line => { _here.Add("agy"); return (0, ""); }, () => Assert.Fail("It needs no Node")).GetAsync(Known("antigravity"), _told.Add, default);
        Assert.Contains("Google.AntigravityCLI", Assert.Single(_ran));
    }

    [Fact]
    public async Task WhenWindowsCannotFetchIt_TheUserIsToldWhy()
    {
        var none = await Assert.ThrowsAsync<AssistantProblem>(() => Here().GetAsync(Known("codex"), _told.Add, default));
        Assert.Contains("from OpenAI", none.Message);
        _here.Add("winget");
        var failed = await Assert.ThrowsAsync<AssistantProblem>(() => Here(_ => (1, "  - \r\nNo package found matching input criteria.\r\n")).GetAsync(Known("codex"), _told.Add, default));
        Assert.Equal("Windows could not fetch Codex. No package found matching input criteria.", failed.Message);
        // As it is written to a console.
        failed = await Assert.ThrowsAsync<AssistantProblem>(() => Here(_ => (1, "  10 %\r  \u001b[31mThe server cannot be reached\u001b[0m\r\n")).GetAsync(Known("codex"), _told.Add, default));
        Assert.Equal("Windows could not fetch Codex. The server cannot be reached.", failed.Message);
        // Its number says that something went wrong, and still it is there.
        await Here(line => { if (!line.StartsWith("winget")) return (0, ""); _here.Add("codex"); return (-1978335189, "No available upgrade found."); }).GetAsync(Known("codex"), _told.Add, default);
    }

    [Fact]
    public async Task WhatGoesWrongWithNode_IsToldAndNotThrown()
    {
        _here.Add("codex");
        var ex = await Assert.ThrowsAsync<AssistantProblem>(() => Here(node: () => throw new IOException("The connection has gone quiet.")).GetAsync(Known("codex"), _told.Add, default));
        Assert.EndsWith("The connection has gone quiet.", ex.Message);
        await Here(node: () => throw new IOException()).CompleteAsync(null, default);
    }

    [Fact]
    public async Task WhenTheAdapterDoesNotCome_ThatIsToldAtOnce()
    {
        _here.UnionWith(["codex", "npx"]);
        var ex = await Assert.ThrowsAsync<AssistantProblem>(() => Here(_ => (1, "npm error network")).GetAsync(Known("codex"), _told.Add, default));
        Assert.EndsWith("Check the internet connection.", ex.Message);
    }

    [Fact]
    public async Task WhereNpmIsOfNoUse_NpxSeesToIt()
    {
        _here.UnionWith(["codex", "npx"]);
        await Here(line => (line.StartsWith("npm") ? -1 : 0, "")).GetAsync(Known("codex"), _told.Add, default);
        Assert.Equal(["npm", "npx"], _ran.Select(r => r.Split(' ')[0]));
    }

    [Fact]
    public async Task SigningIn_IsDoneInTheAssistantsOwnWindow()
    {
        _here.UnionWith(["claude", "agy"]);
        var connector = Here(line => (line == "claude auth status" ? 1 : 0, ""));
        Assert.False(await connector.IsSignedInAsync(Known("claude"), default));
        // This one does not tell.
        Assert.Null(await connector.IsSignedInAsync(Known("antigravity"), default));
        // Nor does one that Windows could not start, or that does not know what it is asked.
        Assert.Null(await Here(_ => (-1, "Access is denied.")).IsSignedInAsync(Known("claude"), default));
        Assert.Null(await Here(_ => (2, "error: unrecognized subcommand 'status'")).IsSignedInAsync(Known("claude"), default));
        _ran.Clear();
        Assert.False(await connector.IsSignedInAsync(Known("claude"), default));
        await connector.SignInAsync(Known("claude"), default);
        await connector.SignInAsync(Known("antigravity"), default);
        Assert.Equal(["claude auth status", "[claude auth login]", "[agy ]"], _ran);
    }

    [Theory]
    [InlineData("claude", null, true)]
    [InlineData("claude", "claude", true)]
    [InlineData("claude", "goose", false)]
    [InlineData("claude,npx", null, false)]
    [InlineData("agy", null, false)]
    [InlineData("", null, false)]
    public async Task SomebodyWhoLacksNothingButNode_GetsItWithoutBeingAsked(string here, string? chosen, bool isFetched)
    {
        _here.UnionWith(here.Split(',', StringSplitOptions.RemoveEmptyEntries));
        var fetched = false;
        await Here(node: () => fetched = true).CompleteAsync(chosen, default);
        Assert.Equal(isFetched, fetched);
        // And what is fetched with it, for somebody will be waiting later.
        Assert.Equal(isFetched, _ran.Any(r => r.Contains("claude-agent-acp")));
    }

    [Fact]
    public void ThoseThatAreHere_AreNotOffered()
    {
        Assert.Equal(["claude", "codex", "antigravity", "copilot"], Connector.Besides([]).Select(c => c.Id));
        Assert.DoesNotContain(Connector.Besides([new Assistant("codex", "Codex", "npx", [])]), c => c.Id == "codex");
        // Each is called the same before it is connected and after.
        Assert.All(Connector.All, c => Assert.Equal(c.Name, AssistantCatalog.NameOf(c.Id)));
        // Each is one that Windfall knows how to start.
        Assert.All(Connector.All, c => Assert.NotEqual(c.Id, AssistantCatalog.NameOf(c.Id)));
        Assert.Equal(["claude", "codex"], Connector.All.Where(c => AssistantCatalog.Adapter(c.Id) is not null).Select(c => c.Id));
    }

    [Fact]
    public void ThoseThatAreHere_StandApartFromThoseThatCouldBe()
    {
        Assistant claude = new("claude", "Claude Code", "npx", []), open = new("opencode", "OpenCode", "opencode", []);
        static string[] Read(IEnumerable<SettingsWindow.Offered> list) => [.. list.Select(o => $"{o.Where}: {o}{(o.ToConnect is null ? "" : " +")}")];

        // One that is not among the four that can be fetched is shown as soon as it is on the computer.
        Assert.Equal(["On this computer: Claude Code", "On this computer: OpenCode", "Available to connect: ChatGPT (Codex)… +", "Available to connect: Gemini (Antigravity)… +", "Available to connect: GitHub Copilot… +"],
            Read(SettingsWindow.ToChoose([claude, open], null, false, null)));
        // With none at all, and while one is on its way.
        Assert.Equal([": Choose yours", "Available to connect: Claude Code… +"], Read(SettingsWindow.ToChoose([], null, false, null))[..2]);
        Assert.Equal("Available to connect: ChatGPT (Codex) +", Read(SettingsWindow.ToChoose([claude], null, false, "codex"))[1]);
        // The one that was chosen and cannot be used stands first.
        Assert.Equal(": Gemini (Antigravity) (not signed in)", Read(SettingsWindow.ToChoose([claude], "antigravity", true, null))[0]);
    }

    private sealed class Answers(byte[] body) : HttpMessageHandler
    {
        public int Asked;

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            Asked++;
            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK) { Content = new ByteArrayContent(body) });
        }
    }

    [Fact]
    public async Task Node_IsTakenOnlyWhole_AndOnlyOnce()
    {
        var made = Directory.CreateDirectory(Path.Combine(_folder, "made", "node-v1")).FullName;
        File.WriteAllText(Path.Combine(made, "npx.cmd"), "npx");
        File.WriteAllText(Path.Combine(made, "node.exe"), "node");
        var zip = Path.Combine(_folder, "made.zip");
        ZipFile.CreateFromDirectory(Path.Combine(_folder, "made"), zip);
        var bytes = File.ReadAllBytes(zip);
        var target = Path.Combine(_folder, "node", "node-v1");
        var shares = new List<double>();
        var answers = new Answers(bytes);

        await Assert.ThrowsAsync<InvalidDataException>(() => OwnNode.FetchAsync("https://a.example/n.zip", new string('0', 64), target, new Shares(shares), default, new Answers(bytes)));
        Assert.Empty(Directory.EnumerateFileSystemEntries(Path.GetDirectoryName(target)!));

        // Half of one, left by somebody who switched the computer off.
        Directory.CreateDirectory(target);
        var sha = Convert.ToHexStringLower(SHA256.HashData(bytes));
        await OwnNode.FetchAsync("https://a.example/n.zip", sha, target, new Shares(shares), default, answers);
        await OwnNode.FetchAsync("https://a.example/n.zip", sha, target, new Shares(shares), default, answers);
        Assert.Equal(1, answers.Asked);
        Assert.Equal("npx", File.ReadAllText(Path.Combine(target, "npx.cmd")));
        Assert.Equal(["node-v1"], Directory.EnumerateFileSystemEntries(Path.GetDirectoryName(target)!).Select(Path.GetFileName));
        Assert.Equal(1.0, shares[^1]);
    }

    private sealed class Shares(List<double> all) : IProgress<double>
    {
        public void Report(double value) => all.Add(value);
    }

    [Fact]
    public void AnOldNode_IsPassedBy()
    {
        string Folder(string name) { var folder = Directory.CreateDirectory(Path.Combine(_folder, name)).FullName; File.WriteAllText(Path.Combine(folder, "npx.cmd"), ""); return folder; }
        string old = Folder("old"), own = Folder("own"), npm = Folder("npm");
        // One that says no version is taken for what it is. A program of Windows' own, with version 10, stands for Node 10.
        File.WriteAllText(Path.Combine(own, "node.exe"), "");
        File.Copy(Path.Combine(Environment.SystemDirectory, "notepad.exe"), Path.Combine(old, "node.exe"));
        Assert.Equal(Path.Combine(own, "npx.cmd"), AssistantCatalog.Find("npx", [old, own]));
        Assert.Null(AssistantCatalog.Find("npx", [old]));
        // The one npm keeps beside its other programs runs the Node that comes first, and none when there is none.
        Assert.Equal(Path.Combine(npm, "npx.cmd"), AssistantCatalog.Find("npx", [npm, own, old]));
        Assert.Equal(Path.Combine(own, "npx.cmd"), AssistantCatalog.Find("npx", [npm, old, own]));
        Assert.Null(AssistantCatalog.Find("npx", [npm]));

        // It is told where that Node is, for Windows does not know the one Windfall has fetched.
        var start = new System.Diagnostics.ProcessStartInfo(Path.Combine(npm, "npx.cmd"));
        var path = start.Environment["PATH"];
        AssistantCatalog.LetFindItsOwn(start, [npm, own, old]);
        Assert.Equal($"{path};{own}", start.Environment["PATH"]);
    }

    [Fact]
    public async Task CodexFromWinget_IsFoundAlsoWhenWindowsMayNotGiveItItsShortName()
    {
        const string packed = "codex-x86_64-pc-windows-msvc.exe", forArm = "codex-aarch64-pc-windows-msvc.exe";
        string winget = Directory.CreateDirectory(Path.Combine(_folder, "OpenAI.Codex")).FullName, npm = Directory.CreateDirectory(Path.Combine(_folder, "npm")).FullName;
        foreach (var other in (string[])["codex-command-runner.exe", "codex-windows-sandbox-setup.exe"]) File.WriteAllText(Path.Combine(winget, other), "");
        File.WriteAllText(Path.Combine(npm, "winget.exe"), "");
        foreach (var node in (string[])["npx.cmd", "node.exe"]) File.WriteAllText(Path.Combine(npm, node), "");
        Assert.Null(AssistantCatalog.Find("codex", [winget, npm]));

        // The whole way of the button: winget says that all is well, and puts it there under the name it was packed with.
        await new Connector(c => AssistantCatalog.Find(c, [winget, npm], Architecture.X64), (file, _, _) =>
        {
            if (Path.GetFileName(file) == "winget.exe") File.WriteAllText(Path.Combine(winget, packed), "");
            return Task.FromResult((0, "Successfully installed"));
        }, adapters: Path.Combine(_folder, "adapters")).GetAsync(Known("codex"), _told.Add, default);
        Assert.Equal(Path.Combine(winget, packed), AssistantCatalog.Find("codex", [winget, npm], Architecture.X64));
        Assert.Equal(Path.Combine(winget, packed), Assert.Single(AssistantCatalog.Installed([winget, npm]), a => a.Id == "codex").SignIn);

        // The one for Arm is of use there only, and is taken there before the other.
        Assert.Equal(Path.Combine(winget, packed), AssistantCatalog.Find("codex", [winget, npm], Architecture.Arm64));
        File.WriteAllText(Path.Combine(winget, forArm), "");
        Assert.Equal(Path.Combine(winget, forArm), AssistantCatalog.Find("codex", [winget, npm], Architecture.Arm64));
        Assert.Equal(Path.Combine(winget, packed), AssistantCatalog.Find("codex", [winget, npm], Architecture.X64));
        File.Delete(Path.Combine(winget, packed));
        Assert.Null(AssistantCatalog.Find("codex", [winget, npm], Architecture.X64));

        // One that has the short name is taken first, wherever it is.
        File.WriteAllText(Path.Combine(npm, "codex.cmd"), "");
        Assert.Equal(Path.Combine(npm, "codex.cmd"), AssistantCatalog.Find("codex", [winget, npm], Architecture.Arm64));
    }

    [Fact]
    public void AnAssistant_KeepsItsTemporaryFilesApartFromEverybodyElses()
    {
        string Own(string folder)
        {
            var start = new System.Diagnostics.ProcessStartInfo("cmd.exe", "/c echo %TEMP%&echo %TMP%&echo %TMPDIR%") { WorkingDirectory = folder, RedirectStandardOutput = true, UseShellExecute = false, CreateNoWindow = true };
            AssistantCatalog.LetKeepItsOwn(start);
            using var process = System.Diagnostics.Process.Start(start)!;
            return Assert.Single(process.StandardOutput.ReadToEnd().Split("\r\n", StringSplitOptions.RemoveEmptyEntries).Distinct());
        }

        var (one, other) = (Directory.CreateDirectory(Path.Combine(_folder, "Iceland by car")).FullName, Directory.CreateDirectory(Path.Combine(_folder, "Paris")).FullName);
        var its = Own(one);
        Assert.True(Directory.Exists(its));
        Assert.StartsWith(Path.GetTempPath(), its);
        Assert.NotEqual(Path.GetTempPath().TrimEnd('\\'), its);
        // Work that goes on after a break finds what it had, and other work does not.
        Assert.Equal(its, Own(one.ToLowerInvariant()));
        Assert.NotEqual(its, Own(other));
    }

    [Theory]
    [InlineData(@"C:\Users\a\AppData\Local\Programs\Microsoft VS Code\bin\copilot-shim", true)]
    [InlineData(@"C:\Users\a\AppData\Roaming\Code\User\globalStorage\github.copilot-chat\copilotCli\", true)]
    [InlineData(@"C:\Users\a\AppData\Local\Microsoft\WinGet\Links", false)]
    public void AProgramThatOnlyHasTheName_IsNotTheAssistant(string folder, bool isOnlyByName) => Assert.Equal(isOnlyByName, AssistantCatalog.IsOnlyByName(folder));

    [Fact]
    public void AScriptOfNodes_FindsTheNodeBesideIt()
    {
        File.WriteAllText(Path.Combine(_folder, "npx.cmd"), "");
        var start = new System.Diagnostics.ProcessStartInfo(Path.Combine(_folder, "npx.cmd"));
        var path = start.Environment["PATH"];
        AssistantCatalog.LetFindItsOwn(start, []);
        Assert.Equal(path, start.Environment["PATH"]);
        File.WriteAllText(Path.Combine(_folder, "node.exe"), "");
        AssistantCatalog.LetFindItsOwn(start);
        Assert.StartsWith(_folder + ";", start.Environment["PATH"]);
    }
}
