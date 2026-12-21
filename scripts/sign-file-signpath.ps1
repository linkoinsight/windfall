<#
.SYNOPSIS
Signs one binary in place through SignPath so Velopack (`vpk pack --signTemplate`) can sign Windfall.exe, Windfall.Mcp.exe, Update.exe, and Setup.exe while packing.
.DESCRIPTION
Invoked by Velopack during `vpk pack --signTemplate "pwsh -NoProfile -ExecutionPolicy Bypass -File <abs-path>\sign-file-signpath.ps1 -File {{file}}" --signParallel 1`.
Requires the `SignPath` PowerShell module (4.x) to be installed beforehand and the SIGNPATH_* environment variables to be set.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$File,
    [string]$OrganizationId = $env:SIGNPATH_ORG_ID,
    [string]$ApiToken = $env:SIGNPATH_API_TOKEN,
    [string]$ProjectSlug = $(if ($env:SIGNPATH_PROJECT_SLUG) { $env:SIGNPATH_PROJECT_SLUG } else { "windfall" }),
    [string]$SigningPolicySlug = $(if ($env:SIGNPATH_SIGNING_POLICY_SLUG) { $env:SIGNPATH_SIGNING_POLICY_SLUG } else { "release-signing" }),
    [string]$ArtifactConfigurationSlug = $env:SIGNPATH_ARTIFACT_CONFIG_SLUG
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $File)) {
    throw "File to sign does not exist: $File"
}
if ([string]::IsNullOrWhiteSpace($OrganizationId)) {
    throw "SIGNPATH_ORG_ID (or -OrganizationId) is required."
}
if ([string]::IsNullOrWhiteSpace($ApiToken)) {
    throw "SIGNPATH_API_TOKEN (or -ApiToken) is required."
}

$targetPath = (Resolve-Path -LiteralPath $File).Path
if (-not (Get-Command Submit-SigningRequest -ErrorAction SilentlyContinue)) {
    Import-Module SignPath -ErrorAction Stop
}

$tempSigned = "$targetPath.signpath-signed"
if (Test-Path -LiteralPath $tempSigned) { Remove-Item -LiteralPath $tempSigned -Force }

try {
    $params = @{
        OrganizationId     = $OrganizationId
        ApiToken           = $ApiToken
        ProjectSlug        = $ProjectSlug
        SigningPolicySlug  = $SigningPolicySlug
        InputArtifactPath  = $targetPath
        OutputArtifactPath = $tempSigned
        WaitForCompletion  = $true
    }
    if (-not [string]::IsNullOrWhiteSpace($ArtifactConfigurationSlug)) {
        $params.ArtifactConfigurationSlug = $ArtifactConfigurationSlug
    }

    Submit-SigningRequest @params | Out-Null
    if (-not (Test-Path -LiteralPath $tempSigned)) {
        throw "SignPath did not write signed output for $targetPath"
    }
    Move-Item -LiteralPath $tempSigned -Destination $targetPath -Force
}
finally {
    if (Test-Path -LiteralPath $tempSigned) { Remove-Item -LiteralPath $tempSigned -Force }
}
