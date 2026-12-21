using System.Diagnostics;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Xml.Linq;
using Xunit;

namespace Windfall.Tests;

/// <summary>Verifies winget manifest generation and SignPath release-signing preparation stay in sync with the repo.</summary>
public sealed class PackagingTests
{
    private static string RepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Directory.Build.props")))
            dir = dir.Parent;
        Assert.NotNull(dir);
        return dir!.FullName;
    }

    [Fact]
    public void MakeWingetManifests_GeneratesValidSchema190FilesWithRealSha256()
    {
        var root = RepoRoot();
        var props = XDocument.Load(Path.Combine(root, "Directory.Build.props"));
        var version = props.Root!.Element("PropertyGroup")!.Element("Version")!.Value.Trim();

        var temp = Directory.CreateTempSubdirectory("windfall-winget-test");
        try
        {
            var fakeSetup = Path.Combine(temp.FullName, "Windfall-Setup.exe");
            var payload = Encoding.UTF8.GetBytes("synthetic-installer-bytes-for-hash-check");
            File.WriteAllBytes(fakeSetup, payload);
            var expectedSha = Convert.ToHexString(SHA256.HashData(payload));

            var outDir = Path.Combine(temp.FullName, "winget");
            var script = Path.Combine(root, "scripts", "make-winget-manifests.ps1");
            Assert.True(File.Exists(script));

            var psi = new ProcessStartInfo("powershell.exe",
                $"-NoProfile -ExecutionPolicy Bypass -File \"{script}\" -Setup \"{fakeSetup}\" -Out \"{outDir}\" -ReleaseDate 2026-12-21")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
                CreateNoWindow = true
            };
            using var proc = Process.Start(psi)!;
            var stdout = proc.StandardOutput.ReadToEnd();
            var stderr = proc.StandardError.ReadToEnd();
            Assert.True(proc.WaitForExit(30_000), "make-winget-manifests.ps1 timed out.");
            Assert.True(proc.ExitCode == 0, $"Script failed ({proc.ExitCode}): {stderr}\n{stdout}");

            var manifestDir = Path.Combine(outDir, "manifests", "l", "LinkoInsight", "Windfall", version);
            var versionFile = Path.Combine(manifestDir, "LinkoInsight.Windfall.yaml");
            var installerFile = Path.Combine(manifestDir, "LinkoInsight.Windfall.installer.yaml");
            var localeFile = Path.Combine(manifestDir, "LinkoInsight.Windfall.locale.en-US.yaml");

            Assert.True(File.Exists(versionFile));
            Assert.True(File.Exists(installerFile));
            Assert.True(File.Exists(localeFile));

            // No UTF-8 BOM and LF line endings as required by winget-pkgs.
            foreach (var file in new[] { versionFile, installerFile, localeFile })
            {
                var bytes = File.ReadAllBytes(file);
                Assert.False(bytes.Length >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF, $"{Path.GetFileName(file)} must not have a UTF-8 BOM.");
                var content = Encoding.UTF8.GetString(bytes);
                Assert.DoesNotContain("\r\n", content);
                Assert.Contains("ManifestVersion: 1.9.0", content);
                Assert.Contains($"PackageVersion: {version}", content);
            }

            var installerYaml = File.ReadAllText(installerFile);
            Assert.Contains("Scope: user", installerYaml);
            Assert.Contains("Silent: --silent", installerYaml);
            Assert.Contains($"InstallerUrl: https://github.com/linkoinsight/windfall/releases/download/v{version}/Windfall-Setup.exe", installerYaml);
            Assert.Contains($"InstallerSha256: {expectedSha}", installerYaml);
            Assert.Contains("ReleaseDate: 2026-12-21", installerYaml);

            var localeYaml = File.ReadAllText(localeFile);
            Assert.Contains("License: MIT", localeYaml);
            Assert.Contains($"ReleaseNotesUrl: https://github.com/linkoinsight/windfall/releases/tag/v{version}", localeYaml);
        }
        finally
        {
            temp.Delete(recursive: true);
        }
    }

    [Fact]
    public void ReleaseWorkflowAndSigningDocs_GateSignPathBehindOptInVariable()
    {
        var root = RepoRoot();
        var releaseYml = File.ReadAllText(Path.Combine(root, ".github", "workflows", "release.yml"));
        var signingDoc = File.ReadAllText(Path.Combine(root, "docs", "SIGNING.md"));

        Assert.Contains("vars.SIGNPATH_ENABLED == 'true'", releaseYml);
        Assert.Contains("signpath/github-action-submit-signing-request@v3", releaseYml);
        Assert.Contains("make-winget-manifests.ps1", releaseYml);
        Assert.Contains("SIGNPATH_ENABLED", signingDoc);
        Assert.Contains("SIGNPATH_API_TOKEN", signingDoc);
        Assert.Contains("SIGNPATH_ORG_ID", signingDoc);
    }
}
