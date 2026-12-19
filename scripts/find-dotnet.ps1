# Finds a dotnet that can build Windfall, also one installed for this user only.
function Find-Dotnet {
    foreach ($candidate in "$env:ProgramFiles\dotnet\dotnet.exe", "$env:LOCALAPPDATA\Microsoft\dotnet\dotnet.exe", (Get-Command dotnet -ErrorAction SilentlyContinue).Source) {
        if ($candidate -and (Test-Path $candidate) -and ((& $candidate --list-sdks) -match '^10\.')) { return $candidate }
    }
    throw "Windfall is built with the .NET 10 SDK: winget install Microsoft.DotNet.SDK.10"
}
