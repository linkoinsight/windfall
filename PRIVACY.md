# Privacy

Windfall has no server and no account, and it sends nothing to the people who make it. They cannot see that you use it.

**Your voice stays on the computer.** Speech is turned into text there. Sound is not saved.

**What you ask for, in speech or in writing, goes to the assistant you chose**, such as Claude or ChatGPT, through your own sign-in and under your own agreement with that company. To do what you asked, the assistant gets your words and what it needs to see for it: the names of windows and buttons, text from the programs and pages it works in, and now and then a picture of the screen. When it shows you how something is done, it sees the window you are in again after each step. Simple things, such as opening a program or pausing the music, are done without it. Windfall never reads password fields or private browser windows. Whether the assistant keeps the conversation is up to its own settings.

**Mail and calendar** are only used if you have connected them in Claude yourself. Windfall asks Claude for them. If you have asked to be told about them at a certain time and are not there, the answer waits on your computer until you have seen it.

**What is kept on your computer**, in a folder of Windfall's own: your settings, what you have asked it to remember, your reminders and routines, a list of what it did and how long that took, what the latest big job was about and what came of it, the sign-ins in its own browser, and the files for speech. So that you can undo what your assistant did, there are also copies of files as they were before it changed them, or could have, with what you had asked for: of the last five things at most, for no longer than three days, and no more than about 2 GB. They never leave the computer. Not copied are files over 32 MB, encrypted ones, those that are only in the cloud, and the usual files for keys and passwords, such as `.pem`, `.kdbx`, `.env` and all in `.ssh`. If you let another app use Windfall, there is also a copy of that app's settings from before. **Recent activity** in the settings shows what it did, and *Clear* there takes the list away, also the times and the copies for undoing. What a big job makes, such as a film or a report, is put in the folder *Windfall* among your own files.

**What it downloads:** new versions, from GitHub, or only through the Microsoft Store if you have it from there; files for speech, from GitHub and Hugging Face; the small program that connects it to your assistant, from npm and nodejs.org; and an assistant from its maker, if you choose *Connect* and do not have it. They see what any website sees when something is downloaded, such as your internet address.

**When you remove Windfall:**

- What a big job has made stays. It is yours. So does an assistant that was installed for you.
- Installed from GitHub: the list, the browser's sign-ins, the files for speech, the copies for undoing and the copies of other apps' settings go. Your settings, reminders, routines, what it remembers and what the latest big job was about stay in `%LOCALAPPDATA%\Windfall` in case you come back, and you can delete that folder.
- Installed from the Microsoft Store: all of Windfall's own folder goes. Windows does not tell Windfall that it is being removed, so if you have let another app use it, switch that off first.

Questions, or something it should not have said or done: [github.com/linkoinsight/windfall/issues](https://github.com/linkoinsight/windfall/issues), which is also under **Report a problem** in the settings. The program is open source, so all of this can be checked.
