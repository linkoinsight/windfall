# Windfall (v3 "Singularity")

[![CI](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml/badge.svg)](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-38bdf8.svg)](./LICENSE)
[![Platform: Windows 11](https://img.shields.io/badge/Platform-Windows%2011-0ea5e9.svg)](#quick-start-windows-11)

**The open-source (MIT), Windows 11-native voice & desktop agent**—bringing **OpenAI Skydive**-grade quiet, visual control, **direct Windows UI Automation** (including deep Electron & Chromium DOM awakening), a **60fps AI Virtual Cursor**, and **voice in 25 European languages that never leaves the computer** to **Google Antigravity**, **Claude Code**, **Cursor**, and **Codex** on your existing subscription.

---

## Why Windfall?

| Capability | Legacy Screenshot Agents | OpenAI Skydive | **Windfall v3 (Windows 11)** |
| :--- | :--- | :--- | :--- |
| **Action Speed** | 5–15s screenshot loops | ~300 clicks/min on video | **Direct UIA (`InvokePattern` / `ValuePattern`)**: a press takes a few ms, checking that something came of it about 0.2 s more. Common commands run locally, without a model |
| **Physical Mouse Hijacking** | Steals your mouse on every click | Dedicated cursor | **60fps Overlay AI Virtual Cursor** (physical mouse stays put on UIA controls!) |
| **Voice & Idle Token Burn** | Cloud STT / manual push-to-talk | Burns weekly quota while session stays open | **0 cloud tokens while listening**: speech is recognised on the computer, in 25 European languages |
| **Mid-Sentence Pauses** | Cuts off mid-thought | Streaming audio | A finished command runs after a 260 ms pause; a sentence that ends in "and" or "without a" waits for its other half |
| **On the screen** | Chat window or robotic TTS | Silent on-screen visuals | **One small capsule**: what it heard, what it is doing, a Stop button, its question or its answer. Nothing at all when nothing is going on |
| **Model & Subscription** | Pay-per-token API keys | Locked to ChatGPT Pro | **Model-agnostic MCP + Native Antigravity Plugin** (`Auto / Lite / Pro` 3-Gear Router) |
| **Long-Term Memory** | Stateless | Thread-bound | **Persistent `memory.json`** + 25-turn auto-compacting thread rotation |

---

## Architecture

```text
Windfall.sln
├── src/Windfall.Core/     # Models, Tiered Safety & Privacy Shield, Adaptive 3-Gear Brain, Memory Store, Local Reflex Router
├── src/Windfall.Native/   # Win32 Per-Monitor DPI v2, Event-driven SetWinEventHook World Model, Chromium Deep-UIA, SendInput, Hooks
├── src/Windfall.Audio/    # Microphone, speech recognition (Parakeet v3 and Silero VAD through sherpa-onnx), wake phrase, session
├── src/Windfall.Daemon/   # Click-through WPF Overlay (WDA_EXCLUDEFROMCAPTURE), 60fps AI Cursor, Auto-Advancing Guide Mode, the capsule, settings
├── src/Windfall.Mcp/      # 16-tool stdio MCP server (2025-03-26) over ACL-secured Windows Named Pipe
├── plugin/                # Native Google Antigravity Plugin (MCP + Supervised Sidecar + Zero-Alt-Tab Stop Hook + Skills + Rules)
└── tests/Windfall.Tests/  # xUnit automated test suite
```

---

## Quick Start (Windows 11)

Requires **[.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0)** (`winget install Microsoft.DotNet.SDK.9`).

### 1. Google Antigravity (recommended: voice, and answers on the screen)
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

- **The capsule** at the top of the screen shows up when Windfall listens, works, asks or answers, and leaves again. Drag it to where you want it. It never takes the keyboard from you, and it is not in screenshots or recordings. With nothing going on there is nothing on the screen; the leaf by the clock opens the settings.
- **`"Hey Windfall"` or `Ctrl+Space`** starts listening. Everything you say after that is a command, until you say *"that's all"*, *"go to sleep"* or *"stop listening"* (*"tack, det var allt"*, *"das war alles"*, *"c'est tout"* and so on), press `Ctrl+Space` again, or say nothing for 30 seconds.
- **Your own wake phrase:** say *"change the wake word to Hey Nova"* (*"byt väckningsord till Hej Kompis"*). Any phrase in any of the languages works. One with an uncommon name in it is safest: a word you use every day, such as "computer", will sometimes wake it by itself.
- **Languages:** English, Swedish, Danish, Finnish, German, Dutch, French, Spanish, Portuguese, Italian, Romanian, Polish, Czech, Slovak, Hungarian, Croatian, Slovenian, Bulgarian, Greek, Estonian, Latvian, Lithuanian, Maltese, Russian and Ukrainian. You do not choose one: just speak. Everyday commands (open, close tab, scroll, volume, next song, copy, undo …) run on the computer in all of them, without a model. The first start fetches the speech model, about 670 MB, once.
- **In-Place Focused Text Rewriting:** Pre-reads whichever non-password input box your blinking cursor is sitting in so *"Hey Windfall, fix what I just wrote"* rewrites drafts cleanly in ~65 ms across Electron (Antigravity, VS Code, Slack), browsers, and native apps.
- **Physical Mouse / Keyboard ("Human Wins"):** Moving your mouse or typing during execution pauses Windfall in `<5 ms` (deterministically distinguishing hardware input from `LLMHF_INJECTED` synthetic events).
- **Settings** (click the leaf by the clock): the wake phrase, with a button to try it out, the shortcut, how long it listens, when it asks, how much thought goes into a task, and whether answers are read aloud.
- **Switch it off:** *"close Windfall"*, which releases the microphone until you press `Ctrl+Space`. *Quit Windfall* in the menu of the leaf by the clock ends the program.
- **`Esc` (Single) / `Esc` ×2 (within 900 ms) or `"Stop"`:** Single `Esc` closes an answer, or says no to a question; `Esc` ×2 stops everything at once and lets go of all keys, and nothing runs until you press *Resume*.
- **Thinking (*Automatic* / *Quick* / *Thorough*):**
  - *Automatic*: 0-token local reflex for apps/URLs/UIA clicks → `flash_lite` for routine UI → `flash` + 25 ms screenshot for *"what do you see?"* → `pro` for deep reasoning/coding.
- **Ask me first (*Before risky steps* / *Only the serious ones* / *Do nothing, just tell*; `Tiered`, `Live` and `Dry-Run` in the configuration file):**
  - *Before risky steps* (default): Auto-allows read/guide & benign actions; asks before elevated/destructive ones; **hard-blocks** password fields and Privacy Shield windows (`1Password`, `Bitwarden`, `KeePass`, BankID, online banks, private browsing) in every mode.

### What Windfall checks

- **The control it was shown is the control it presses.** A number belongs to one control for as long as Windfall runs. If the control is gone, says something else, or a name fits more than one, nothing is pressed and the model is told why.
- **It asks before it sends, pays, deletes, installs or runs something** (in `Live`, only before what cannot be undone or costs money)**.** Buttons are judged in the same 25 languages and Norwegian, and a plain *OK* or *Yes* by the question next to it. Shortcuts, Enter, typed commands, programs and addresses are judged too. If a program does not say where the cursor is, Windfall asks before it types.
- **A yes is a mouse click.** The question never takes the keyboard, so typing cannot answer it. It closes as a no on `Esc` or after a minute, and nothing else runs while it is open.
- **It says what it saw.** Typed text and tick boxes are read back, and after a click the window is watched for a change. The model gets `verified`: true when the result was read back, false when it was looked for and not seen, empty when it could not be checked.
- **Your clipboard comes back** after a paste, with pictures, files and formatting, and what Windfall pastes stays out of the clipboard history (Win+V).

Known limits: a button with no name and no telling id cannot be judged by its words; apps that draw their own controls without describing them to Windows are seen only as pictures; a window that is always moving, such as a playing video, is reported as not checked.

## License

Released under the [MIT License](./LICENSE). What others have made and Windfall uses is listed in [THIRD-PARTY-NOTICES.md](./THIRD-PARTY-NOTICES.md).
