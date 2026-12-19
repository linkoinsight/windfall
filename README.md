# Windfall (v3 "Singularity")

[![CI](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml/badge.svg)](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-38bdf8.svg)](./LICENSE)
[![Platform: Windows 11](https://img.shields.io/badge/Platform-Windows%2011-0ea5e9.svg)](#quick-start-windows-11)

**The open-source (MIT), Windows 11-native voice & desktop agent**—bringing **OpenAI Skydive**-grade silent visual fluidity, **2 ms Direct Windows UI Automation** (including deep Electron & Chromium DOM awakening), a **60fps AI Virtual Cursor**, and **zero-token `"Hey Windfall"` streaming neural speech** to **Google Antigravity**, **Claude Code**, **Cursor**, and **Codex** on your existing subscription.

---

## Why Windfall?

| Capability | Legacy Screenshot Agents | OpenAI Skydive | **Windfall v3 (Windows 11)** |
| :--- | :--- | :--- | :--- |
| **Action Speed** | 5–15s screenshot loops | ~300 clicks/min on video | **2 ms Direct UIA (`InvokePattern` / `ValuePattern`)** + `<90 ms` local reflexes |
| **Physical Mouse Hijacking** | Steals your mouse on every click | Dedicated cursor | **60fps Overlay AI Virtual Cursor** (physical mouse stays put on UIA controls!) |
| **Voice & Idle Token Burn** | Cloud STT / manual push-to-talk | Burns weekly quota while session stays open | **0 cloud tokens while listening** (`Silero VAD v5` + `Streaming Zipformer` + `Whisper.net`) |
| **Mid-Sentence Pauses** | Cuts off mid-thought | Streaming audio | **Semantic Thought-Hold VAD** (240 ms crisp command / 680 ms mid-clause hold) |
| **Feedback UX** | Chat window or robotic TTS | Silent on-screen visuals | **100% Silent Visual Dialogue** + **Zero-Alt-Tab Floating Glass Reply HUD** |
| **Model & Subscription** | Pay-per-token API keys | Locked to ChatGPT Pro | **Model-agnostic MCP + Native Antigravity Plugin** (`Auto / Lite / Pro` 3-Gear Router) |
| **Long-Term Memory** | Stateless | Thread-bound | **Persistent `memory.json`** + 25-turn auto-compacting thread rotation |

---

## Architecture

```text
Windfall.sln
├── src/Windfall.Core/     # Models, Tiered Safety & Privacy Shield, Adaptive 3-Gear Brain, Memory Store, Local Reflex Router
├── src/Windfall.Native/   # Win32 Per-Monitor DPI v2, Continuous 0ms SetWinEventHook World Model, Chromium Deep-UIA, SendInput, Hooks
├── src/Windfall.Audio/    # Sherpa-ONNX Silero VAD v5, 40ms Streaming Zipformer partials, Thought-Hold Coalescer, 12-thread Whisper
├── src/Windfall.Daemon/   # Click-through WPF Overlay (WDA_EXCLUDEFROMCAPTURE), 60fps AI Cursor, Auto-Advancing Guide Mode, Glass Pill
├── src/Windfall.Mcp/      # 16-tool stdio MCP server (2025-03-26) over ACL-secured Windows Named Pipe
├── plugin/                # Native Google Antigravity Plugin (MCP + Supervised Sidecar + Zero-Alt-Tab Stop Hook + Skills + Rules)
└── tests/Windfall.Tests/  # xUnit automated test suite
```

---

## Quick Start (Windows 11)

Requires **[.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0)** (`winget install Microsoft.DotNet.SDK.9`).

### 1. Google Antigravity (Recommended — Full Voice + Sidecar + Zero-Alt-Tab Reply HUD)
```powershell
dotnet test Windfall.sln -c Release
.\scripts\install-plugin.ps1
```
Then open **Plugins → Installed → Windfall Desktop** in Antigravity and click **Enable**.

### 2. Claude Code / Cursor / Codex CLI (MCP Mode)
```powershell
.\scripts\install-claude-cursor.ps1 -Client claude   # or -Client cursor / -Client codex
```

---

## Controls & Safety Modes

- **`"Hey Windfall"` (Wake On by default) or `Ctrl+Space`:** Wake hands-free in ~40 ms while speaking (streams live words on the top Glass Pill; 0 idle cloud tokens). Say *"go to sleep"* / *"stop listening"* or press `Ctrl+Space` to return to `Wake On` standby, or click the pill button (`Wake On` → `Mic Live` → `Mic Off`).
- **In-Place Focused Text Rewriting:** Pre-reads whichever non-password input box your blinking cursor is sitting in so *"Hey Windfall, fix what I just wrote"* rewrites drafts cleanly in ~65 ms across Electron (Antigravity, VS Code, Slack), browsers, and native apps.
- **Physical Mouse / Keyboard ("Human Wins"):** Moving your mouse or typing during execution pauses Windfall in `<5 ms` (deterministically distinguishing hardware input from `LLMHF_INJECTED` synthetic events).
- **`✕` Pill Button / `Ctrl+Shift+Space` / *"close Windfall"*:** Completely hides the Windfall bar & overlay from your screen and shuts off the microphone (`0` mic access). Press **`Ctrl+Space`**, **`Ctrl+Shift+Space`**, or double-click the Windfall system-tray icon anytime to bring it right back.
- **`Esc` (Single) / `Esc` ×2 (within 900 ms) or `"Stop"`:** Single `Esc` dismisses any floating reply card; `Esc` ×2 latches the hard emergency stop and releases all modifier keys immediately.
- **Pill Brain Gear (`Auto` / `Lite` / `Pro`):**
  - `Auto`: `<90 ms` 0-token local reflex for apps/URLs/UIA clicks → `flash_lite` for routine UI → `flash` + 25 ms screenshot for *"what do you see?"* → `pro` for deep reasoning/coding.
- **Pill Safety Mode (`Tiered` / `Dry-Run` / `Live`):**
  - `Tiered` *(default)*: Auto-allows read/guide & benign actions; prompts interactive confirmation for elevated/destructive actions; **always hard-blocks** password fields (`IsPassword`) and Privacy Shield apps (`1Password`, `Bitwarden`, `KeePass`, `InPrivate`/`Incognito`).

## License

Released under the [MIT License](./LICENSE).
