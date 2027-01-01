# Privacy

Windfall has no server and no account, and it sends nothing to the people who make it. They cannot see who uses it or for what.

**Your voice stays on the computer.** Speech is turned into text there. Sound is not saved.

**What you ask for goes to the assistant you chose**, such as Claude or ChatGPT, whether you said it or wrote it. It goes through your own sign-in and under your own agreement with that company. With your words go:

- the date, the time and the language Windows is in
- what the window in front holds, and a picture of it when it tells little about itself in words
- up to twenty open windows by name, and the text you have marked
- what you have asked Windfall to remember
- when a new conversation begins, up to six of the last things you said and what came of them. What holds a password is left out where Windfall recognises it
- the big jobs of the last day: what they are called, in which folder they work and what they did last, and the beginning of the answer when one has ended
- the steps Windfall has learned for the same request, when the assistant is to check them

While it works, the assistant gets what the work needs: text from programs, pages and files it reads, what a command answered, what is on the clipboard, and pictures of the screen when it asks for them.

**Whether the assistant keeps the conversation** is up to its own settings. On your computer, Windfall tells Claude Code and Codex not to keep the ordinary ones. In big jobs they do keep it, among their own files, so that the job can go on after a restart. The other assistants' programs keep what they keep by their own rules.

**What Windfall knows about the computer** goes along only when your assistant asks for it to answer you: what computer and Windows it is, the disks, memory and battery, the programs that run, the network and its addresses, the sound, and your user name and the computer's name.

**In big jobs, your own skills are told of too.** If you have put in skills for AI programs yourself (the `SKILL.md` files under `.claude`, `.agents`, `.codex`, `.gemini` and `.copilot` in your own folder), their names, short descriptions and paths go to the assistant that does the job, so that it can read one that fits. That is so also when a skill was put in for another company's assistant. A path can show the name of your Windows account. Skills that are marked as only for you to start are left out. With Claude, your own notes for it in `CLAUDE.md` go along as well. None of this happens in ordinary requests, but for one case: if you use Claude with a key or through your company, and not with a sign-in of your own, Claude Code has to read its settings each time, and `CLAUDE.md` comes with them.

**Mail and calendar** are only used if you have connected them in Claude yourself, and only in big jobs.

**Pages and other people** get what you ask Windfall to write or send to them. When it reads a page without a browser, the site is told that it is Windfall, and which version. In the browser it works in unseen, it looks to a site like Edge or Chrome. In big jobs the assistant can search the web by itself.

**What Windfall does not look at:** password fields and fields for codes and card numbers, password managers such as 1Password, Bitwarden and KeePass, BankID, online banks, and private windows in Edge and Chrome. That holds in every mode. It knows a bank by its name or address and a private window by what the browser calls it. A small bank that it has never heard of can look like any other page to it. You can add programs and words in titles yourself, in the lists `privacyExcludeProcesses` and `privacyExcludeTitlePatterns` in `config.json`. Before it reads a file where keys or passwords are kept, such as those in `.ssh`, it asks you.

**Signing in with ChatGPT** is done in your own browser, with OpenAI. Windfall never sees your password. What you ask then goes straight from your computer to OpenAI, with the request not to store it. The key that OpenAI gives is kept in the file `chatgpt.key`, locked by Windows so that only your account on this computer can open it. When you sign out in Windfall, the key is thrown away and OpenAI is asked to make it worthless. Your e-mail address and your number at OpenAI stay in that file, locked as before, with two numbers that this computer is known by there: one that OpenAI gave it and one that Windfall made up. So you do not have to begin anew when you sign in again. The other assistants keep their own sign-in, and Windfall does not read it.

**Other apps** can use your computer through Windfall if you switch them on in the settings, or say yes when one asks. Such an app can then see your screen and what Windfall remembers, and what it sees goes to its own AI. You are asked before risky steps, also when you have named the thing yourself in that app, and what is private stays closed.

**What is kept on your computer**, in a folder of Windfall's own:

- your settings, reminders and routines, what you have asked it to remember, and the short requests it has learned
- a list of what you asked for, what was done and what was answered, and the same for the latest big jobs. Passwords are left out where Windfall recognises them
- what its own browser keeps, such as sign-ins
- the files for speech
- a short technical log. What you said and what was on the screen are not in it, but the name of a file can be, when it could not be put back
- copies of files as they were before they were changed, so that you can undo: for no longer than three days, and no more than about 2 GB unless the last request alone needed more. Any file that was changed can be among them, also one with passwords in it. They never leave the computer
- a copy of another app's settings from before, if you let that app use Windfall

**History** in the settings shows what was done. *Clear* there takes the list away, though what can still be undone stays until its three days are over, together with what you had asked for. What a big job makes, such as a film or a report, is put in the folder *Windfall* among your own files.

**What it downloads:**

- Files for hearing you, from Hugging Face, and for Maltese also from GitHub. They begin to come as soon as the page for installing is open, for the languages that are ticked there. If you close the page without installing, they are taken away again. On a connection that you pay for by the megabyte, nothing is fetched until you press *Install*.
- When you have answers read aloud, files for that from Hugging Face and one from the Python Package Index (`files.pythonhosted.org`). If a file for speech cannot be had where it belongs, it comes from GitHub.
- New versions, from GitHub. It looks for them every six hours, and you can switch that off in the settings. On a connection that you pay for by the megabyte, new versions are not fetched, and after an update the files for hearing you wait until you press Ctrl+Space or start Windfall yourself.
- An assistant from its maker, through Windows' own package manager, if you choose *Connect* and do not have it.

They see what any website sees when something is downloaded, such as your internet address, and that it is Windfall that asks. GitHub counts how often the files are fetched and shows me the number, but not by whom. Before anything of it is used, every file for speech is checked against a sum that stands in Windfall, and every new version against my signature.

**When you remove Windfall:**

- What a big job has made stays. It is yours. So does an assistant that was fetched for you, with what it has kept itself.
- Installed from GitHub: the list of what was done, what the browser kept, the files for speech, the log, the copies for undoing, the copies of other apps' settings and the key for ChatGPT go, and Windfall takes itself out of the settings of other apps. Your settings, reminders, routines, what it has learned, what it remembers and what the latest big jobs were about stay in `%LOCALAPPDATA%\Windfall` in case you come back. Press *Remove those too*, and they go as well.
- Installed from the Microsoft Store: all of Windfall's own folder goes. Windows does not tell Windfall that it is being removed, so if you have let another app use it, switch that off first.

Questions, or something it should not have said or done: [github.com/linkoinsight/windfall/issues](https://github.com/linkoinsight/windfall/issues), which is also under **Report a problem** in the settings. The program is open source, so all of this can be checked.
