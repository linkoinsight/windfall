# Contributing to Windfall

Contributions are welcome! Windfall is built clean-room in **C# / .NET 9** for Windows 11 with strict attention to **latency**, **quota efficiency**, and **user safety**.

## Core Engineering Principles

1. **Safety Invariants Are Non-Negotiable:**
   - Password controls (`IsPassword == true` or credential heuristics) and Privacy Shield apps (`1Password`, `Bitwarden`, `KeePass`, `InPrivate`/`Incognito`, `Windows Security`) must **always** remain hard-blocked and redacted in RAM across every `SafetyMode`.
   - `GlobalInputGuard` (`Esc`×2 emergency stop and `LLMHF_INJECTED` / `LLKHF_INJECTED` "Human Wins" physical override) must run on its own dedicated native Win32 message-pump thread with zero blocking I/O.
2. **UIA-First, Vision-Second:**
   - Prefer 2 ms Direct Windows UI Automation patterns (`InvokePattern`, `ValuePattern`, `SelectionItemPattern`, `TogglePattern`) over moving the user's physical mouse or streaming raw video frames.
3. **Zero Idle Cloud Tokens:**
   - Idle microphone listening, Voice Activity Detection (`Silero VAD v5`), streaming speech recognition (`Sherpa-ONNX` + `Whisper.net`), and `SetWinEventHook` World Model updates must run 100% locally.

## Development & Testing

```powershell
# Restore & build Release
dotnet build Windfall.sln -c Release

# Run the xUnit test suite
dotnet test Windfall.sln -c Release

# Install into Google Antigravity
.\scripts\install-plugin.ps1
```

Please include unit tests in `tests/Windfall.Tests/` for any new `LocalIntentRouter` pattern, `RiskPolicyEngine` rule, or `AdaptiveBrainClassifier` route.
