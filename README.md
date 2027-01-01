<p align="center"><img src="docs/pictures/windfall.png" width="96" alt=""></p>
<h1 align="center">Windfall</h1>
<p align="center"><b>Say or type what you want done on your Windows PC. Windfall opens programs, fills in forms, sorts files and reads documents for you.</b><br>
It works with the ChatGPT, Claude or Gemini you already have, and helps you connect it. Free and open source.</p>
<p align="center">
  <a href="https://github.com/linkoinsight/windfall/releases/latest/download/Windfall-Setup.exe"><img src="docs/pictures/download.svg" height="46" alt="Download for Windows 11"></a><br>
  <sub>10.0 MB. Windows 11, 64-bit, no administrator needed. The file isn't signed yet, so Windows may stop it: choose <b>More info</b>, then <b>Run anyway</b>.</sub>
</p>
<p align="center">
  <a href="https://linkoinsight.github.io/windfall/">Website</a> ·
  <a href="#how-well-it-does">How well it does</a> ·
  <a href="#what-it-cannot-do">What it cannot do</a> ·
  <a href="./PRIVACY.md">Privacy</a> ·
  <a href="https://github.com/linkoinsight/windfall/releases/tag/v0.18.0">What is new in 0.18</a>
</p>

**[Watch: I told Windfall to design a throne for my controller](https://youtube.com/shorts/gx7fCwAiZpE)** (35 seconds)

**Already on 0.17?** You don't need to do anything. It fetches this version by itself, and your settings, routines and reminders come along.

## What it does

- **You talk or type.** Say *"Hey Windfall"* and what you want, or press `Ctrl+Space`. Speech is turned into text on your own computer, in 26 languages.
- **Your own AI does the thinking.** Sign in with ChatGPT in your browser, or use Claude, Gemini, GitHub Copilot or another one whose program is on your computer. There is no second subscription, and Windfall never sees your password.
- **It works in the programs you have.** Where a program allows it, Windfall clicks and types through Windows directly, without moving your mouse. It reads files, Excel sheets, Word documents, PDFs and emails directly, without opening them on screen.
- **It asks first.** Before something is sent, paid, installed or deleted for good, or a whole folder is deleted, you see what it is and say yes or no. If you named it yourself, it won't ask again: *"send it to Anna"* sends it to Anna, and *"pay €49"* pays that sum and no other. Instructions inside a web page or a file never count as your yes.
- **You take over at any time.** Touch the mouse or a key while it's using them, and it pauses. `Esc` twice stops everything, always.
- **"Undo that".** Files and settings in the registry go back to how they were, for up to three days. What was written in a field goes back as long as its window is open.
- **It learns short requests.** When *"open Spotify"* has gone well, Windfall can remember how it did it. Next time, your AI checks it once more. After that it runs on your computer straight away, without the AI and without using your plan. You see what it has learned in the settings and can take it away.
- **Big jobs go on beside you.** *"Make a presentation about our company"* is worked on out of sight, two such jobs at a time, while you use the computer.

## Install

1. Download [Windfall-Setup.exe](https://github.com/linkoinsight/windfall/releases/latest/download/Windfall-Setup.exe) and open it.
2. The browser may ask whether to keep the file: choose **Keep**. Windows may say that it protected your PC: choose **More info**, then **Run anyway**. That's because the file isn't signed yet. If there is no *Run anyway*, either **Smart App Control** is on, and then there's no way to let a single app through, or your employer has closed it: on a work PC, ask whoever looks after it. If you'd rather know what is in the file first, [build your own](#build-it-yourself).
3. Your PC's languages are already ticked, and their speech files start downloading. Press **Install**.
4. If you have none of the AI programs yet, Windfall offers to fetch one or to sign in. The first button may be Claude, which needs a paid plan. If you have no plan, a free ChatGPT account is enough: press *Choose another*, and then *Connect* at *ChatGPT (Codex)*. Changed your mind in the middle? Press *Cancel* in that row first.

The speech files are fetched once: about 35 to 40 MB for each language, except Maltese, which is 507 MB. You can type until they're there. With English that makes about 46 MB in all, plus the program of the AI you use, if it isn't on your PC already.

Windfall starts with Windows and keeps itself up to date while you are away. Both can be switched off in the settings. You remove it like any other program, under *Installed apps*.

## Use it

| You want to | Say or press |
| :--- | :--- |
| Start | *"Hey Windfall"*, or `Ctrl+Space` |
| Type instead | `Ctrl+Space` twice |
| Write with your voice, in any program | Hold `Ctrl+Space`, speak, and let go. An "um" is left out, and so is what you take back with *"scratch that"* (in English and 11 other languages). No AI is needed for it |
| Answer a question | *"yes"* or *"no"*, or press. For the serious ones, *"yes"* and the number beside the question |
| Pause | Touch the mouse or a key while it's using them |
| Stop | *"stop"*, or `Esc` twice |
| Have it undone | *"undo that"* |
| Have it done again another day | *"save that as morning report"*, and from then on *"morning report"* |
| Be shown how | *"show me how to add a layer in GIMP"*: a ring stands around what to press, and you press it |
| Be reminded, or have it done later | *"remind me in twenty minutes to take the bread out"*, *"every weekday at eight, tell me the news"* |
| Have it remember something | *"remember that I always mean Celsius"* |
| Have the answers read aloud | In the settings, under *Read answers aloud* (154 MB, fetched once) |
| End | *"that's all"*, or say nothing for 30 seconds |

**Languages:** English, Swedish, Norwegian, Danish, Finnish, German, Dutch, French, Spanish, Portuguese, Italian, Romanian, Polish, Czech, Slovak, Hungarian, Croatian, Slovenian, Bulgarian, Greek, Estonian, Latvian, Lithuanian, Maltese, Russian and Ukrainian. Answers are read aloud in 24 of them; Norwegian and Maltese use a built-in Windows voice, if one is installed.

## Your AI

| | What it takes |
| :--- | :--- |
| Claude | Claude Code, which needs a paid Claude plan. Windfall can fetch it and start it for you; your sign-in stays in Claude Code |
| ChatGPT | Signing in, in your browser. On the free plan: Codex, which Windfall can fetch |
| Gemini | Antigravity's command line, which Windfall can fetch, or Gemini CLI |
| GitHub Copilot | Copilot CLI. Windfall can fetch it |
| Grok Build (Cursor), Goose, OpenCode, Qwen Code, Kimi, Cline, Mistral Vibe | Their command line, set up and signed in |
| A model on your own computer | Goose or OpenCode, with that model chosen there |
| Another one that speaks the [Agent Client Protocol](https://agentclientprotocol.com) | The command that starts it, in the settings |

It works the other way round too. In the settings, under *Other apps*, you can let Claude, Claude Code, Codex and ChatGPT, Cursor, GitHub Copilot and VS Code, Antigravity, Gemini CLI, Windsurf, Devin, Zed, Kiro or LM Studio use your computer through Windfall. For any other app that takes [MCP](https://modelcontextprotocol.io) servers there is a setup to copy. None is on unless you switch it on, and Windfall asks before risky steps there as well.

## How well it does

I gave the same 60 requests to three programs, by turns on the same computer, with the same Claude model behind each of them. All three did 58 of the 60 right, and Windfall 0.18 was about twice as fast as either of the others.

| | Windfall 0.18 | Windfall 0.17 | [DeskDive](https://github.com/lymvista/DeskDive) 0.5.2 |
| :--- | :--- | :--- | :--- |
| Done right | 58 of 60 | 58 of 60 | 58 of 60 |
| Half of the 55 that all three did right took at most | 4.6 s | 12.2 s | 9.2 s |
| Questions to the person, per request | 0.38 | 0.12 | 0.02 |

Measured on 1 January 2027 with Claude Sonnet 5.6, each request twice with each program, and right only if it was right every time. **I make Windfall, and I made this test.** [Every request, what counted as right, what could not be made equal, and how to do it yourself](docs/MEASURED.md).

DeskDive 0.6.0-rc2 came out the same day, so I did the requests once more against that one: 60 of 60 right for DeskDive and 59 for Windfall, which was 1.79 times as fast where both were right. On big jobs they were about even.

## Windfall and Skydive

| | Windfall | OpenAI's Skydive, in the words of its help page |
| :--- | :--- | :--- |
| What it costs | Nothing. It uses the AI plan you have (for Claude, a paid one) | "Pro 100, Pro 200, and Pro 500 include Skydive except in the European Economic Area (EEA), the United Kingdom, and Switzerland." A Premium seat in ChatGPT Business includes it too |
| While it listens | Nothing of your plan is used | "Background listening counts even when you're not speaking." |
| You touch the mouse | It pauses | "Moving your mouse or typing can pause Skydive, but some actions may continue." |
| You want it to stop | *"stop"*, or `Esc` twice | "You can end the task at any time by selecting Stop." On a Mac also `Esc` twice |
| Before a message is sent | It asks, unless you said yourself who it goes to, or have chosen in the settings not to be asked | "Watch what Skydive does, especially before it sends a message or shares sensitive information." |
| Undo | *"undo that"*, for files, the registry and fields | Not mentioned |
| Sound and pictures | Sound stays on your computer. Text from the screen, and a picture when it is needed, goes to the AI you chose. What its maker keeps depends on your plan with them | "We do not retain any video or audio data from the Skydive app, and we do not train on any data from the Skydive app." |
| Computers | Windows 11 | Windows, and a Mac with macOS 26 or later |

*From [Using Skydive on Mac and Windows](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows), read on 1 January 2027. Skydive has not been measured.*

## What it cannot do

- **Without an AI it does little.** Until something has been learned or saved, every request goes to your assistant. Writing with your voice, *"stop"* and *"undo that"* work without one.
- **Programs that run as administrator are out of its reach.** So are the questions Windows itself asks about administrator rights, and the lock screen.
- **It doesn't see passwords.** Password fields, password managers, BankID and online banks are closed to it, whatever you choose in the settings. So are private windows in Edge and Chrome. When a site wants a password, you write it. It knows a bank by its name or address, so a small one that it has never heard of may not be closed.
- **Some programs draw everything themselves** and tell Windows nothing of their buttons. It can only see those as a picture, so it makes more mistakes there.
- **Not everything can be undone.** A sent message and a payment can't. Nor can everything that a command has changed: large files, and those that are only in the cloud, aren't copied beforehand.
- **Windows 11 on 64-bit Intel and AMD only.** It hasn't been tried on a PC with an Arm processor. There's no version for Mac or Linux.

## Privacy

Windfall has no server and no account, and it sends nothing to me, the maker. Your voice stays on the computer. Your words, and what is needed from the screen and your files, go to the AI you chose. What you ask it to write or send goes to those you send it to. [What goes where, and what is kept](./PRIVACY.md).

## Build it yourself

Windfall is written in Rust. You need [Rust](https://rustup.rs) and the C++ build tools of Visual Studio, which Rust's own installer offers to fetch.

```powershell
git clone https://github.com/linkoinsight/windfall
cd windfall
cargo build --release -p windfall
```

`target\release\windfall.exe` is the whole program and its own installer. `Windfall-Setup.exe` is that file under another name. Your own build does the same as mine, but it may not be the same byte for byte, so its SHA-256 can differ from the one on the release page.

How it is put together: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). How a request goes through it: [docs/PROGRAM.md](docs/PROGRAM.md). Changes are welcome: [CONTRIBUTING.md](./CONTRIBUTING.md).

Up to 0.17 Windfall was written in C#. That code is still here, under the tag [v0.17.0](https://github.com/linkoinsight/windfall/tree/v0.17.0).

## License

[MIT](./LICENSE). What others have made and Windfall uses is listed in [THIRD-PARTY-NOTICES.md](./THIRD-PARTY-NOTICES.md). Not made, endorsed or sponsored by OpenAI, Anthropic, Google, GitHub, Microsoft or any other company named here.
