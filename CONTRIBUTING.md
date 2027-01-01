# Contributing to Windfall

Changes are welcome, from a word that sounds wrong in your language to a program that Windfall cannot handle.

## Something went wrong

Open an [issue](https://github.com/linkoinsight/windfall/issues). Say what you asked for, in which program, what happened, and which version it was (it stands at the bottom of the settings). Leave out what is private.

If it is about security, such as a way to get past a question or to read what is meant to be closed, do not describe it there, where everybody can read it. Open an issue that only says that you have found something, and we answer with a way to tell us.

## Words

You do not have to write code for this.

- What Windfall says: `crates/wf-words/texts`, one file for each part and language, such as `leaf.pl.json`. What each text is for stands in [KEYS.md](crates/wf-words/KEYS.md).
- What words on buttons mean, and so what it asks about: [words.txt](crates/wf-safe/src/words.txt). Its first lines explain the signs in it.

A file that is wrong stops the build and says where.

## Code

You need Windows 11, [Rust](https://rustup.rs) and the C++ build tools of Visual Studio. `rust-toolchain.toml` says which Rust, and it is fetched by itself.

```powershell
cargo build -p windfall
cargo test --workspace
cargo clippy --workspace --all-targets
```

`target\debug\windfall.exe` is an installer when it is started by itself. To try a build beside the Windfall you use, give it a folder and a name of its own:

```powershell
$env:WINDFALL_HOME = "C:\try\home"
$env:WINDFALL_TRIAL = "mine"
target\debug\windfall.exe
```

Tests that need a screen, a microphone, files for speech or Microsoft Office are skipped, and say so. On a computer where nobody is working they can be run: `WINDFALL_SCREEN_TESTS=1` for those that open windows and move the mouse, `WINDFALL_OFFICE_TESTS=1` for those that start Office. Run them one at a time: `cargo test -p wf-hands -- --test-threads=1`.

Read first: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), which parts there are and what each of them may do, and [docs/PROGRAM.md](docs/PROGRAM.md), how a request goes through the program.

What a change has to keep to:

1. **What is private stays closed.** Password fields, password managers, online banks and private windows of Edge and Chrome are not read, whatever is chosen in the settings.
2. **Everything that changes something passes `wf-safe` first**, whoever asked for it. Nothing goes round it.
3. **The person's hand comes first.** The hooks for the mouse, the keyboard and `Esc` twice have a thread of their own, and nothing waits on it.
4. **No scripts for one program or one sentence.** What helps in one place has to help everywhere.
5. **Nothing private in the log**, and nothing is sent to those who make it.
6. **A mistake that is mended gets a test** that would have found it.
7. **A new dependency has to be worth its bytes.** There are two today: Microsoft's `windows` crate, and the speech recogniser in `vendor/tinyasr`.

A release is made by hand by the maker, with the version that stands in `Cargo.toml`. GitHub builds the same version again and compares.
