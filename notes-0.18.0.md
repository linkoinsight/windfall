# Windfall 0.18.0

**Already on 0.17? You don't need to do anything.** It fetches this version by itself and puts it in place while you are away from the computer. Your settings, what it remembers, your routines and your reminders come along. If you'd rather not wait, press *Update* in the settings.

**New to Windfall?** Download [Windfall-Setup.exe](https://github.com/linkoinsight/windfall/releases/download/v0.18.0/Windfall-Setup.exe) (10.0 MB) and open it. If the browser asks, choose **Keep**. The file isn't signed yet, so Windows may stop it. Then choose **More info** and **Run anyway**. If Smart App Control is on, Windows may block it, and then there's no way to let a single app through.

Windfall has been rewritten from scratch. You talk to it the same way as before.

## What is new

- **It is quicker.** The AI writes down several steps at once, and each is done as soon as it is written, without a new question to the AI in between. On the screen it waits until a window is ready, and not for a fixed time. I gave the same 60 requests to 0.18, 0.17 and DeskDive 0.5.2. All three did 58 of them right, and 0.18 was about twice as fast as either of the others. Against the DeskDive that came out today it got 59 right to DeskDive's 60, 1.8 times as fast. [How it was measured](https://github.com/linkoinsight/windfall/blob/v0.18.0/docs/MEASURED.md).
- **It learns.** When a short request has gone well, Windfall can remember how it did it. Next time, your AI checks it once more. After that it runs on your PC straight away, without the AI. You see what it has learned in the settings and can take it away.
- **It is smaller.** The download is 10.0 MB, where 0.17 was 94. What it needs to hear you is smaller too: 36 MB for English (140 before), 78 MB for Swedish and English (510 before).
- **You can now answer the serious questions by voice.** A question about paying or deleting for good shows a number that changes every time. Say *"yes, 47"* and it goes on. Before, you had to click.
- **You can sign in with ChatGPT directly**, in your browser. No other program has to be fetched for it.
- **"Undo that" works with every assistant**, not only with Claude Code and Gemini. It can restore files, registry settings, and text typed into a field while that window is still open.
- **Big jobs work with every assistant**, two at a time, on a desktop of their own that you never see. Before, it was one at a time and only with Claude Code.
- **It reads and writes documents directly.** Excel, Word, PowerPoint, PDF, OpenDocument, emails and more are read without being opened on the screen, and tables are written as Excel or CSV files.
- **It understands Norwegian** when you speak, as the 26th language.
- **More apps can use your computer through it:** Windsurf, Devin, Zed, Kiro and LM Studio, in addition to the ones 0.17 supported.
- **Updates are now signed with Windfall's own key**, and Windfall checks it before installing one. This isn't the signature Windows looks for. That one is still missing.

## What is gone

- **Everyday commands without an AI.** Opening a program, closing a tab or turning the volume down now goes to your assistant, until Windfall has learned it or you have saved it.
- **Two settings you could change by voice.** The wake phrase is changed in the settings. To stop it listening for the wake phrase, right-click the leaf next to the clock and take away the tick at *Wake when I say ...*. The microphone is then only open when you have pressed `Ctrl+Space`.
- **Mail and calendar from Claude in ordinary requests.** What you have connected in Claude is used in big jobs only.
- **Sending your PC's details with every request.** The assistant now asks for them when it needs them, so the setting for it is gone too. If you had switched it off in 0.17, it stays off: the assistant is told no when it asks.
- **Telling the assistant something while it works.** What you say then reaches it after the step it is on, and not in the middle of it.
- **The small live picture** of the page it works on in the background.
- **Seven of the 31 languages for reading aloud.** There are 24 now. For the rest, it uses a built-in Windows voice, if one is installed.

## What happens to what you have

- **Settings, memory, routines, reminders and jobs** carry over, except for what stands under *What is gone*.
- **Routines** keep working. A step that was recorded as a spot on the screen, and not as a named button, is now handed to your assistant.
- **The languages you speak** follow along: English stays English, Swedish stays Swedish and English, and everything else becomes the languages you have in Windows. You can change it in the settings.
- **The new files for speech** are fetched once, after the update. Until they are there you can type. On a connection you pay for by the megabyte they wait until you press Ctrl+Space. The old ones, up to 1.2 GB, are taken away.
- **What 0.17 did to your files** can still be undone, for as long as it could before.
- **Your assistant** stays the one you chose, and its sign-in is its own: you do not have to sign in again. If you never chose one and have several, 0.18 may take another than 0.17 did. You can see which in the settings, under *AI assistant*.
- **Apps that you let use Windfall** go on doing so.
- **You want 0.17 back?** Remove Windfall under *Installed apps*, without pressing *Remove those too*, and install [0.17.0](https://github.com/linkoinsight/windfall/releases/tag/v0.17.0). Then open its settings, choose another language under *Languages you speak* and after that the one you want. (0.18 writes that setting in a way 0.17 can't read, and until you have done this it uses none of your settings.) Switch off its updates there too, or it changes to this version again, and start it anew.

## The older code

Up to 0.17 Windfall was written in C#. That code is still here, under the tag [v0.17.0](https://github.com/linkoinsight/windfall/tree/v0.17.0). The new code is published as a single commit. Its working history contained personal file paths. This download was built on my computer, and its SHA-256 is on this page. The next version will be built by GitHub from this code, so that anyone can check that the file matches it. You can also [build your own](https://github.com/linkoinsight/windfall/blob/v0.18.0/README.md#build-it-yourself). [docs/ARCHITECTURE.md](https://github.com/linkoinsight/windfall/blob/v0.18.0/docs/ARCHITECTURE.md) explains how it is built.

Something that worked before and doesn't now? [Tell me](https://github.com/linkoinsight/windfall/issues).
