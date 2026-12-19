# Windfall

[![CI](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml/badge.svg)](https://github.com/linkoinsight/windfall/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-38bdf8.svg)](./LICENSE)

**Use your Windows computer by talking to it.** Say *"Hey Windfall"* and then what you want, in any of 25 European languages. Windfall opens, clicks, types and answers on the screen, and asks before it sends, pays or deletes.

- **Your voice stays on the computer.** Speech is recognised there, without a cloud service and without an account.
- **Your own assistant does the thinking**: Antigravity, GitHub Copilot, Claude Code, Codex, Cursor and others, with the plan you already have. Goose and OpenCode can use a model on your own computer. See [Assistants](#assistants).
- **Everyday things need no assistant.** Opening programs, closing tabs, scrolling, volume, copying and undoing are done on the computer, in all the languages.
- **Your mouse stays yours.** Windfall presses buttons through Windows itself and shows where with a pointer of its own. Touch the mouse or the keyboard and it stops.
- **Out of the way.** One small capsule at the top of the screen while something is going on, and nothing at all when nothing is.

Windows 11, open source, MIT.

## Install

Windfall is built from source for now. You need the [.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0) (`winget install Microsoft.DotNet.SDK.9`).

```powershell
git clone https://github.com/linkoinsight/windfall
cd windfall
.\scripts\install-plugin.ps1 -StartDaemon
```

The first start fetches the speech model, about 670 MB, once. If you use Google Antigravity, open **Plugins → Installed → Windfall Desktop** there and choose **Enable**: Windfall then starts with it, and Antigravity can use it too.

To let Claude Code, Cursor or Codex use your computer through Windfall from their own windows:

```powershell
.\scripts\install-claude-cursor.ps1 -Client claude   # or cursor, or codex
```

## Use it

| You want to | Say or press |
| :--- | :--- |
| Start | *"Hey Windfall"*, or `Ctrl+Space` |
| Say it all at once | *"Hey Windfall, open Spotify"* |
| End | *"that's all"*, *"tack, det var allt"*, *"das war alles"*, *"c'est tout"* …, `Ctrl+Space` again, or say nothing for 30 seconds |
| Stop what it is doing | *"stop"*, the Stop button, or just use your mouse or keyboard |
| Stop everything at once | `Esc` twice. Nothing runs until you press *Resume* |
| Change the wake phrase | *"change the wake word to Hey Nova"*, *"byt väckningsord till Hej Kompis"*, or in the settings |
| Switch the microphone off | *"close Windfall"*. `Ctrl+Space` brings it back |

Drag the capsule to where you want it. It never takes the keyboard from you, and it is not in screenshots or recordings. The leaf by the clock opens the settings, and its menu ends the program.

**Languages:** English, Swedish, Danish, Finnish, German, Dutch, French, Spanish, Portuguese, Italian, Romanian, Polish, Czech, Slovak, Hungarian, Croatian, Slovenian, Bulgarian, Greek, Estonian, Latvian, Lithuanian, Maltese, Russian and Ukrainian. You do not choose one: just speak.

**Wake phrase:** any words in any of the languages work. One with an uncommon name in it is safest: a word you use every day, such as "computer", will sometimes wake it by itself.

## Assistants

Anything that takes thought goes to an assistant you already have. Windfall uses the first one it finds, and you can choose another, and its model, in the settings. Windfall starts the assistant's own program and speaks to it through the open [Agent Client Protocol](https://agentclientprotocol.com). It never sees your password or your keys.

| Assistant | What has to be on the computer |
| :--- | :--- |
| Antigravity | The Antigravity command line (`agy`), signed in |
| GitHub Copilot | Copilot CLI (`copilot`), signed in |
| Cursor | Cursor CLI (`cursor-agent`), signed in |
| Codex | Codex CLI (`codex`), signed in, and [Node.js](https://nodejs.org) |
| Claude Code | Claude Code (`claude`), signed in, and [Node.js](https://nodejs.org) |
| Gemini CLI, Goose, OpenCode, Qwen Code, Kimi, Cline, Mistral Vibe | Their command line, set up |

Antigravity and Claude Code have been tried with real requests. The others follow the same protocol but have not been tried yet; please [tell us](https://github.com/linkoinsight/windfall/issues) how they do.

**A model on your own computer:** install Goose or OpenCode and choose a local model there.

**Another assistant:** anything that speaks the protocol works. Put how to start it in `%LOCALAPPDATA%\Windfall\config.json`:

```json
{ "assistantCommand": "my-assistant --acp" }
```

What goes to the assistant: what you said, the name of the window in front and its controls, the names of the other windows, the text you have selected, the text in the field you are writing in and what you have asked Windfall to remember. When the question is about how something looks, or the window has few controls to read, a picture of it too. Passwords are left out, and so is everything in password managers, BankID, online banks and private browsing, the name of the window included.

## What it checks

- **The control it was shown is the control it presses.** If the control is gone, says something else, or a name fits more than one, nothing is pressed and the assistant is told why.
- **It asks before it sends, pays, deletes, installs or runs something.** Buttons are judged in the same 25 languages and Norwegian, and a plain *OK* or *Yes* by the question next to it. You can choose to be asked only about the serious ones, or to have Windfall do nothing and just tell.
- **A yes is a mouse click.** The question never takes the keyboard, so typing cannot answer it. It closes as a no on `Esc` or after a minute, and nothing else runs while it is open.
- **Anything the assistant wants to do by other means**, such as running a command, changing a file or looking something up, is asked about first. Antigravity, Claude Code, Codex, Gemini CLI, Goose, OpenCode and Qwen Code are set to ask, also when you have told them to go on by themselves in your other work; the others follow their own settings. What they find harmless, such as reading a file, they can do without asking. If you have chosen to be asked only about the serious things, it may look things up without asking.
- **Password fields and private windows are closed to it** in every mode.
- **It says what it saw.** Typed text and tick boxes are read back, and after a click the window is watched for a change. The assistant is told whether the result was seen.
- **Your clipboard comes back** after a paste, with pictures, files and formatting.

Known limits: a button with no name and no telling id cannot be judged by its words; programs that draw their own controls without describing them to Windows are seen only as pictures; a window that is always moving, such as a playing video, is reported as not checked; windows that run as administrator cannot be controlled.

## How it is built

```text
src/Windfall.Core/     Safety rules, languages, everyday commands, and the connection to the assistants
src/Windfall.Native/   Reading and pressing controls through Windows UI Automation, the keyboard and the clipboard
src/Windfall.Audio/    Microphone, speech recognition (Parakeet v3 and Silero VAD through sherpa-onnx), wake phrase
src/Windfall.Daemon/   The program itself: capsule, pointer, guide and settings
src/Windfall.Mcp/      The 16 tools an assistant can use, as an MCP server
plugin/                The plugin for Google Antigravity
tests/                 dotnet test Windfall.sln -c Release
```

## License

[MIT](./LICENSE). What others have made and Windfall uses is listed in [THIRD-PARTY-NOTICES.md](./THIRD-PARTY-NOTICES.md).
