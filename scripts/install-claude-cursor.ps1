<#
.SYNOPSIS
Registers Windfall's MCP server (`Windfall.Mcp.exe`) with Claude Code, Cursor, or OpenAI Codex CLI.
#>
param(
    [ValidateSet("claude", "cursor", "codex", "print")]
    [string]$Client = "print"
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$dotnet = if (Test-Path "C:\Program Files\dotnet\dotnet.exe") { "C:\Program Files\dotnet\dotnet.exe" } else { "dotnet" }

$mcpExe = Join-Path $repoRoot "src\Windfall.Mcp\bin\Release\net9.0\Windfall.Mcp.exe"
if (-not (Test-Path $mcpExe)) {
    Write-Host "Building Windfall Release binaries..." -ForegroundColor Cyan
    & $dotnet build (Join-Path $repoRoot "Windfall.sln") -c Release -m:1 -nr:false
}

$escaped = $mcpExe.Replace("\", "/")

switch ($Client) {
    "claude" {
        Write-Host "Registering Windfall MCP server with Claude Code..." -ForegroundColor Cyan
        & claude mcp add windfall -- $mcpExe
    }
    "codex" {
        Write-Host "Add this entry to your ~/.codex/config.toml:" -ForegroundColor Cyan
        Write-Host @"
[mcp_servers.windfall]
command = "$escaped"
args = []
"@
    }
    "cursor" {
        $cursorMcp = Join-Path $env:USERPROFILE ".cursor\mcp.json"
        Write-Host "Add this entry to $cursorMcp :" -ForegroundColor Cyan
        Write-Host @"
{
  "mcpServers": {
    "windfall": {
      "command": "$escaped",
      "args": []
    }
  }
}
"@
    }
    default {
        Write-Host "Windfall MCP Executable: $mcpExe" -ForegroundColor Green
        Write-Host "  Claude Code : .\scripts\install-claude-cursor.ps1 -Client claude"
        Write-Host "  Cursor      : .\scripts\install-claude-cursor.ps1 -Client cursor"
        Write-Host "  Codex CLI   : .\scripts\install-claude-cursor.ps1 -Client codex"
        Write-Host "  Antigravity : .\scripts\install-plugin.ps1"
    }
}
