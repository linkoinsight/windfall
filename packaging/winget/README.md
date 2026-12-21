# Windows Package Manager (`winget`) manifests

Windfall's `winget` package identifier is `LinkoInsight.Windfall`.

## Generating manifests for a release

After building `out\Windfall-Setup.exe` (or downloading it from a GitHub release), run:

```powershell
.\scripts\make-winget-manifests.ps1
```

Or generate them from an existing SHA-256 hash without building locally:

```powershell
.\scripts\make-winget-manifests.ps1 -Version 0.7.0 -Sha256 <64-HEX-SHA256>
```

The script writes the three schema `1.9.0` files to `out\winget\manifests\l\LinkoInsight\Windfall\<version>\`:

- `LinkoInsight.Windfall.yaml`
- `LinkoInsight.Windfall.installer.yaml`
- `LinkoInsight.Windfall.locale.en-US.yaml`

The GitHub Actions release workflow also generates and uploads these manifests as the `winget-manifests` artifact on every build.

## Validating and submitting to `microsoft/winget-pkgs`

1. Validate locally with Windows Package Manager:
   ```powershell
   winget validate --manifest out\winget\manifests\l\LinkoInsight\Windfall\<version>
   ```
2. Test installing from the local manifest on a clean machine or Windows Sandbox:
   ```powershell
   winget settings --enable LocalManifestFiles
   winget install --manifest out\winget\manifests\l\LinkoInsight\Windfall\<version>
   ```
3. Submit a pull request to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) copying `manifests\l\LinkoInsight\Windfall\<version>\` into the repository (or use `wingetcreate submit`).
4. Once accepted, users can install Windfall with:
   ```powershell
   winget install LinkoInsight.Windfall
   ```
