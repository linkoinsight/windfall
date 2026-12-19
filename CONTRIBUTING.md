# Contributing to Windfall

Contributions are welcome! Windfall is built clean-room in **C# / .NET 10** for Windows 11 with strict attention to **latency**, **quota efficiency**, and **user safety**.

## Core Engineering Principles

1. **Safety Invariants Are Non-Negotiable:**
   - Password controls (`IsPassword == true` or credential heuristics) and Privacy Shield apps (`1Password`, `Bitwarden`, `KeePass`, `InPrivate`/`Incognito`, `Windows Security`) must **always** remain hard-blocked and redacted in RAM across every `SafetyMode`.
   - `GlobalInputGuard` (`Esc`×2 emergency stop and `LLMHF_INJECTED` / `LLKHF_INJECTED` "Human Wins" physical override) must run on its own dedicated native Win32 message-pump thread with zero blocking I/O.
2. **UIA-First, Vision-Second:**
   - Prefer 2 ms Direct Windows UI Automation patterns (`InvokePattern`, `ValuePattern`, `SelectionItemPattern`, `TogglePattern`) over moving the user's physical mouse or streaming raw video frames.
3. **Zero Idle Cloud Tokens:**
   - Idle microphone listening, voice activity detection (Silero VAD), speech recognition (Parakeet v3 through sherpa-onnx), and `SetWinEventHook` World Model updates must run 100% locally.

## Development & Testing

```powershell
# Restore & build Release
dotnet build Windfall.sln -c Release

# Run the xUnit test suite
dotnet test Windfall.sln -c Release

# Make the installer and run it: out\Windfall-Setup.exe
.\scripts\pack.ps1 -Install
```

A release is made by a tag: `v0.5.0` for the version in `Directory.Build.props`. GitHub then builds the installer, installs and removes it on a clean computer, and publishes it. Those who have Windfall get it the next time it starts.

Windfall's languages are in `src/Windfall.Core/Languages`: `spoken.json` (what can be said) and `risky.json` (words on buttons that need a question). Corrections from people who speak them are very welcome.

Please include unit tests in `tests/Windfall.Tests/` for any new `LocalIntentRouter` pattern, `RiskPolicyEngine` rule, or `AdaptiveBrainClassifier` route.
