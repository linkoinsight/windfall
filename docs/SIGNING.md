# Code Signing

Windfall is an open-source Windows application packaged with [Velopack](https://velopack.io/). Until releases are code-signed, Windows SmartScreen and Defender show an *"Unknown publisher"* warning.

## Why signing must happen inside `vpk pack`

Per Velopack's official documentation ([Code Signing — Velopack Docs](https://docs.velopack.io/packaging/signing)):

> *"On both platforms, signing needs to be performed by Velopack itself, this is because the Velopack binaries (such as Update and Setup) need to be signed at different points in the package build process."*

Signing only `Windfall-Setup.exe` **after** `vpk pack` finishes has two serious problems:
1. It leaves `Windfall.exe`, `Windfall.Mcp.exe`, Windfall's DLLs, and Velopack's `Update.exe` inside the `.nupkg` unsigned — and Windows Defender / Smart App Control inspect those installed binaries too.
2. Modifying `Windfall-Setup.exe` after packing can disturb Velopack's appended package payload.

`scripts/pack.ps1` therefore passes signing directly to `vpk pack` using Velopack's documented options (`--signTemplate`, `--signParams`, `--azureTrustedSignFile`, `--signExclude`, `--signParallel`). Velopack automatically signs unsigned application binaries, `Update.exe`, and `Setup.exe` at each stage while leaving already-signed Microsoft/.NET runtime DLLs untouched.

---

## The Microsoft Store (free, and no warning from the first day)

Microsoft signs what is in the Store, so there is no certificate to get and nothing for SmartScreen to warn about. The Store also keeps Windfall up to date. The installer on GitHub goes on beside it.

1. Register at [storedeveloper.microsoft.com](https://storedeveloper.microsoft.com). It is free, and asks one time for an identity card and a picture of the face.
2. Reserve the name *Windfall* in Partner Center. Under **Product identity** it tells three things that have to stand in the package in the very same way: put `Package/Identity/Name`, `Package/Identity/Publisher` and `Package/Properties/PublisherDisplayName` in the repository variables `STORE_NAME`, `STORE_PUBLISHER` and `STORE_PUBLISHER_NAME`. From then on every version gets a `Windfall.msix` (the artifact *Windfall-Store* of `release.yml`). Send that one in.
3. What the form asks for, by [the Store's rules](https://learn.microsoft.com/windows/apps/publish/store-policies):
   - the description begins with what Windfall needs, an assistant such as Claude Code or Codex with a subscription (10.2.4), and says that it uses generative AI (11.16)
   - under *Properties*, that it has live generative AI. How a bad answer is told: **Report a problem** in the settings (11.16)
   - the address of [PRIVACY.md](../PRIVACY.md)
   - why it has `runFullTrust`: it clicks and types in other programs when the user asks for it
   - in the notes to those who test it: that *Connect* fetches an assistant from its maker with winget, only when the user presses it; and that when there is an assistant on the computer, the small program that speaks with it is fetched from npm, and Node from nodejs.org if it is not there (10.2.2, 10.2.3); and how to try Windfall without one, such as *"open Notepad"*

`store/AppxManifest.xml` says how the package is run and `scripts/pack-store.ps1` makes it. Before it is sent in the first time, the Windows App Certification Kit is run on it. Two things are not as with the installer: Windfall's own folder goes with the package, and other apps that were allowed to use Windfall still have it in their settings, since a package is not told when it is removed.

---

## Option 1: SignPath Foundation (free for open-source projects)

[SignPath Foundation](https://signpath.org/) provides free Authenticode code signing for open-source projects built on GitHub-hosted runners.

### 1. Eligibility & onboarding checklist

Before applying at https://signpath.org/projects/submit:

1. **Public repository & OSI license:** `github.com/linkoinsight/windfall` is public under the MIT license.
2. **GitHub-hosted builds only:** `.github/workflows/release.yml` runs solely on `windows-latest`.
3. **Code signing policy:** Publish the team roles, signing scope, and privacy statement (this section serves as the draft policy):
   - **Scope:** Official tagged releases (`v*`) built by `.github/workflows/release.yml` from `linkoinsight/windfall`.
   - **Team roles:** Project owner (`linkoinsight`) acts as Author and Approver (or designates a separate Reviewer once collaborators join).
   - **Privacy:** Windfall sends no telemetry; speech recognition runs locally on the user's computer, and only requests that require thinking go to the assistant the user already installed.
4. **README acknowledgement (add once approved):**
   > Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

### 2. How `release.yml` wires SignPath into `vpk pack`

When `SIGNPATH_ENABLED` is set to `'true'` on a `v*` tag push:

1. `release.yml` installs the official `SignPath` PowerShell module (`4.x`).
2. `release.yml` runs `./scripts/pack.ps1` with `-SignTemplate` pointing to `scripts/sign-file-signpath.ps1` (using an absolute path, as recommended by Velopack's docs) and `-SignParallel 1`.
3. `vpk pack` invokes `scripts/sign-file-signpath.ps1` (`Submit-SigningRequest -WaitForCompletion`) for each unsigned binary (`Windfall.exe`, `Windfall.Mcp.exe`, `Windfall.*.dll`), `Update.exe`, and finally `Setup.exe` during packing.
4. `scripts/try-installer.ps1` verifies the finished signed installer, `scripts/make-winget-manifests.ps1` hashes it, and `Publish` uploads the signed installer and `.nupkg` assets.

> **Important SignPath Foundation onboarding check:** Confirm with SignPath Foundation during onboarding that your project's signing policy permits `Submit-SigningRequest -InputArtifactPath` (single PE file signing via the `SignPath` PowerShell module from a GitHub-hosted runner) rather than restricting submissions exclusively to GitHub Artifact ID (`github-artifact-id`). If SignPath Foundation restricts OSS policies to post-build artifact submission only, **do not** post-sign `Windfall-Setup.exe` after `vpk pack`; use Option 2 (Azure Artifact Signing) instead so every binary inside the Velopack package is signed cleanly.

### 3. Required GitHub Secrets and Variables (SignPath)

In GitHub **Settings -> Secrets and variables -> Actions**:

| Kind | Name | Value |
| :--- | :--- | :--- |
| Secret | `SIGNPATH_API_TOKEN` | API token for the SignPath CI user |
| Secret | `SIGNPATH_ORG_ID` | SignPath organization UUID |
| Variable | `SIGNPATH_PROJECT_SLUG` | SignPath project slug (defaults to `windfall`) |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | Signing policy slug (defaults to `release-signing`) |
| Variable | `SIGNPATH_ARTIFACT_CONFIG_SLUG` | Optional PE artifact configuration slug |
| Variable | `SIGNPATH_ENABLED` | Set to `true` once SignPath is approved and configured |

---

## Option 2: Azure Artifact Signing (Velopack's native Windows option)

[Velopack's Code Signing guide](https://docs.velopack.io/packaging/signing#signing-via-azure-artifact-signing) recommends **Azure Artifact Signing** (formerly Azure Trusted Signing, ~USD 10/month) because of its native `vpk pack --azureTrustedSignFile` integration. It is for organizations in the USA, Canada, the EU and the UK, and for individuals in the USA and Canada only. It does not make the SmartScreen warning go away at once: since 2024 no certificate does, and reputation comes with the downloads ([Microsoft, Code signing options](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options)). Only an app from the Microsoft Store shows no warning from the first day. (With Velopack `1.2.161`, `--azureTrustedSignFile` runs on Windows via `signtool.exe` and the Artifact Signing dlib; Velopack `1.3+` signs directly without `signtool.exe`.)

`vpk` authenticates via `DefaultAzureCredential` using environment variables. In GitHub **Settings -> Secrets and variables -> Actions**:

| Kind | Name | Value |
| :--- | :--- | :--- |
| Secret | `AZURE_TENANT_ID` | Entra tenant ID |
| Secret | `AZURE_CLIENT_ID` | Service principal client ID with *Artifact Signing Certificate Profile Signer* role |
| Secret | `AZURE_CLIENT_SECRET` | Service principal client secret |
| Variable | `AZURE_SIGNING_ENDPOINT` | Artifact Signing account endpoint URL |
| Variable | `AZURE_SIGNING_ACCOUNT` | Artifact Signing account name |
| Variable | `AZURE_SIGNING_PROFILE` | Certificate profile name |
| Variable | `AZURE_SIGNING_ENABLED` | Set to `true` to enable in-pack Azure signing on `v*` tags |

---

## Option 3: Local `signtool.exe` or custom signing CLI

For local releases or a USB/cloud HSM certificate, pass Velopack's flags directly to `scripts/pack.ps1`:

```powershell
# Using signtool.exe parameters (absolute paths recommended):
.\scripts\pack.ps1 -SignParams '/td sha256 /fd sha256 /f C:\certs\windfall.pfx /tr http://timestamp.digicert.com'

# Using any custom signing CLI where {{file}} is substituted by Velopack:
.\scripts\pack.ps1 -SignTemplate 'AzureSignTool.exe sign ... {{file}}' -SignParallel 1
```

While neither `SIGNPATH_ENABLED` nor `AZURE_SIGNING_ENABLED` is `'true'`, `.github/workflows/release.yml` continues building, testing, and publishing unsigned releases without error.
