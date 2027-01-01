# The texts of Windfall, by key

`Words::of("sv").say("act.open.done", &[("x", "Paint")])` gives "Öppnade Paint". A key that is not here is shown as it is and noted in the log, so that it is found in a trial.

**Files.** `texts/<area>.<language>.json`, `{"key": "text with {name}"}`. No key may be in two areas. English must be there; what is missing in another language is said in English. A file that is wrong stops the build and says where.

**Numbers.** A text that has a number in it can be one text for each form the language has, by the names of CLDR (`zero one two few many other`), and by the number itself (`"1"`). The one that covers the rest stands last: `{"one": "{n} fil", "other": "{n} filer"}`, Polish `{"one": …, "few": …, "many": …}`. It goes by the gap `{n}`. Which forms a language needs: `number.rs`, and a test holds it.

**Gaps.** What is put in is taken as it is: cut and cleaned by whoever puts it in (`wf_base::text::one_line`).

| Gap | What goes in |
|---|---|
| `{x}` `{y}` | A name as the person sees it: a program, a file, a button, a site. No quotation marks round it, they are in the text where they belong |
| `{n}` | A whole number |
| `{percent}` | "40 %", as Windows writes it there |
| `{size}` | "136 MB" |
| `{time}` | "14:30", or date and time when it is another day (`wf_base::place`) |
| `{when}` | One of the `when.*` texts |
| `{keys}` | "Ctrl+Space" |
| `{phrase}` | The wake phrase |
| `{name}` `{maker}` | The assistant and who makes it; in `routine.*` the name of the routine |
| `{title}` | What a job is called |
| `{version}` | "0.18.1" |

**Lines and sentences.** A line on the leaf has no full stop. What has one is a sentence for a card or a note. A button has at most 24 letters in every language. `act.*` is what goes on now, `act.*.done` the same when it has been seen to be done; when it was not seen, put that into `leaf.unsure`.

**How people are spoken to.** As Windows does it there (counted in Edge's own language files, 30 December 2026). Familiar: en, sv (du), no (du), da (du), fi (sinä, or nobody), nl (je), es (tú), it (tu), pl (ty), mt (int). Polite: de (Sie), fr (vous), pt (o seu, você), ro (dvs.), cs and sk (vy), hu (Ön), hr and sl (vi), bg (Вие), el (εσείς), et (teie), lv (jūs), lt (jūs), ru (вы), uk (ви). `texts/ask.*.json` should do the same, or a question speaks to them in another way than the card before it. Quotation marks are those of the language. No exclamation marks, no codes, nobody is blamed, and Windfall never says "I".

## The functions

- `meant(said, languages)`: whole sentences only. `Stop` and `Undo` stop what goes on. `Undo` is the last thing that was done ("undo what you did"), `UndoJob` all of the last big job ("undo the last job"), and what goes on beside that is left alone. `Thanks`, `Done` and `Bye` end the talk, and so does `No` when nothing was asked. `Yes` when nothing was asked is for the assistant. A `No` while something goes on ("don't do that") had better stop it too. The number is one said with a yes or a no.
- `answer(said, yes, no, languages)`: ask this first while a question stands, with the words on its two buttons: "don't delete it" and "no, keep it" are a no. None: it was about something else, so go on to `meant`. `yes: None`: only half an answer ("please", "47"), and the question stays.
- `language_of(text, likely)`: None when it cannot be told ("Volvo 240"): keep the language there was. The first call builds its table (25 to 50 ms), so not on a thread that draws.
- `aloud(text)`: one sentence or list item a line, each with an end, ready to be spoken line by line. Empty when there is nothing to say.
- `Words::of(tag)` takes any tag of Windows and costs nothing to copy. `has(key)` tells whether there is such a text. `known(tag)` gives our code for a tag, `languages()` all of them with their names, for the choice in the settings.


## leaf: The leaf, the line to write in, buttons and the tray

| Key | English |
|---|---|
| `leaf.listening` | Listening |
| `leaf.listening.hint` | Press {keys} twice to type instead |
| `leaf.thinking` | Thinking |
| `leaf.working` | Working |
| `leaf.turn.ours` | Using your screen. Hands off for a moment. |
| `leaf.turn.yours` | Working in the background. Carry on as usual. |
| `leaf.done` | Done |
| `leaf.unsure` | {x}. Check that it worked. |
| `leaf.nothing` | Nothing was done |
| `leaf.would` | Nothing was done. This is what would have happened: |
| `leaf.stopped` | Stopped |
| `leaf.stopped.ask` | Stopped. What would you like instead? |
| `leaf.took_over` | Paused because you took over |
| `leaf.yours_again` | The screen is yours again |
| `leaf.not_heard` | Nothing was heard |
| `leaf.again` | Please say that again |
| `leaf.moment` | One moment, then you can type |
| `leaf.not_found` | Could not find {x} |
| `leaf.offline` | No internet connection |
| `leaf.failed` | That did not work. Try again. |
| `leaf.step` | {i} of {n} |
| `guide.press` | Press what is marked |
| `guide.next` | Looking for the next step |
| `guide.last` | That was the last step |
| `guide.long` | That was a long way. Say “go on” to see the rest. |
| `dictate.hold` | Let go to write it, Esc to drop it |
| `dictate.writing` | Writing |
| `dictate.on` | Dictating. Say “stop” when you are done. |
| `dictate.off` | Dictation is off |
| `dictate.left` | Dictation ended when you left the text field |
| `dictate.field` | Click in a text field first |
| `dictate.nothing` | Nothing was written |
| `dictate.moved` | The cursor has moved |
| `dictate.no_field` | There is no text field here |
| `dictate.failed` | It could not be written here |
| `dictate.secret` | Windfall does not write in password fields |
| `question.say` | Or say “yes” |
| `question.say.number` | Or say “yes, {n}” |
| `question.closes` | Closes in {n} s |
| `line.hint` | What would you like done? |
| `line.click` | Click here to type |
| `line.reply` | Write an answer |
| `button.stop` | Stop |
| `button.close` | Close |
| `button.cancel` | Cancel |
| `button.yes` | Yes |
| `button.no` | No |
| `button.allow` | Allow |
| `button.copy` | Copy |
| `button.copied` | Copied |
| `button.type` | Type instead |
| `button.send` | Send |
| `button.reply` | Reply |
| `button.undo` | Undo |
| `button.go_on` | Continue |
| `button.go_on_with` | Continue with {name} |
| `door.use` | Let {name} use this computer through Windfall? |
| `door.use.note` | It can then see your screen and what Windfall remembers, and work in your programs. You are still asked about anything risky. |
| `door.unknown` | Nobody has signed this program, so its name may not be true. |
| `button.again` | Try again |
| `button.open` | Open |
| `button.settings` | Open settings |
| `button.connect` | Connect |
| `button.sign_in` | Sign in |
| `button.sign_out` | Sign out |
| `button.on` | Turn on |
| `button.off` | Turn off |
| `button.update` | Update |
| `button.start` | Start |
| `button.next` | Next |
| `button.save` | Save |
| `button.change` | Change |
| `button.remove` | Remove |
| `button.clear` | Clear |
| `button.try` | Try it |
| `button.now` | Do it now |
| `button.snooze` | In 10 minutes |
| `button.other` | Choose another |
| `tray.listen` | Listen |
| `tray.quiet` | Stop listening |
| `tray.type` | Type to Windfall |
| `tray.wake` | Wake when I say “{phrase}” |
| `tray.afresh` | Start a new conversation |
| `tray.settings` | Settings |
| `tray.quit` | Quit Windfall |
| `tray.tip` | Say “{phrase}” or press {keys} |
| `tray.tip.keys` | Press {keys} and speak |
| `tray.tip.off` | The microphone is off |

## act: What is being done, and what was done

| Key | English |
|---|---|
| `act.look` | Looking at the screen |
| `act.search` | Looking for {x} |
| `act.wait` | Waiting for {x} |
| `act.open` | Opening {x} |
| `act.open.done` | Opened {x} |
| `act.press` | Pressing “{x}” |
| `act.press.done` | Pressed “{x}” |
| `act.set` | Filling in “{x}” |
| `act.set.done` | Filled in “{x}” |
| `act.write` | Writing in {x} |
| `act.write.done` | Wrote in {x} |
| `act.scroll` | Scrolling |
| `act.scroll.done` | Scrolled |
| `act.draw` | Drawing |
| `act.draw.done` | Finished drawing |
| `act.show` | Switching to {x} |
| `act.show.done` | Switched to {x} |
| `act.close` | Closing {x} |
| `act.close.done` | Closed {x} |
| `act.read` | Reading {x} |
| `act.read.done` | Read {x} |
| `act.save` | Saving {x} |
| `act.save.done` | Saved {x} |
| `act.move` | Moving {x} |
| `act.move.done` | Moved {x} |
| `act.copy` | Copying {x} |
| `act.copy.done` | Copied {x} |
| `act.remove` | Removing {x} |
| `act.remove.done` | Removed {x} |
| `act.folder` | Creating the folder {x} |
| `act.folder.done` | Created the folder {x} |
| `act.get` | Downloading {x} |
| `act.get.done` | Downloaded {x} |
| `act.send` | Sending to {x} |
| `act.send.done` | Sent to {x} |
| `act.run` | Running a command |
| `act.run.done` | Ran a command |
| `act.program` | Working in {x} |
| `act.program.done` | Changed something in {x} |
| `act.setting` | Changing a setting |
| `act.setting.done` | Changed a setting |
| `act.stuck` | It stopped here: {x} |
| `count.files` | one={n} file · other={n} files |
| `count.more` | and {n} more |

## setup: Installing and removing

| Key | English |
|---|---|
| `setup.title` | Say it, and it is done |
| `setup.text` | Which languages will you speak to Windfall? Those on this computer are already ticked. |
| `setup.find` | Find a language |
| `setup.included` | Already included |
| `setup.total` | Downloads {size} |
| `setup.waits` | Downloads {size} when you install, as this connection can cost extra |
| `setup.private` | Your voice never leaves this computer. |
| `setup.kept` | Your settings and routines come along. |
| `setup.install` | Install |
| `setup.installing` | Installing |
| `setup.speech` | Fetching languages, {percent} |
| `setup.ready` | Windfall is ready |
| `setup.offline` | The internet connection was lost. What has been fetched is kept. |
| `setup.space` | There is too little space on the disk. {size} more is needed. |
| `setup.failed` | Windfall could not be installed. Restart the computer and try again. |
| `setup.windows` | Windfall needs a newer version of Windows. |
| `setup.remove` | Remove Windfall? |
| `setup.remove.text` | Your settings, routines and reminders are kept in case you come back. |
| `setup.remove.all` | Remove those too |
| `setup.removed` | Windfall has been removed |

## settings: The window

| Key | English |
|---|---|
| `settings.title` | Settings |
| `settings.find` | Find a setting |
| `settings.pane.talk` | Talking and typing |
| `settings.pane.ai` | Your AI |
| `settings.pane.safety` | Asking first |
| `settings.pane.general` | General |
| `settings.pane.routines` | Routines |
| `settings.pane.memory` | Memory |
| `settings.pane.later` | Coming up |
| `settings.pane.history` | History |
| `settings.pane.apps` | Other apps |
| `settings.update` | Windfall {version} is here |
| `settings.update.note` | It takes a few seconds. |
| `settings.wake` | Wake phrase |
| `settings.wake.note` | Say it, and Windfall listens. Choose any words you like. |
| `settings.wake.say` | Say “{phrase}” now |
| `settings.wake.once_more` | Good. Once more. |
| `settings.wake.heard` | Heard “{x}”. Try again. |
| `settings.wake.kept` | Not heard. “{phrase}” still wakes Windfall. |
| `settings.wake.now` | From now on, say “{phrase}” |
| `settings.wake.bare` | Add a name, such as “Hey Nova”. |
| `settings.wake.short` | That is too short to hear safely. Use a name with at least four letters. |
| `settings.wake.long` | That is too long. One to three words are enough. |
| `settings.wake.taken` | That already means something. Choose words you would not say otherwise. |
| `settings.keys` | Shortcut |
| `settings.keys.note` | Press to talk. Press twice to type. Hold to write what you say where the cursor is. |
| `settings.keys.choose` | Press the keys you want |
| `settings.keys.bad` | Add Ctrl, Alt or the Windows key, or choose a key such as F9. |
| `settings.keys.taken` | Another program uses {keys}. Try other keys. |
| `settings.languages` | Languages you speak |
| `settings.languages.note` | Just speak. Windfall hears which one it is. |
| `settings.languages.getting` | Downloading, {percent} |
| `settings.microphone` | Microphone |
| `settings.microphone.auto` | The one Windows uses |
| `settings.quiet` | Stop listening when it is quiet |
| `settings.quiet.note` | You can also say “that’s all”. |
| `settings.quiet.never` | Never |
| `settings.aloud` | Read answers aloud |
| `settings.aloud.note` | In the language of the answer. |
| `settings.aloud.sample` | This is what Windfall sounds like. |
| `settings.shown` | Language in Windfall |
| `settings.shown.auto` | Same as Windows |
| `settings.ai` | AI assistant |
| `settings.ai.note` | The AI you already have does the thinking. Dictation works without one. |
| `settings.ai.here` | On this computer |
| `settings.ai.get` | Can be connected |
| `settings.ai.none` | Choose yours |
| `settings.ai.own` | My own |
| `settings.ai.own.hint` | The command that starts it |
| `settings.ai.signed_out` | Not signed in |
| `settings.ai.used` | {percent} of your plan is used |
| `settings.model` | AI model |
| `settings.model.note` | Automatic picks a quick one that is good enough. |
| `settings.auto` | Automatic |
| `settings.thought` | How much it thinks |
| `settings.thought.note` | More thought takes longer and uses more of your plan. |
| `settings.thought.little` | A little |
| `settings.thought.much` | A lot |
| `settings.facts` | Let the AI know about this computer |
| `settings.facts.note` | Disks, battery, sound, network and open programs are sent along with what you ask, for quicker answers. |
| `settings.ask` | Ask me first |
| `settings.ask.risky` | Before risky steps |
| `settings.ask.risky.note` | Asks before anything is sent, paid, deleted or installed, or a command is run. |
| `settings.ask.serious` | Only the serious ones |
| `settings.ask.serious.note` | Asks before anything is paid or deleted. Sends and posts without asking. |
| `settings.ask.tell` | Do nothing, just tell |
| `settings.ask.tell.note` | Says what it would do. |
| `settings.start` | Start with Windows |
| `settings.start.note` | So that it is there when you call. |
| `settings.start.blocked` | This was turned off in Windows’ own settings. Turn it on there. |
| `settings.leaf` | Always show the leaf |
| `settings.leaf.back` | Move it back to the top |
| `settings.captures` | Show Windfall in recordings |
| `settings.captures.note` | Otherwise it is left out of screenshots and shared screens. |
| `settings.fresh` | Keep Windfall up to date |
| `settings.fresh.note` | New versions are installed while you are away. |
| `settings.browser` | Background browser |
| `settings.browser.note` | For pages that are used while you do something else. |
| `settings.browser.signed_in` | Signed in to {x} |
| `settings.browser.busy` | In use right now. Try again in a moment. |
| `settings.routines.note` | When something has been done, say “save that as morning report”. Next time, “morning report” is enough. |
| `settings.routines.empty` | No routines yet |
| `settings.routines.says` | When you say “{x}” |
| `settings.routines.learned` | Learned from the AI |
| `settings.memory.note` | What you have told Windfall about how you like things. Say “remember that …” to add something. |
| `settings.memory.empty` | Nothing yet |
| `settings.history.note` | Kept on this computer only. |
| `settings.history.today` | Today |
| `settings.history.yesterday` | Yesterday |
| `settings.history.clear` | Clear the history? |
| `settings.history.clear.note` | What has been done can still be undone. |
| `settings.history.yes` | You said yes |
| `settings.history.no` | You said no |
| `settings.history.by` | Done by {name} |
| `settings.apps.note` | Apps you turn on can use this computer through Windfall. It still asks before risky steps. |
| `settings.apps.other` | Another app |
| `settings.apps.may` | May use this computer |
| `settings.apps.copy` | Copy the setup |
| `settings.apps.restart` | If {x} is open, close it and open it again. |
| `settings.apps.silent` | {x} did not answer. Try again. |
| `settings.apps.failed` | The settings of {x} could not be changed. Close it and try again. |
| `settings.version` | Windfall {version}. Your voice stays on this computer. |
| `settings.report` | Report a problem |
| `settings.unsaved` | That could not be saved, and lasts until Windfall is closed. |
| `settings.refused` | Windows did not allow that. |
| `settings.broken` | The settings could not be read. A copy has been kept, and Windfall asks before risky steps. |
| `time.seconds` | one={n} second · other={n} seconds |
| `time.minutes` | one={n} minute · other={n} minutes |

## brain: The assistants

| Key | English |
|---|---|
| `brain.none` | This needs an AI. Connect the one you already have. |
| `brain.missing` | {name} is not on this computer. |
| `brain.getting` | Fetching {name}, {percent} |
| `brain.preparing` | Getting {name} ready |
| `brain.sign_in` | Sign in to {name} in the window that has opened. |
| `brain.signed_out` | You are not signed in to {name}. |
| `brain.connected` | {name} is connected. Ask for anything, in your own words. |
| `brain.not_connected` | {name} was not connected. |
| `brain.by_hand` | Windows cannot fetch {name} here. Install it from {maker}, then choose it again. |
| `brain.no_answer` | {name} had no answer. Try asking in another way. |
| `brain.used_up` | Your plan with {name} is used up for now. |
| `brain.used_up.until` | Your plan with {name} is used up until {time}. |
| `brain.offline` | {name} cannot be reached. Check the internet connection. |
| `brain.silent` | {name} stopped answering. |
| `brain.slow` | {name} is slow to start. One moment. |
| `brain.busy` | {name} has too much to do right now. Try again in a moment. |
| `brain.refused` | {name} did not want to do that. |
| `brain.too_long` | The conversation is too long for {name}. Start a new one and ask again. |
| `brain.failed` | {name} could not answer. |
| `brain.unsafe` | {name} cannot be made to ask you first, so it was not used. |
| `brain.afresh` | What you ask next starts a new conversation |
| `brain.facts` | Facts about this computer now go along with what you ask: disks, battery, sound, network and open programs. Your AI answers quicker that way. |

## voice: Hearing and speaking

| Key | English |
|---|---|
| `voice.blocked` | Windows does not let apps use the microphone. |
| `voice.none` | No microphone was found. Type it instead. |
| `voice.gone` | The microphone is gone. Windfall listens again when it is back. |
| `voice.off` | The microphone is off. Press {keys} to turn it on. |
| `voice.weak` | The microphone hears very little. Move closer or choose another. |
| `voice.getting` | Getting ready to hear you, {percent}. Until then, press {keys} twice to type. |
| `voice.ready` | Windfall can hear you now. Press {keys} and speak. |
| `voice.ready.wake` | Windfall can hear you now. Say “{phrase}”. |
| `voice.not_yet` | Windfall cannot hear you yet. Try again in a moment. |
| `voice.failed` | What is needed to hear you could not be fetched. Check the internet connection and try again. |
| `voice.space` | {size} of free space is needed for Windfall to hear you. |
| `voice.windows` | The new voice could not be fetched, so Windows’ own reads for now. |

## jobs: Big jobs, reminders, undo, updates, routines and what is remembered

| Key | English |
|---|---|
| `job.begun` | Working on “{title}”. Carry on as usual. |
| `job.working` | Working on “{title}” |
| `job.queued` | “{title}” is next in line |
| `job.waiting` | {n} waiting |
| `job.first` | There is a first version to look at. It is still getting better. |
| `job.done` | “{title}” is finished |
| `job.files` | one={n} file of your own was changed too. Say “undo the last job” to have it back as it was. · other={n} files of your own were changed too. Say “undo the last job” to have them back as they were. |
| `job.resumed` | Continuing with “{title}” |
| `job.old` | “{title}” has waited for more than a day. Do you still want it? |
| `job.at` | “{title}” begins when your plan gives more: {time} |
| `job.failed` | “{title}” could not go on. |
| `job.stopped` | “{title}” was stopped. What was done is kept. |
| `job.stopped.rest` | {n} waiting will not begin. |
| `job.resting` | Resting until {time}, to leave you some of your plan. |
| `job.plan` | Most of your plan is used. The work was stopped to leave you the rest. |
| `job.long` | The work has been going on for a long time and was stopped, to spare your plan. |
| `job.kept` | What was done is kept. Say “go on” to continue. |
| `job.screen` | May “{title}” use the screen for a while? |
| `job.screen.note` | Move the mouse to take it back. |
| `job.stop` | Stop “{title}” |
| `job.start` | Start “{title}” now |
| `job.open` | Open “{title}” |
| `job.drop` | Do not start “{title}” |
| `later.reminder` | Reminder |
| `later.set` | Reminder: {when} |
| `later.todo` | Will be done: {when} |
| `later.several` | Planned |
| `later.removed` | Removed: {x} |
| `later.back` | It is back |
| `later.empty` | Nothing is planned |
| `later.away` | While you were away |
| `later.late` | The time had passed, so it was not done. |
| `later.put_off` | Put aside when you asked for something else. |
| `later.needs_you` | This needs your yes, and you were away. |
| `later.failed` | This could not be done. |
| `later.only_tell` | Not done, since Windfall is set to only tell. |
| `when.today` | Today {time} |
| `when.tomorrow` | Tomorrow {time} |
| `when.next` | {x}. Next: {time} |
| `when.weekdays` | Every weekday {time} |
| `when.minutes` | 1=Every minute · other=Every {n} minutes |
| `when.hours` | 1=Every hour · other=Every {n} hours |
| `when.days` | 1=Every day · other=Every {n} days |
| `when.weeks` | 1=Every week · other=Every {n} weeks |
| `when.months` | 1=Every month · other=Every {n} months |
| `when.years` | 1=Every year · other=Every {n} years |
| `undo.ask` | Undo “{title}”? |
| `undo.ask.back` | one={n} file goes back to how it was. · other={n} files go back to how they were. |
| `undo.ask.new` | one={n} new file goes to the recycle bin. · other={n} new files go to the recycle bin. |
| `undo.ask.left` | one={n} file is left as it is. · other={n} files are left as they are. |
| `undo.working` | Undoing it |
| `undo.done` | Undone |
| `undo.files` | one=Put back: {n} file. · other=Put back: {n} files. |
| `undo.changed` | one={n} file has been changed since, and is left as it is. · other={n} files have been changed since, and are left as they are. |
| `undo.open` | one={n} file is open in a program. Close it and undo again. · other={n} files are open in a program. Close them and undo again. |
| `undo.away` | The drive {name} is not connected. Connect it and undo again. |
| `undo.look` | One folder could not be followed. Have a look there yourself. |
| `undo.nothing` | There is nothing to undo |
| `undo.busy` | Still working. Undo when it is done. |
| `undo.unknown` | It is not known what was changed, so nothing was undone. |
| `undo.yours` | You may have changed the files yourself, so they are left as they are. |
| `undo.program` | The program could not undo that. |
| `undo.screen` | This was done on the screen and cannot be undone: |
| `undo.beside.newer` | It has been changed since, so it is left as it is. How it was before is here: {file} |
| `undo.beside` | How it was before is here: {file} |
| `undo.only` | {file} stays where it is, for it may be the only copy. |
| `update.here` | Windfall {version} is here. It takes a few seconds. |
| `update.now` | Windfall has been updated to {version} |
| `update.busy` | Still working. Update when it is done. |
| `update.failed` | The new version could not be installed. Restart the computer and try again. |
| `routine.saved` | Saved. Say “{name}” to have it done again. |
| `routine.replaced` | Saved in place of the old one. Say “{name}” to have it done again. |
| `routine.back` | The old routine is back |
| `routine.nothing` | There is nothing to save yet. Ask for something first. |
| `routine.short` | The name is too short to hear. Use at least four letters. |
| `routine.taken` | “{name}” already means something. Choose another name. |
| `routine.mended` | “{name}” was done in another way this time. Save the new way? |
| `routine.updated` | “{name}” now goes the new way |
| `routine.changed` | “{name}” has been changed since, and is left as it is. |
| `routine.learned` | Learned. Next time this goes at once. |
| `memory.kept` | Remembered: {x} |
| `memory.gone` | Forgotten: {x} |
| `memory.cards` | Windfall does not keep card numbers. A password manager is the place for them. |

## first: The first minute

| Key | English |
|---|---|
| `first.title` | Try Windfall |
| `first.say` | Pick one and watch, or say “{phrase}” and what you want done. |
| `first.press` | Pick one and watch, or press {keys} and say what you want done. |
| `first.type` | Pick one and watch, or press {keys} twice and type what you want done. |
| `first.connect` | Connect the AI you already have. Dictation works without one. |
| `first.private` | What you ask goes to {name}, with what is on the screen when it is needed. Your voice stays here. |
| `first.other` | Type something else |
| `first.languages` | Change languages |
| `first.try.open` | Open {x} |
| `first.try.dark` | Turn on dark mode |
| `first.try.light` | Turn on light mode |
| `first.try.beside` | Put {x} and {y} side by side |
| `first.try.space` | What takes up space on my computer? |
| `first.try.downloads` | What have I downloaded this week? |
| `first.try.screen` | Explain what is on my screen |
| `first.try.remind` | Remind me to stretch in 10 minutes |
| `first.apps.one` | Let {x} use Windfall too |
| `first.apps.two` | Let {x} and {y} use Windfall too |
| `first.apps.more` | Let {x}, {y} and other apps use Windfall too |
| `first.apps.done` | Connected: {x} |
| `first.apps.restart` | Connected: {x}. If an app is open, close it and open it again. |

## ask: questions before something risky

`texts/ask.<language>.json` belongs to the builder of the gate. Beside its own keys a card with a question can use `button.yes`, `button.no`, `button.cancel`, `button.allow`, `question.say`, `question.say.number` and `question.closes`.

## Made from several

- The labels of `wf_ui::Labels`: stop `button.stop`, close `button.close`, copy `button.copy`, copied `button.copied`, write_instead `button.type`, send `button.send`, find `settings.find`, undo `button.undo`, press_keys `settings.keys.choose`.
- A setting is `settings.<id>` with a line about it in `settings.<id>.note`. The choices of "how much it thinks" are `settings.auto`, `settings.thought.little`, `settings.thought.much`; of the time until it stops listening `time.seconds`, `time.minutes`, `settings.quiet.never`.
- A reminder that comes again: `when.next` with `x` = `when.days` … and `time`.
- What is quoted in a text is understood by `meant`: "stop", "yes", "that's all", "undo the last job". "Go on" and "save that as …" are for the assistant.
