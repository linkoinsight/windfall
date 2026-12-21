# Code Signing (SignPath Foundation)

Windfall is an open-source Windows application. Until releases are code-signed, Windows SmartScreen shows an *"Unknown publisher"* warning on `Windfall-Setup.exe`.

[SignPath Foundation](https://signpath.org/) provides free Authenticode code signing for open-source projects built on GitHub-hosted runners.

## 1. Eligibility & onboarding checklist

Before applying at https://signpath.org/projects/submit:

1. **Public repository & OSI license:** `github.com/linkoinsight/windfall` is public under the MIT license.
2. **GitHub-hosted builds only:** `.github/workflows/release.yml` runs solely on `windows-latest`.
3. **Code Signing Policy:** Publish the team roles, signing scope, and privacy statement (this file serves as the draft policy):
   - **Scope:** Official tagged releases (`v*`) built by `.github/workflows/release.yml` from `linkoinsight/windfall`.
   - **Team roles:** Project owner (`linkoinsight`) acts as Author and Approver (or designates a separate Reviewer once collaborators join).
   - **Privacy:** Windfall sends no telemetry; speech recognition runs locally on the user's computer, and only requests that require thinking go to the assistant the user already installed.
4. **README acknowledgement (add once approved):**
   > Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## 2. SignPath configuration

In the SignPath dashboard:

1. Connect GitHub repository `linkoinsight/windfall` as a Trusted Build System.
2. Create project slug `windfall` (or match the value you put in `SIGNPATH_PROJECT_SLUG`).
3. Create an Artifact Configuration for the Velopack installer (`Windfall-Setup.exe`) — and optionally a second configuration for `out/program` (`Windfall.exe`, `Windfall.Mcp.exe`, `Windfall.*.dll`) signed before `vpk pack` so both the installer and installed executables carry the signature.
4. Create signing policy `release-signing` linked to your SignPath Foundation certificate and restricted to tag builds from `release.yml`.

## 3. Enabling signing in GitHub Actions

In GitHub **Settings -> Secrets and variables -> Actions**:

| Kind | Name | Value |
| :--- | :--- | :--- |
| Secret | `SIGNPATH_API_TOKEN` | API token for the SignPath CI user |
| Secret | `SIGNPATH_ORG_ID` | SignPath organization UUID |
| Variable | `SIGNPATH_PROJECT_SLUG` | SignPath project slug (defaults to `windfall`) |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | Signing policy slug (defaults to `release-signing`) |
| Variable | `SIGNPATH_ENABLED` | Set to `true` once SignPath is approved and configured |

While `SIGNPATH_ENABLED` is unset (or not `true`), `.github/workflows/release.yml` skips the signing step and continues building, testing, and publishing unsigned releases without error.

When `SIGNPATH_ENABLED` is `true` on a `v*` tag push:

1. `release.yml` uploads `Windfall-Setup.exe` as an artifact (`id: upload-setup`).
2. `signpath/github-action-submit-signing-request@v3` signs the artifact and writes the signed `Windfall-Setup.exe` back to `out/Windfall-Setup.exe`.
3. `scripts/make-winget-manifests.ps1` hashes the final (signed) `out/Windfall-Setup.exe` so the generated `winget` manifests match the published file.
4. `Publish` attaches the signed `Windfall-Setup.exe` to the GitHub release.
