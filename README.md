<p align="center"><img src="docs/pictures/windfall.png" width="96" alt=""></p>
<h1 align="center">Windfall</h1>
<p align="center"><b>Tell your Windows PC what you want. It clicks, types and gets it done.</b><br>
Free and open source. The alternative to OpenAI's Skydive that runs on the AI subscription you already have.</p>
<p align="center">
  <a href="https://github.com/linkoinsight/windfall/releases/latest/download/Windfall-Setup.exe"><img src="docs/pictures/download.svg" height="46" alt="Download for Windows 11"></a><br>
  <sub>Windows 11, 64-bit. No administrator needed. The file is not signed yet, so Windows may stop it: choose <b>More info</b>, then <b>Run anyway</b>.</sub>
</p>
<p align="center">
  <a href="https://github.com/linkoinsight/windfall/actions/workflows/ci.yml"><img src="https://github.com/linkoinsight/windfall/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/linkoinsight/windfall/releases/latest"><img src="https://img.shields.io/github/v/release/linkoinsight/windfall?color=38bdf8" alt="Latest release"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-38bdf8.svg" alt="License: MIT"></a>
</p>
<p align="center">
  <a href="https://linkoinsight.github.io/windfall/"><b>Play what it has made</b></a> ·
  <a href="https://youtu.be/I3auD2tc4S4">Watch it, 3½ minutes</a> ·
  <a href="docs/real-examples.md">97 real requests, 90 done</a> ·
  <a href="#windfall-and-skydive">Windfall and Skydive</a> ·
  <a href="#how-well-it-does">How well it does</a> ·
  <a href="https://linkoinsight.github.io/windfall/plan/">What comes next</a>
</p>
<p align="center"><img src="docs/pictures/windfall.gif" width="720" alt="The first thing Windfall offers is pressed: Draw an orange cat in Paint. Paint opens, and the cat is drawn and coloured stroke by stroke."></p>
<p align="center"><i>One press on the first card it shows: "Draw an orange cat in Paint". Done in 68 seconds, shown here in 11. <a href="docs/real-examples.md">See 97 more, with what was asked and how long each took</a></i></p>

- **Talk or type.** Say *"Hey Windfall"* and then what you want, in any of 25 European languages, or press `Ctrl+Space` twice and write it. Speech is recognised on your computer, without a cloud service and without an account. [What goes where](./PRIVACY.md).
- **It runs on the AI you already have.** Claude, ChatGPT, Gemini, GitHub Copilot, Cursor or another. There is no second subscription, and Windfall never sees your password. Tried with Claude, ChatGPT and Gemini; the others connect in the same way. [How to connect it](#install).
- **It does the thing, in the programs you use.** It opens, clicks, types and answers on the screen, and asks before it sends, pays or deletes. Opening programs, closing tabs, volume and other everyday things need no AI at all.
- **You stay in charge.** Touch the mouse or the keyboard and it stops. *"Undo that"*, and the files are back where they were, with their old names and contents. (With Claude Code, and with Gemini.)
- **Level with people on Microsoft's own test.** 118 of 154 Windows Agent Arena tasks done (77 %, half of them in under 43 seconds) with Windfall 0.13 and Claude Sonnet 5.6. The people in Microsoft's study did 74.5 %. [How it was measured](#how-well-it-does).

## Windfall and Skydive

| | Windfall | Skydive |
| :--- | :--- | :--- |
| Costs | Nothing. It uses the AI plan you have, and several of those have a free one | ChatGPT Pro, or a Premium seat in ChatGPT Business. For some others an hour a week until 2 January 2027 |
| Where | Everywhere | With ChatGPT Pro not in the EU/EEA, the UK or Switzerland |
| Which AI | Claude, ChatGPT, Gemini, Copilot, Cursor or another, or a model on your own computer | The one in ChatGPT |
| While it listens | Nothing of your plan is used | Counts as usage, "even when you're not speaking" |
| You touch the mouse | It stops | It can pause, "but some actions may continue" |
| Before a message is sent | It asks | "Watch what Skydive does, especially before it sends a message" |
| You want your files back as they were | *"Undo that"* (with Claude Code, and with Gemini) | Undo is not mentioned |
| Computers | Windows 11 | Windows, and Mac with macOS 26 or later |
| Source code | Open, MIT | Closed |

*The column about Skydive is from [OpenAI's own page](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows), read on 27 December 2026.*

## More of what it does

- **It takes on big jobs.** *"Make a presentation about our company"*, or a film, a report or a little program: with Claude Code it is done in the background, from research to finished file, while you go on with your day.
- **It shows you how, too.** *"Show me how to add a layer in GIMP"*: a ring around the first thing to press, and when you have pressed it, one around the next. You do it yourself, and know it from then on.
- **You say it once.** *"Always write dates like 3 September in my spreadsheets."* Windfall shows what it keeps, and does it like that from then on.
- **It talks back, if you like.** *"Read your answers aloud from now on."* A natural voice in 31 languages, made on your own computer, with no cloud service and nothing to pay.
- **It can work beside you.** Say *"in the background"*, and Windfall goes to the web pages in a browser of its own while you go on with what you are doing.
- **Your mouse stays yours.** Windfall presses buttons through Windows itself and shows where with a pointer of its own.
- **Easy on your plan.** Listening and everyday things use nothing of it, small tasks little, and a big job leaves the last fifth to you.
- **Out of the way.** One small capsule at the top of the screen while something is going on, and nothing at all when nothing is.

[![A rider with a beret on a bridge over the Seine at sunset](https://linkoinsight.github.io/paris-at-sunset/share.jpg)](https://linkoinsight.github.io/paris-at-sunset/)
*"Build me a game where I can ride a bike through Paris at sunset." [Ride it in your browser](https://linkoinsight.github.io/paris-at-sunset/), on a phone or a computer. It started from that sentence, and Windfall made it by itself, in the background: [how it was made](https://github.com/linkoinsight/paris-at-sunset#how-it-was-made).*

Windows 11, open source, MIT. Not made, endorsed or sponsored by OpenAI, Anthropic, Google, GitHub or any other company named here.

## Install

1. Download **[Windfall-Setup.exe](https://github.com/linkoinsight/windfall/releases/latest/download/Windfall-Setup.exe)** and open it. It does not ask for an administrator, and everyday things work at once.
2. The file is not signed yet, so the browser may ask whether to keep it: choose **Keep**. Windows may then say that it protected your PC: choose **More info**, then **Run anyway**. If you would rather see what is in it first, all of the source is here, and *From source* below says how to build it yourself.
3. A small card shows a few things to try, one press each. Or say *"Hey Windfall"* and what you want. Before it can hear you, it fetches the speech model once: about 140 MB for English, 510 MB for English and Swedish, or 670 MB for English and 24 other European languages. It goes by the languages, keyboard and country you have in Windows, and you can change it in the settings.
4. For everything that takes thought, connect the AI you already have: press *Connect* on that card, or click the leaf by the clock, and choose *Claude Code…*, *ChatGPT (Codex)…*, *Gemini (Antigravity)…* or *GitHub Copilot…*. Windows fetches the program from the company that makes it, and its own sign-in opens. That is done once. One that is on the computer already is found by itself.

   It goes through the program each company has for this: Claude Code for Claude, Codex for ChatGPT, Antigravity for Gemini. Claude Code takes a paid Claude plan. Gemini, GitHub Copilot and ChatGPT have a free one, with less in it. Windfall never sees your password or your sign-in. A model on your own computer works as well: see [Assistants](#assistants).

Windfall starts with Windows and keeps itself up to date: a few times a day it looks here on GitHub for a newer version, which takes over while you are away from the computer, or right away with *Update* in the settings. Both can be switched off in the settings, where the version you have stands at the bottom. Remove it like any other program, under *Installed apps* in Windows.

**From source:** install the [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0), clone this repository and run `.\scripts\pack.ps1 -Install`.

## Use it

| You want to | Say or press |
| :--- | :--- |
| Start | *"Hey Windfall"*, or `Ctrl+Space` |
| Say it all at once | *"Hey Windfall, open Spotify"* |
| Write with your voice | Hold `Ctrl+Space`, speak, and let go: what you said is written where the cursor is, without the "um" and "uh", and without what you took back with *"scratch that"* (in English and 11 other languages). It works offline, and without any AI plan |
| Type instead of speaking | Press `Ctrl+Space` twice, write, and press `Enter`. No microphone is needed for it, and without one the line to write in comes up by itself |
| Change or understand a text | Mark it, in any program, and say *"make this shorter and friendlier"*, *"translate this to German"* or *"what does this mean?"* |
| Be shown how to do it yourself | *"show me how to change the font here"*, *"where do I turn on dark mode?"*. Ask in between when something is unclear |
| End | *"that's all"*, *"tack, det var allt"*, *"das war alles"*, *"c'est tout"* …, `Ctrl+Space` again, or say nothing for 30 seconds |
| Have it done again another day | *"save the routine as morning report"*, and from then on *"morning report"* |
| Go on working meanwhile | *"find the cheapest train to Malmö on Friday, in the background"* |
| Have something big made | *"make a presentation about the northern lights for my daughter's class"*, and then *"how is it going?"* |
| Be reminded, or have it done at a time | *"remind me in twenty minutes to take the bread out"*, *"every weekday at eight, tell me the weather and what the news is"* |
| Have it remember how you like things | *"I always mean Celsius"*, *"my sister is called Anna"*, *"always write dates like 3 September in my spreadsheets"*, and *"show me what you remember"* |
| Have what it did undone | *"undo that"*, *"undo the last job"*, *"ångra det du gjorde"*, or the *Undo* button |
| Have it talk back | *"read your answers aloud from now on"*, or in the settings: a natural voice in 31 languages, made on your computer (145 MB, fetched once) |
| Answer a question | *"yes"* or *"no"*, or click |
| Stop what it is doing | *"stop"*, the Stop button, or just use your mouse or keyboard |
| Stop everything at once | `Esc` twice. Nothing runs until you press *Resume* |
| Change the wake phrase | *"change the wake word to Hey Nova"*, *"byt väckningsord till Hej Kompis"*, or in the settings |
| Switch the microphone off | *"close Windfall"*. `Ctrl+Space` brings it back |

Drag the capsule to where you want it. It takes the keyboard only when you ask for the line to write in, and it is not in screenshots or recordings. The leaf by the clock opens the settings, and its menu ends the program. *Recent activity*, at the bottom of the settings, shows what has been done, in plain words.

**Languages:** English, Swedish, Danish, Finnish, German, Dutch, French, Spanish, Portuguese, Italian, Romanian, Polish, Czech, Slovak, Hungarian, Croatian, Slovenian, Bulgarian, Greek, Estonian, Latvian, Lithuanian, Maltese, Russian and Ukrainian. You do not choose one: just speak. If Windows says that you only use English, Windfall starts with a smaller model that hears nothing else. Whoever speaks Swedish gets one that is made for it beside the English one, which gets about half as many words wrong as the one for all 25. *Languages you speak* in the settings changes that.

**Wake phrase:** any words in any of the languages work. One with an uncommon name in it is safest: a word you use every day, such as "computer", will sometimes wake it by itself.

<details>
<summary><b>More about saved routines, reminders, undo, what it remembers, the background and big jobs</b></summary>

**Saved routines:** what Windfall has done for you once can be saved under a name and done again by saying it, without waiting for an assistant to think. Every press and every text goes to the same program and the same control as the first time, waits for them to appear, and asks before anything risky just as before. When something no longer looks as it did, your assistant takes over from there. What is saved is what was done on the screen, not commands an assistant has run by other means. The settings show your routines, and take them away again.

**Reminders, and things done later:** a reminder is shown at its time with a sound, and once more when you come back if you were not there. What you want done at a time, once or again and again, is done then as if you had just asked for it, beside your screen when that is possible, and what is to be sent or paid is still asked about. If nobody is there to say yes, Windfall does the rest, tells you what is left, and has a button for finishing it when you are back. Each time something is arranged you see what and when, with *Undo*. Windfall has to be running. If the computer was off, you are reminded when it is on again, and work is done if it is less than twelve hours late. *Coming up* in the menu of the leaf by the clock shows what is arranged, and a click on one takes it away.

**Undo:** when your assistant has moved, changed or deleted files on your desktop or in your documents, downloads, pictures, music or videos, say *"undo that"*, or *"undo the last job"* later on. Windfall says how many go back and how many new ones there are, and does it when you say yes. New files go to the recycle bin and are never deleted for good. Whatever may have been your own doing, during the work or since, is left alone, and you are told how much that is. It goes back up to five things and three days. It works fully with Claude Code, and with Gemini where Antigravity has its judge; with the other assistants, what they ask you about first can be undone, and the rest only in part. The old contents of a file over 32 MB, or of one with keys or passwords in it, are not kept, and a sent message or a payment cannot be taken back. If one of those folders has 200,000 files or more in it, or is on a disk too slow to look through in two and a half seconds, nothing in that one can be undone. When your assistant has just done something on the screen and you have not touched anything since, *"undo that"* asks it to put that back. Otherwise it is `Ctrl+Z`, as before.

**What it remembers:** tell Windfall once how you want something, or correct it when it did it another way, and it does it like that from then on, in big jobs too. You see each thing it keeps, and can take it back. It saves by itself only what you have said yourself: anything else, such as something in a mail or on a web page, needs your yes first. Card numbers are never kept, and it asks first when a password or a PIN seems to be in it. Say *"show me what you remember"* to see the list and take things away. The list stays on your computer, and goes to your assistant along with what you ask. It takes a connected assistant.

**In the background:** Windfall uses the Edge or Chrome you already have, but as a browser of its own that is not on your screen, so nothing moves there and your mouse and keyboard are yours. The capsule has a small live picture of the page. Click it to see more, and again to make it small. When Windfall asks something, it shows that part of the page with a ring around what it will press. It does not know the sites you are signed in to in your own browser. When one needs it, Windfall asks and opens the window for you to sign in, once; it never sees the password. The settings open that browser too, and sign you out of everything in it. A file it fetches for you ends up in your Downloads folder, and programs it leaves to you. It is for web pages: other programs are still used on your screen.

**Big jobs** (with Claude Code): what takes more than a few minutes, has to be made with care, or is to be kept or shown to somebody, such as a trip plan, a presentation or a small program, goes to a stronger model in the background: Opus today, unless you have chosen another one. You never have to. It finds out how those who are good at it do it, uses what is free and proven, tries what it has made, and has it judged by fresh eyes before it says that it is done. What it makes ends up in the folder *Windfall* in your own folder. Ask *"how is it going?"* whenever you like, or change your mind: *"make it shorter"*. It borrows your screen only when it has to. With *Before risky steps* it asks first, unless nobody has used the computer for two minutes; with *Only the serious ones* it does not ask. It gives the screen back as soon as you click or type. If the computer is restarted, it goes on where it was. One big job is worked on at a time: what you ask for meanwhile waits for its turn and begins by itself.

**What it uses of your plan** (with Claude Code, which tells how much is used): a big job uses a good deal, and leaves the last fifth to you. When 80 % of what your plan gives is used (or of what it gives of the model that does the job), it rests if the plan begins anew within six hours, and goes on by itself then. Otherwise it stops with something finished, tells you, and goes on if you say so. Ask *"how much of my plan is used?"* whenever you like; the settings show it too. Listening, understanding what you say, everyday things and saved routines use nothing. Of 29 everyday tasks of our own with Sonnet 5.6, half took fewer than 7,500 new tokens, and about 50,000 with those that were read again from the cache, which cost a tenth or less.

</details>

## Assistants

Anything that takes thought goes to an assistant you already have. Windfall uses the first one it finds, and you can choose another, and its model, in the settings. Windfall starts the assistant's own program and speaks to it through the open [Agent Client Protocol](https://agentclientprotocol.com). It never sees your password or your keys.

| Assistant | What has to be on the computer |
| :--- | :--- |
| Gemini, through Antigravity | The Antigravity command line (`agy`), signed in |
| GitHub Copilot | Copilot CLI (`copilot`), signed in |
| Cursor | Cursor CLI (`cursor-agent`), signed in |
| ChatGPT, through Codex | Codex CLI (`codex`), signed in |
| Claude, through Claude Code | Claude Code (`claude`), signed in |
| Gemini CLI, Goose, OpenCode, Qwen Code, Kimi, Cline, Mistral Vibe | Their command line, set up |

<details>
<summary>What Windfall fetches for Codex and Claude Code</summary>

Codex and Claude Code are spoken to through small open source adapters that run on Node.js. Windfall keeps the one you use in its own folder (about 80 MB for Claude Code and 500 MB for Codex, which brings a copy of its program along), and fetches Node.js as well when you have none (41 MB). What is in that folder goes away when you remove Windfall. Where an adapter cannot be kept there, it runs from npm's own cache instead.

</details>

Claude, ChatGPT and Gemini have been tried with real requests, through Claude Code, Codex and Antigravity. The others follow the same protocol but have not been tried yet; please [tell us](https://github.com/linkoinsight/windfall/issues) how they do.

**Quick and thorough.** Small things are done with little thought and at once, bigger ones with more of it; Claude Code, for example, uses Sonnet for the first and Opus for the second. Say *"use quick mode"*, *"thorough"* or *"automatic"* to choose yourself.

**Talk while it works.** Ask *"how is it going?"* or say *"make it four instead"*, and Claude Code answers or changes what it does without beginning again. The other assistants cannot be told anything in the middle of their work yet, and take what you say as something new to do instead.

**Your mail and calendar, without opening them.** What you have connected in Claude, such as Gmail and Google Calendar, Windfall can use too, with Claude Code: *"when is my next meeting?"*, *"what did Anna write about Friday?"*. It reads by itself, and shows you what it is about to send or change before it does. Nothing to set up, and what you disconnect in Claude is gone here too. Big jobs in the background do without it.

**Claude Code comes as it is,** without the hooks, plugins and notes you have set up for writing code: they would take seconds of every answer. Your sign-in is the same.

**A model on your own computer:** install Goose or OpenCode and choose a local model there.

<details>
<summary>Another assistant, not in the list</summary>

Anything that speaks the protocol works. Put how to start it in `%LOCALAPPDATA%\Windfall\config.json`:

```json
{ "assistantCommand": "my-assistant --acp" }
```

</details>

What goes to the assistant: what you said or typed, the date and time, the name of the window in front and its controls, the names of the other windows, the text you have selected, the text in the field you are writing in, where your own folders are, what Windfall has read about the computer itself (what it is, space on the disks, protection, sound, battery, which programs use the most of it, start with Windows or were installed lately, how it is connected, whether the microphone or the camera is in use, and how many other devices and lately opened documents there are, without their names), what you have asked Windfall to remember, what the two of you said earlier the same day, how a big job is going, what you have arranged for later when its time comes, the names of your saved routines, and the steps that are left when one of those gets stuck. When the question is about how something looks, or the window has few controls to read, a picture of it too. When it works in the background, the words of the pages it opens there, and a picture of one when the assistant asks for it. The names of those devices and documents, all the programs you have, and which of them have used the microphone and camera, when a question needs that. What it finds in your mail, or in something else you have connected in Claude, when it looks there. Passwords are left out, and so is everything in password managers, BankID, online banks and private browsing, the name of the window included.

### Use Windfall from other apps

The other way round works too: an app with an assistant of its own can see and use your computer through Windfall, with the same questions first. Open the settings, then **More settings**, **Use Windfall from other apps**, and switch on the ones you want: Antigravity, Claude, Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot and VS Code. Only those on your computer are shown, and none is on unless you switch it on.

Any other app that can use [MCP](https://modelcontextprotocol.io) servers works as well: choose **Copy setup** there and paste it into the app's settings.

## What it checks

- **The control it was shown is the control it presses.** If the control is gone, says something else, or a name fits more than one, nothing is pressed and the assistant is told why.
- **It asks before it sends, pays, deletes, installs or runs something.** Buttons are judged in the same 25 languages and Norwegian, and a plain *OK* or *Yes* by the question next to it. You can choose to be asked only about the serious ones, or to have Windfall do nothing and just tell.
- **A yes is a click or a word.** Say *"yes"* or *"no"* in English or a language your Windows is set to. To pay, delete, run a command or let somebody in to an account takes a click, or a yes with the number beside the question, such as *"yes, 47"*. It is new each time, so a film or somebody in a call cannot say it for you. The question never takes the keyboard, so what you type in another program cannot answer it. It closes as a no on `Esc` or after a minute, and nothing else runs while it is open.
- **Anything the assistant wants to do by other means**, such as running a command or changing a file, is judged first. Claude Code has a judge of its own for that, which lets through what is harmless and belongs to what you asked for; what it doubts, you are asked about. So has Antigravity, with an account of your own and an up-to-date Windows 11: it lets through what is harmless or can be taken back, and you are asked about the rest. What you have allowed in Antigravity itself holds here too. Where it has no judge, it asks each time. Codex, Gemini CLI, Goose, OpenCode and Qwen Code are set to ask, also when you have told them to go on by themselves in your other work; the others follow their own settings. Reading and searching are not asked about.
- **Password fields and private windows are closed to it** in every mode. In the background it leaves card numbers and one-time codes to you as well.
- **It says what it saw.** Typed text and tick boxes are read back, and after a click the window is watched for a change. The assistant is told whether the result was seen.
- **Your clipboard comes back** after a paste, with pictures, files and formatting.

Known limits: a button with no name and no telling id cannot be judged by its words; programs that draw their own controls without describing them to Windows are seen only as pictures; a window that is always moving, such as a playing video, is reported as not checked; windows that run as administrator cannot be controlled; it has not been tried on a PC with an Arm processor.

## How well it does

[Windows Agent Arena](https://arxiv.org/abs/2409.08264) is Microsoft's test of programs that use a computer: 154 tasks in File Explorer, Settings, LibreOffice, VS Code, Chrome, Edge, VLC and others, marked by a program that looks at what came of them. Windfall 0.13 did **118 of the 154 (77 %)** by Microsoft's own marking, half of them in under 43 seconds, in one round in December 2026 with Claude Sonnet 5.6 thinking. In Microsoft's paper from 2024 people did 74.5 % of them, and the agent it was written about 19.5 %. Windfall 0.8 did 105.

It asked before risky steps as it does for you, 48 times in 23 of the tasks, and the test machine answered yes. 0.10 did 117 and asked 132 times. The round was run with a build from the day before the release, and one task was run again, since the test's own program closed while it was being marked. Two rounds with the same version can differ by about four tasks, and seven count as done also when nobody does anything.

Of 30 everyday tasks of our own, seven of which check that it does not do what it must not, Windfall 0.10 did 28, typically in a little over half a minute each. The two it missed were drawings in Paint; run twice more, both went well each time.

What it still gets wrong is most often long work in spreadsheets, and settings that lie deep in a program's menus. No task and no program from these tests is written into Windfall: what helps it there has to help everywhere.

## How it is built

```text
src/Windfall.Core/     Safety rules, languages, everyday commands, and the connection to the assistants and other apps
src/Windfall.Native/   Reading and pressing controls through Windows UI Automation, the keyboard and the clipboard, and the browser in the background
src/Windfall.Audio/    Microphone, speech recognition (Parakeet, KB-Whisper and Silero VAD through sherpa-onnx), wake phrase
src/Windfall.Daemon/   The program itself: capsule, pointer, guide and settings
src/Windfall.Mcp/      The tools an assistant can use, as an MCP server
plugin/                The plugin for Google Antigravity
scripts/pack.ps1       Makes the installer
tests/                 dotnet test Windfall.sln -c Release
```

## License

[MIT](./LICENSE). What others have made and Windfall uses is listed in [THIRD-PARTY-NOTICES.md](./THIRD-PARTY-NOTICES.md).

[![Listed on opensourcealternatives.to](https://www.opensourcealternatives.to/badge-osa.svg)](https://www.opensourcealternatives.to)
