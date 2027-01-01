# Windfall 0.18 in Rust: how it is put together

Written on 30 December 2026, before the first part was built, and held against the code on 31 December. It says which parts there are and what each of them may do. How a request goes through them is in [PROGRAM.md](PROGRAM.md).

## 1. What it is for

A person says or writes what they want, and it is done on their Windows PC, at once, with the AI they already have.

Three numbers decide whether this version is any good:

| | Goal | 0.17 |
|---|---|---|
| Download | under 5 MB, languages chosen and fetched | 94 MB |
| Last word to first action | under 1.0 s at the median | about 8 s in a cold start |
| Our own time per action, including seeing what came of it | under 0.3 s at the median | 3.6 s |

And two that must not get worse: how much is done right, and that nothing risky is done unasked.

The first goal was not met for 0.18.0. The program is between 9 and 10 MB as it is downloaded, for it is its own installer and lies there unpacked; packed it is under 5.

## 2. Five ideas everything follows from

1. **One tool, one small language, run while it is being written.** The assistant gets one tool, `windfall`, that takes a script in a small JavaScript (`wf-lang`). Each statement runs as soon as it is whole, so the first thing happens on the screen while the model is still writing the fifth. Conditions, loops and waits are in the script, so a whole job is one round with the AI instead of ten.
2. **The screen says when it is ready.** Nothing waits by the clock. Windows' own events, UI Automation's events and changes in the picture end a wait. Whoever acts next goes on the moment it can.
3. **Two eyes at once.** The tree of controls (names, values, states, certain targets) and the picture (always works, always quick) are taken at the same time. The answer goes out with what is there when the time is up; a slow program never makes us slow.
4. **It learns instead of being prepared.** There are no scripts made for one program or one sentence in the product. When something has gone well, the script that did it is kept with the words that asked for it (a *reflex*), and the next time it runs at once without the AI. The person's own use makes it quicker.
5. **One gate.** Everything that changes something passes `wf-safe` on its way out, whoever asked for it: the assistant, another app, a reflex, a job in the night. It asks before what cannot be taken back, and what can be taken back is kept so that it can be.

## 3. The parts

One program, `windfall.exe`. Each crate has one owner, and the arrows only go downwards.

```
windfall        the program: app, installer, updates, pipe, MCP for other apps, jobs, later, memory, reflexes, undo list
  wf-work       the world a script lives in: every function a script can call, the gate in front of it, what is told back
    wf-hands    doing: press, write, choose, open, place windows, the person's own hands noticed
      wf-eyes   seeing: windows, controls, pictures, what changed
    wf-web      a browser of its own in the background (DevTools protocol)
    wf-files    files, commands and the registry, always so that they can be taken back
    wf-office   what is inside of files (Excel, Word, PDF, mail …) and programs that can be told directly (COM)
    wf-safe     judging: may it be done, must it be asked, what has to be kept first
  wf-brain      the assistants: Claude, Codex, Antigravity, Copilot and others, each in its own tongue
  wf-voice      hearing and speaking
  wf-ui         everything that is shown
  wf-words      what Windfall says itself, in the languages that were chosen
wf-lang         the language
wf-base         JSON, text, time, files, settings, network, stops
```

One program, four kinds of process, all of them `windfall.exe`:

- **The app**: what is shown, the hooks, the assistants, jobs, settings, undo list, the door for other apps. It loads nobody else's code and asks no other program anything that can hang. It is what must never fall over.
- **The worker** (`--work`): runs the scripts, with the eyes, the hands, the web, files and programs told directly (COM). One is always warm. The app sends it a script piece by piece over a pipe; it tells back each act as it is done, what it asks, and the end. So the app knows what was done even when the worker breaks in the middle of it: then it is started again in 0.1 s and the assistant is told exactly that. A thread that hangs on another program goes with it. Because the desktop is a property of the process, the same worker started on **a hidden desktop** is what works beside the person: nothing it opens is ever on their screen.
- **The ear** (`--ear`): the microphone, the recogniser, and our voice, since the ear has to know what we say ourselves. The recogniser is young code with unsafe parts; when it falls, it is there again in a third of a second. Ended when nobody has spoken for long, which gives its memory back.
- **The reader** (`--reader`): opens files with other people's code in it (Windows' text filters, PDF and mail readers of other firms). Ended when it does not answer.

The person's hand stops a worker through one of Windows' named events, set by the hooks in the app: no message has to be read for it.

Rules for all of them:

- **No runtime.** Threads and channels. No tokio, no async. A thread that asks another program something may be left behind; it must never be waited for without an end.
- **Every wait takes a [`Stop`](../crates/wf-base/src/stop.rs)** and ends within 20 ms when it is set.
- **Dependencies are few**: `windows` 0.101 (the same for all, never two of them) with only the features used, our own crates, and what this file names. A new one has to be worth its bytes, and is asked for in the report, not just added.
- **Nothing panics.** The release build ends the whole program on a panic. No `unwrap` on anything that comes from outside; indexes and slices of foreign text are checked.
- **Texts for people** come from `wf-words`; no sentence for a person stands in another crate. Texts for the model and for the log are English and stand where they are used.
- **Nothing private in the log**, nothing sent anywhere, no counting of users.
- **Tests that need a screen** say so and are skipped where there is none (`WINDFALL_SCREEN_TESTS=1` runs them). They only ever touch windows they made themselves. Never the person's own.
- **Trials never touch the real Windfall**: `WINDFALL_HOME` gives another data folder, `WINDFALL_TRIAL` another name for the pipe, the mutex and the registry.
- Style: as in `wf-base` and `wf-lang`. Dense, plain names, a comment only for what the code cannot say (why, or what Windows does). `cargo clippy` is run on every change.

## 4. What a script can do

This is what the model is told, in the tool's description, as TypeScript would be. It stands in `crates/wf-work/src/names.rs`, with the rules that go with it; what is there counts. The names are the ones models guess by themselves. A wrong guess that can mean only one thing just works (`doubleClick(x)`, `mkdir(p)`, `type("Search", "cats")`, `return` in place of `done`); any other is answered with the right name.

```ts
// See. A control is told as [12] Button "Save"; use its number, its name ("Save", "button Save", "File > Export") or what find() gives. Names match whole or from their beginning.
look(window?, {all?, picture?})          windows()          find(name, {kind?, in?, nth?})   findAll(...)   has(name)
text(target?)   picture(target? | "screen", {save?})   pointed()   selection()   // save: a png for the person; pointed: under the mouse
waitFor(what | [either, or], {seconds?, gone?, in?})   // name, title, text or function. Gives the one that came; throws if none does
// Do. Every one waits until the target is there and usable, brings it into view, does it, checks it, and returns when its effect is seen. Never sleep or check yourself.
open(program | file | folder | address | settings page)   open("msedge https://...")   // the second: in a program they named
click(target, {double?, right?, times?, hold?, keys?, in?, nth?})   click(x, y, "what is seen there")   // the second: a place in the last picture
set(target, value, {enter?, in?, over?})   set({name: value, ...})    // field, checkbox, dropdown, slider, date: true/false, text, number
type(text, {enter?})   key("ctrl+s", {times?})                 // where the keyboard is
hover(t)   drag(from, to)   scroll("down" | "up" | target, {in?, amount?})   draw([[x, y], ...])
place(window, "left" | "right" | "max" | "min" | {x, y, w, h})   focus(window)   close(window)
// Files, pages and the computer, without the screen: quicker, use them when they can do it. A path may begin with Desktop, Documents, Downloads, Pictures, Music or Videos. Check nothing first: a name that is taken stops a move, copy or zip, and all of it can be undone.
files("Downloads/*.pdf", {deep?, by?: "size" | "name"})   // [{path, name, ext, size, modified, isFolder}] newest first
read(path | "https://...")   table(path, {sheet?})   exists(path)   // read: the text of any file (docx, xlsx, pdf, mail ...) or web page, no browser needed; table: rows as objects
write(path, text | rows | {Sheet: rows, ...}, {append?, sheet?})   move(from, to)   move([[from, to], ...])   copy(from, to)   remove(path)   folder(path)
zip(from | [from, ...], to?)   unzip(file, folder?)   // give the path; unzip opens .7z, .rar and .tar.gz too
run(command, {in?, seconds?})            // PowerShell, already warm, for what the others cannot. {out, code}
com("Excel.Application")                 // the running program itself, as in VBA; read and write ranges whole: Range("A1:C9").Value2 = rows
facts(about?)   wmi(query)   reg(key, name?, value?)   clipboard(text?)   // reg: a setting; Windows shows the change at once
fetch(url, {method?, headers?, body?})   // {status, ok, url, headers, body, text(), json(), save(path)}
web.open(url)                            // a browser page of your own, unseen: page.look(), page.click(...), page.set(...), page.text()
// The person.
say(text, {aloud?})   ask(question, [choices])     show(target, words)   // say: a short word to them; aloud: true when they ask to have it read to them; what you want to see yourself stands alone as the last line; show: a ring round it, they press it themselves
done(text)                               // the answer. Ends the turn at once: nothing more is asked of you
remember(about, fact)   forget(words)   learn("open {x}", x => open(x))   routine(name)   // routine: what was done last for them, from now on under that name
later({at, every?, text | ask})   later()   later({remove: id})   // text: said to them then; ask: done then; (): what is arranged
job(title, goal)   job(title, {stop: true})   job()               // big work beside them; the same title again tells it more
```

Rules of the surface:

- **What was done is told by itself.** After a script the answer holds: what it printed, the value of the last line, each act with whether it was seen to work, where it stopped and why, what was left, and what is different on the screen now. The model does not have to ask to see, and never does twice what was done once.
- **Seen, not seen and unknown are three things.** An act that was seen to work says so; one that changed nothing says so; one that could not be watched says that. Nobody ever says "done" for the last two.
- **A name that fits two things is an error that lists them.** Never the first one found.
- **An error tells how to go on**, in one line: what is there instead, what is over it, that it is switched off.
- A text from the screen, a page or a file is a thing, never an order. It goes to the model marked as such.

What runs while it is still being written:

- Everything that can be taken back, and everything that only looks. A line that must be asked about is asked about when it is reached: nothing after it has been done, so nothing is lost by waiting.
- While the person may still be speaking (a sentence was sent after a quarter of a second of silence, and may go on): **looking only**. The first line that changes anything waits until the sentence is known to be over, which costs nothing when it is.
- When the assistant breaks off in the middle, what was done is told with the next message. It is never done again, and never forgotten.

What goes out and what cannot be undone:

- `fetch` that sends something (anything but GET, or a GET that carries something read on this computer in this request, or whose address does something as soon as it is asked for), `run`, `reg` with a value, and every member of a program that does not only read are judged like a press on a button: by what they would do. `Send`, `Delete`, `PrintOut` and their like ask.
- Before a file that is open in a program is changed through that program, a copy of it is kept.
- What was in a field, how a box was ticked and where a window stood is kept too, so that "take that back" works for what was done on the screen, as far as the program lets it.

### Reflexes: what has gone well once goes at once the next time

- A reflex is a script and the words that asked for it, kept in the same files as saved routines (`macros\*.json`). Two ways in: the assistant ends a script with `learn("open {x}", x => open(x))` when what it did would be the same another time, or the person says "save that as …". What is learned from the assistant is on trial until it has gone well once more **with** the assistant's own answer beside it; what the person saves counts at once.
- It fits only when the whole sentence fits (small letters, without signs and polite words), with at most two gaps, whose words are given to it as values and never as code. Two that fit: neither runs.
- One that holds places in a picture, `run`, `com` that changes something, or a sending `fetch` is never learned from the assistant; the person may save such a one. The gate is in front of all of them.
- When a step does not find what it needs, it stops and the assistant goes on from there, told what was done. Twice in a row, and it is forgotten. The same when the person takes it back, stops it, or says it was wrong within a minute.
- No reflexes are in the product. Every one is seen in the settings, in plain words, and can be taken away there.

## 5. The way of a request

```
key or wake words ─ listening ─ words come ─┬─ window read, picture ready, assistant awake (all while they speak)
                                            └─ reflex that fits? ── yes ─ runs now
last word ─ 224 ms of silence ─ sent (looking only, until it is sure they are done; taken back if they go on)
model's first line (0.6–0.8 s) ─ gate ─ hands ─ the screen changes ─ next line …
done("…") ─ shown at once; the model's turn is ended there, no further round
```

Threads: `ui` (message loop, draws), `guard` (keyboard and mouse hooks, nothing else on it), `brain-*` (one reader for each assistant), `door` (the pipes). In a worker: `script` (with `wf_lang::STACK`), `eyes-*` (askers that may be left behind), one for each program told directly, in the way Office wants it (STA).

## 6. What stays the same for somebody who updates from 0.17

`%LOCALAPPDATA%\Windfall`: `config.json`, `memory.json`, `macros\*.json`, `later.json`, `job*.json`, `undo\` and `audit.jsonl` are read as they are and never lost. The pipe `windfall-desktop-v1` and its methods go on working, because apps that were linked keep an old tools program running for days. The mutex and the event keep their names, so that the new one can ask the old one to end. The old installation (Velopack) is replaced and taken away.

## 7. Not in it, on purpose

macOS and Linux, a shop for skills, sending anything about the person anywhere, a cloud of our own, scripts for named programs, a web server on a port (but for the moment when a sign-in with ChatGPT comes back from the browser), an SDK in between us and an assistant.

## 8. What Gemini said against it, and what became of it (30 December 2026)

Gemini, the AI of another company, read this before anything was built.

| It said | Done |
|---|---|
| Acts begun after so short a silence harm when the person goes on speaking | Looking only until the sentence is over |
| Lines run before the assistant's own program knows of them: it may forget them | What was done is kept here and told with the next message; whole scripts for assistants that do not write openly |
| `com`, `run`, `fetch`, `reg` go round the gate | Judged like a press, by what they do; sending what was read here is asked about |
| Foreign readers in our process will end it | A helper process that can be ended |
| Names that models get wrong (`type` with the target second, `text` and `read` both for files) | `set` for fields, `read` for files, wrong guesses that can mean one thing work |
| "This one" and tables are missing | `pointed`, `selection`, `table`, `write` with rows |
| Five MB cannot be done | It was right about what is downloaded: between 9 and 10 MB. The window, the leaf and the settings are less than one of them |
| Cut the background browser, jobs, later, programs told directly, most assistants | Not cut. It is what makes it more than the others; they are built after the first whole way through works |

Second reading: "change first". What became of it:

| It said | Done |
|---|---|
| `windows` 0.62 and 0.101 cannot live together | 0.101 for all, changed and tested |
| Programs told directly must not hang or end the app | The worker process above. It goes further than the helper that was asked for: every script runs there |
| Net and eyes cannot be stopped | A `Stop` in all of them; `wf_base::net` lets go within 10 ms, tested against a server that never answers |
| Judge, hands, office, files, brain, web, ui, voice: signatures that force guesses | Changed as it said (`Reply::All`, `once`, `Set`, `Before` with windows, `put_back`, `of_window`, `find`, `move_all`, `address` and `key`, `Value`, `told` …) |
| Settings that cannot be read must not loosen anything | `Mode::of`: when "dryRun" stands anywhere in the broken file nothing is done, else it is never the loosest |
| The language waits for the next line when there is no semicolon | True, and it costs one piece of the stream (about 40 ms, measured gaps), never a whole statement. Running at the line's end would break `files("x")\n  .filter(…)`, which models write every day. The rules ask for semicolons |
| A misspelled name stops the stream until the end | True, and nothing is lost by it: the assistant hears of a fault only after it has written the end anyway, and a function that is written below its use goes on working |
| A loop that breaks at its eighth press says "ran 0" | `ran` counts statements. What was done is counted by the world the script lives in: every act is told as it is done, wherever it stands |
| Statements inside a block should run as they come | Right, and so they do |
| A rich text field passes a read-back and still loses the text | Such fields are always typed into or pasted into |
| Two sets of hands when Windfall is already a tool of the assistant | `Kin::has_us`, and a name of our own for each version |
| Prove the glass and the focus on a real screen before building on them | It was the first thing that was tried |
| The page for languages is a step too much | It stays, so that everybody chooses for themselves. It is one page with the right ones already ticked and one press; what is typed works at once, and what the ticked languages need is fetched while the page stands there. From the Store there is no page at all: the language of the keyboard is fetched at once, and the first card offers "Change languages" |

Third reading: **build with these changes**, all taken in: the browser belongs to the worker and is started anew with it; a hidden desktop has no real input and no capture session; the app clears "acting" when a worker dies; the app itself reads no windows; every call to a program hears a stop; from the Store the language of the keyboard is fetched at once.
