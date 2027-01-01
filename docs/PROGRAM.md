# The program itself: how a request goes through the app

Written on 30 December 2026, fifth version, and held against the code on 31 December. (What Gemini, the AI of another company, said against the first four stands in section 12.) It goes with [ARCHITECTURE.md](ARCHITECTURE.md) and says how `windfall.exe` joins the parts. The surfaces of the three small parts it stands on are in `crates/wf-keep`, `crates/wf-setup` and `crates/wf-door`.

## 1. One owner

0.17 had about 50 fields that seven files and many threads wrote to; most of its comments explained which of two things may come first. Here there is **one thread that owns everything** (`app`). It takes one happening at a time from one queue:

`Hand` (talk keys, Esc twice, took over, came back), `Heard`, `Did` (what was pressed on the leaf or in the window), `Brain(talk, event)`, `Worker(which, line)`, `Gone(which)`, `Call` (the door), `Time` (the next thing that is due: the queue is waited on until then, and nothing ticks), `Ready(closure)` for what was done beside.

It never waits. What takes time is done beside and comes back as a happening. Every branch is meant to end within a millisecond, and one that takes more than five is noted in the log, so the leaf, the stop and the person's hand are never kept waiting. What each happening leads to is a list of orders (show this, send that, start that), so the whole of it is tested without a screen, an assistant or a worker: happenings in, orders out.

Whatever comes back carries the number of what it belongs to (request, script, worker, and for a brain which start of it). A number that is not the living one is thrown away, except an open `ScriptEnd`, which always gets an answer.

## 2. The life of one request

Written and tried: `crates/windfall/src/flow.rs`. It is a plain machine: happenings in, orders out, no clock and no threads. `flow_tests.rs` lets a make-believe person, assistant and worker do what they may do in any order, fall over, hang and answer late. 4,000 plays of 400 steps are gone through each time the tests are run (`FLOW_PLAYS` says another number; it was 300,000 when this was written), and these hold:

- nothing is sent to an assistant between its stop and its `Over`; every script it waits for is answered exactly once
- nothing is changed for words that were not said to their end
- a yes reaches exactly the question it was given to, and leave for something of the assistant's own only the turn that asked for it
- the answer the person gets is the last thing that was said about it, by the assistant or by `done()`, and never another request's
- nothing is told as "new since" something the assistant may never have heard
- whoever waits at the door gets one answer, and one that was stopped is not begun again by "go on"
- what a person has said to its end reaches somebody, unless they stop it
- whoever hangs is noticed, and in the end everything is at rest

Two things live side by side and are kept apart: the **request** (what the person wants) and the assistant's **turn** (whether it is still busy). New words may stand there while the turn before them is ending; they are sent when it has ended. So there is no waiting in between, and no state for it.

| Happens | Then |
|---|---|
| Key down, or a voice (`Speaks`) | The leaf listens. `GetReady` to the worker, unless a script runs. The assistant is awake already, or is woken now |
| `Maybe(words)` after a quarter of a second of quiet | **Stop** works at once, always. **No** works at once when a question stands. Everything else only with empty hands: a proven reflex that fits is held ready; else `See`, and the words go to the assistant; its scripts only look. While a request is going on, the end of the sentence is waited for |
| `GoesOn` | What was begun on `Maybe` is taken back: its script is stopped, its turn ended. Outside of that it means nothing |
| `Whole(words, sure)` | A question stands: **yes** when the ear is sure, the number beside the question was said where it shows one, and the sentence was begun after the question had been there for 0.3 s; an open question gets the words; anything else is no, and the words go to the assistant with what came of the script. No question: **undo**, **goodbye**, **that was wrong** are understood here. The same words as at `Maybe`: sure, what waited goes on. Others take their place. While a request is going on: with the next answer to the assistant, else as the next request |
| Typed | The same as said to its end, and sure |
| The first piece of a script | The worker begins at once and gets every piece as it comes. Only when a reflex on trial was offered with these words is the beginning held, while it can still become `kept()` |
| `Doing`, `Did`, `Say`, `Keeping` | The leaf; the last `Doing` is remembered until its `Did`; `Keeping` goes into the undo list at once, before anything is changed |
| `Ask` | A question on the leaf, for a minute. The script stands still. What only the app can do (remember, later, job, learn, show) it does and answers |
| `Done(text)` | The answer is on the leaf now; nothing is closed by it. The worker tells it when the sentence is over, no picture is waited for and nothing was seen to come to nothing. Something that could not be watched is said with it ("I could not see whether it worked") |
| `Over`, and the script's end from the assistant | Both are waited for. `finished`: answered with `last`, the request is closed there without a closing round. Else what came of it goes back |
| The turn is over without `done` | What it said last is the answer: not what it announced before a step of its own or before the person said no to one. A no after which it says nothing closes the request as stopped |
| The worker dies or hangs | A new one, with its settings. What it asked is asked by nobody any more. The assistant hears what was done, and of the last `Doing`: "in the middle of being done when it broke off, so look whether it happened before you do it again" |
| The assistant dies, hangs, or breaks off | Once more, with what was done. When that fails too, the person is told, with "Go on". In the middle of a sentence nobody is told: it is tried again when the sentence is over |
| No plan left, signed out, no net | Told at once with the one button that helps: sign in, or go on with another assistant that is on this computer. The words are kept for it |
| Stop, by voice, key or press | What waits from other programs is told so and goes. Everything of the request: its event is set (the script stops within 20 ms), its turn is ended, its question is gone. A worker whose stopped script is not over after 1.5 s is ended |
| The person's own hand | As stop, with "Paused, it is yours"; what waits goes on waiting. "Go on", or new words, takes it up |
| Another program, or something arranged | Waits behind the request that is going on. The person goes before both: another program is told that they needed the computer; what was arranged is begun again afterwards, with what was done of it |

What goes with the words, in this order, as short as it can be (every 1,000 letters cost about 40 ms and some of the plan): the words themselves; for a new talk, the last six things that were said and what came of them; the time; what changed since last time (undone, a job that ended, something remembered); what was done of a request that broke off; and then the screen: up to twenty other windows by title, marked text up to 2,000 letters, and what the window in front holds, bounded at 9,000 letters, and only what is new since the same talk was last told of the same window (for certain: a turn that was cut counts only when a whole message of it had been answered, and then only what came with the words). Nothing about disks, programs or network: `facts()` is there when a question needs it.

## 3. The assistant kept ready

- One talk, started when Windfall starts and somebody is there, or when they come back; ended after 20 minutes without a word, which gives its memory back. A new one is told the last six things that were said.
- Its rules are one text: who it is, how it works, the language, what the person has told Windfall to remember. The script's surface stands in the description of the tool. It is the same from talk to talk, so that the maker's cache holds it. What is remembered in the middle of a talk goes with the next message, not into the rules.
- Thought: as little as the assistant offers, and more only when the person chooses it in the settings. Big jobs are given much.
- The person's choice of assistant and model; else the quickest that passed our tests. When a plan runs out, the next one on this computer is offered with one press, and gets the same talk.
- **None on this computer, or not signed in:** seen a second after the start and not at the first request. The leaf offers the one thing that is missing, as one button: "Connect" (the program is fetched by winget beside, then its own sign-in opens by itself), or "Sign in". What was asked meanwhile is kept and done when it is there.
- **It fails in the middle** (plan, sign-in, net, or twice in a row) and another one on this computer is signed in: "Continue with ChatGPT (Codex)", or whichever it is, is the button.

## 4. Reflexes

- A proven one fits: runs without the assistant; the answer is what was done last, or its `done()`. A step that fails: the assistant goes on with what was done.
- One on trial fits: the words go to the assistant with the script beside them and "if this is still right, answer with `kept()` alone". That is six letters to write; the app knows it, sees it before anything is sent to the worker, and runs the stored script with the words in its gaps. In a turn where nothing was offered `kept()` is a mistake like any other wrong name. When it has gone well, it is proven.
- "Save that as …": the scripts of the last request that went well, in their order.
- One the person has saved is never thrown away by itself, however often it fails.
- What the assistant may teach looks, presses, opens, and nothing else: the names it may use are listed (`wf_work::may_be_learned`), so what is not known is refused, by whatever other name it comes; and no press on a place in a picture. The person may save one that does more. It is kept as the function that was written, and called with what stood in the gaps.

## 5. Jobs

A job is a talk of its own (`own_tools`), with a worker of its own on a hidden desktop, in a folder of its own. Two at once at most, and five in line. Neither needs the person's screen. What can only be used there (programs from the Store, and whatever wants a real mouse or keyboard) is out of reach for a job, and the assistant is told so. It rests when 80 % of a limit is used, goes on after a restart if it was begun less than a day ago, is tried again when the line breaks, is stopped after four hours without a word, and is told when somebody is there. Its state is written at each step of its life and nowhere else.

## 6. Later

The queue is waited on until the next thing is due, and at the most for a minute at a time. Then the wall clock is looked at, so that sleep and summer time do not matter. A reminder is said by Windfall itself; work is asked for as if by the person, with `Who::Later`: a question that needs a yes waits until somebody is there. It waits its turn behind a request that is going on. Work that is more than twelve hours late is told of and not done. "Remind me in ten minutes" goes through the assistant like anything else and becomes quick by itself only as far as reflexes allow: no list of phrases in the product.

## 7. Undo

One list: files and registry as `wf-files` keeps them, from before the first change; the screen as the worker keeps it (as long as that window is there). "Undo that" takes back the last request that changed something, says what came back and what did not. In the window every request whose copies are still there has its own "Undo". They are there for three days at most, and the oldest go first when they take too much room.

## 8. What the leaf shows

`wf-ui` shows the face it was given last and nothing else; which one that is, is decided in one function of the app, from its state, after every happening: a question before all else (with what is being heard written into it), then listening, then an answer that has not been read long enough, then work, then rest. Nothing is piled up anywhere, so nothing old can come back.

Questions: only one stands at a time; others wait behind it. Dead for 600 ms, so that a key meant for something else never says yes. No answer in a minute is no, and it is offered again when somebody comes back ("Do it now"). A yes covers exactly what stood there: what is pressed is found again and compared first. What costs money or cannot be undone needs a press, or a yes with the two-digit number that stands beside the question. It is a new one each time, so that a film or somebody in a call cannot say it.

## 9. Other programs at the door

- **Ours** (an assistant we started, which cannot be given a tool in the talk itself): it carries a key that only its MCP server got (`Start::door_env`), and it has to belong to the group of processes (job object) the app starts everything in; that holds also when a program in between has ended. The key says which talk or job it is, and the call is that talk's script: it runs in the state the request is in, so one that is `Looking` stays so.
- **Others**: known by the program that started them, found by walking up from the caller past our own, and by who signed it together with the product's name. Where that way ends at a shell or at a parent that has gone, nobody knows who asks, and nothing is allowed for good. Who was linked in 0.17 is let in when 0.18 takes over, as far as it can be known by its signature (`marks_of_linked`). The question for a new one stands for up to nine and a half minutes, since those who ask wait ten; one minute when somebody else has something to ask as well. Nobody answered is no "no": the app is told so, and can be let in under Apps in the settings. Their calls wait behind the request that is going on, run as `app` in the strict way (whatever goes out or cannot be undone is asked about, with the program's name in the question), and the leaf shows whose they are. Memory is given to a program the person has allowed. To have something remembered they ask the person each time; to forget, arrange, teach or begin a job is not for them at all, nor to change how much the person is asked or to start listening.

## 10. The first minute, and somebody who has 0.17

- The page for installing: the languages of this computer are ticked, one button. What the ticked languages need is fetched while the page stands there: over a connection that costs by the megabyte only once the button is pressed, never so much that the disk is full, and when the page is closed without it, what has come goes again, apart from what a Windfall that is in its place hears with. As soon as the button is pressed the program is there and what is typed is done, and the leaf says when it can listen. (The page stays, against Gemini, so that everybody chooses their languages when they install. From the Store there is none.)
- The first card: what to press and say, in one line; "Get Claude" or "Sign in" when that is missing; and when Cursor, Claude Desktop or other AI apps are on this computer, "Let Cursor and Claude use Windfall too" as one button for all of them, with a line about starting one again only when it is running.
- What Windows has switched off (the microphone, starting with Windows) is told with the button that opens exactly that page of Windows' settings, and is noticed by itself when it has been switched on.
- 0.17's updater fetches this version as one of its own packages, starts it, and it moves itself to its own place. Settings, memory, routines, reminders and jobs are read as they are. Routines become reflexes that were saved by the person. Other AI apps start the same path as before and get the new tool.

## 11. The three likeliest ways this is wrong, and what is looked at

1. *The early start does harm or costs plan.* Only looking is done until the sentence is over, so what it can cost is a turn that is taken back. The wait of 224 ms is a number in `crates/wf-voice/src/core.rs`, changed by hand when trials with people show that it should be. Nothing changes it by itself.
2. *The one queue is held up by something slow.* Every happening that takes more than 5 ms is noted in the log with its name.
3. *A reflex does the wrong thing at once.* Whole sentences only, on trial first, the gate in front, seen on the leaf with "Undo", forgotten when blamed.

## 12. What Gemini said against it, and what became of it

First reading: "change first", twelve points, all taken in. Second: "change first", ten points and seven orders walked through. It was right that a table in words does not show that an order holds, so the table became code with a tester. That found five more: a worker that hangs while it looks was noticed by nobody; a script left half written when the assistant failed was never told so; a yes begun before the question came up counted for it; words said into another program's question were lost; a stop in the middle put off the end of the turn before.

Taken in from the second reading: sure by request and not by number; what the assistant knows of the screen has a name (`since`), so that a turn that was taken back never makes a later one too short; questions belong to a worker and go with it; job objects in place of descent; one name for the key; `Keeping` before the first change; `done()` is not told while a picture is waited for. Not taken: an install without a page (above), and no answer at all when something could not be watched, since a second round of two seconds for each such act costs more than saying so.

Third: "change first", eight points, this time against the code. All eight were right in substance. The tester was then taught what Gemini missed in it (leave asked for and given, seven ways to fail, several scripts in one message, `kept()`, open questions, questions that need a press, a script that goes wrong while it is being written, callers that go away, badly heard words, answers counted and compared), and found four more that neither reading had seen: a new assistant after one that hung was told only what had changed on the screen; a script that broke off while it was written could go on working after the answer; "go on" could take up half a sentence, when the assistant had failed in the middle of it; a refusal was sent to a turn that had failed already.

Taken otherwise than Gemini proposed: a learned function is called as it was written and not unwrapped, so nothing needs to be cut out of it; what a fact is about is said by the assistant (`remember(about, fact)`) and never guessed; the version before is checked for damage and not for malice, since a program of the same person that can write in our folder can change the running one as well, and no sum of ours helps against that.

Fourth: "build, with these changes". All were taken in. What mattered most for the person: a "no" to something the assistant wanted could be followed by its own "I will send it now" as if it had been done; "stop" said aloud let the next program's script begin at once; a second script in the same message could say "saved" when the first had come to nothing. Cut, at its advice: telling an assistant something in the middle of its turn, since nobody can know whether it was heard in that turn or began one of its own. New at the gate: work that goes on without the person (a job, something for later) is asked about when a script of the same talk has fetched something first (a file, a page, a mail; not what merely stands in the window in front, which goes with every request), since that may be what wants it; nothing is learned in a request that fetched something; what `fetch` brings counts as read, and its headers as something that goes out; another app cannot read Windfall's own folder. Only a reminder in words is not asked about: it does nothing, and it is seen and can be taken away.
