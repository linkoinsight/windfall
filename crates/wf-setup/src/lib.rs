//! Where the program lies: putting it there, starting with Windows, new versions, and going away without leaving a trace.
//! Shows nothing and asks nothing. Never needs an administrator.
//!
//! # What lies where, and what the next start does with it
//!
//! Everything a person can start (shortcut, taskbar, start with Windows, "Installed apps", other apps' tools) leads to `Windfall.exe` in our own folder. That name is
//! never without a whole program behind it: the old one gets a second name (a hard link), and then the new one takes the first name in **one** renaming, which NTFS does
//! wholly or not at all. The power may go between any two lines:
//!
//! | After | `Windfall.exe` | `.new.exe` | `.before.exe` | What the next start does |
//! |---|---|---|---|---|
//! | fetched | old | new, its sum is right | | the old one runs; the new one is found there and not fetched again |
//! | noted: version and sum of the old one in `setup.json` | old | new | | the same: a note without a file is nothing |
//! | kept: the second name | old | new | old | the same: the one before is this one, so nobody goes back; [`stays_well`] takes the name away |
//! | **in place** | **new** | | old | the new one runs and each start is counted; after two that did not live for a minute the third puts the old one back |
//! | started, well | new | | old | the same, until [`stays_well`] takes the old one, the note and the count away |
//! | not well: `bad` noted | new | | old | the same as "in place", and it is not fetched again |
//! | the new one kept as `.bad.exe` | new | | old | the same |
//! | **back in place** | **old** | | | the old one runs; `.bad.exe` goes with [`stays_well`] |
//!
//! Installing goes the same way: copied, sum right, the ones that run are asked to end, in place, then tool, shortcut, entry, start with Windows, and 0.17 goes last. Until
//! "in place" 0.17 is whole and its shortcut leads to it; from the shortcut on ours is started, and [`is_well`] does what was left to do.
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::files;
use wf_base::stop::Stop;

mod gone;
mod link;
mod new;
mod one;
mod put;
mod reg;
mod run;
mod store;
pub use new::KEY;
pub use one::{Only, Start};
#[doc(hidden)]
pub use reg::Registry;

/// Where this copy runs from, and so what it may do with itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Here { /** In its own place: `%LOCALAPPDATA%\Programs\Windfall`. */ Installed, /** Just downloaded: the one page for installing comes. */ Loose, /** 0.17's place, put there by 0.17's updater: it moves itself to its own, unseen. */ OldPlace, /** The Store looks after it. */ Store, /** From a build folder, or with WINDFALL_TRIAL: never touches the installed one. */ Trial }
pub fn here() -> Here { Places::real().here() }
pub fn version() -> &'static str { env!("CARGO_PKG_VERSION") }
/// The program other parts start or look for at the pipe: the installed one, the alias of the Store's package, or in a trial this very file.
pub fn program() -> PathBuf {
    let p = Places::real();
    match p.here() { Here::Store => files::local().join(r"Microsoft\WindowsApps\windfall.exe"), Here::Trial => p.me, _ => p.now() }
}

/// The version that is installed, for one that was only downloaded: people open what lies among their downloads again and again. Is this one no newer ([`is_newer`]), there is
/// nothing to install, and [`program`] is what they want to see.
pub fn installed() -> Option<String> { Places::real().installed() }
/// "0.18.10" is newer than "0.18.9". What is no version is never newer.
pub fn is_newer(a: &str, b: &str) -> bool { is_after(a, b) }

/// The very first thing in `main`, before anything is opened or shown: what 0.17's updater (`--veloapp-…`), a new version on trial (`--are-you-well`) and [`remove`]
/// (`--gone`) ask of the program. `args` without the program's own name. Some: end at once with this number.
pub fn called(args: &[String]) -> Option<i32> {
    use std::io::Write;
    match args.first()?.as_str() {
        "--are-you-well" => Some(i32::from(writeln!(std::io::stdout(), "{}", version()).is_err())),
        gone::GONE => Some(gone::gone(args.get(1..).unwrap_or_default())),
        // Somebody has taken 0.17 away by its own entry after it had fetched this one, and before this one ran.
        "--veloapp-uninstall" => { let p = Places::real(); if p.here() == Here::OldPlace && !p.now().exists() { let _ = p.no_start(); p.remove_data(false); } Some(0) }
        a if a.starts_with("--veloapp-") => Some(0),
        _ => None,
    }
}

/// Copies itself, the shortcut in the Start menu, the entry under "Installed apps", starting with Windows, and what other apps start
/// (`tools\Windfall.Mcp.exe` in the data folder: the same program under that name). Takes over from 0.17 (Velopack): asks the old one to end,
/// keeps everything in the data folder, takes the old program away. What fails half way is put back as it was. Gives the program that is to be started
/// now; the caller starts it with [`start_after_me`] and ends, so that what cannot be taken away while it runs (this very file, in [`Here::OldPlace`]) is taken away by
/// [`is_well`] of the new one. Who had switched "start with Windows" off keeps it off. A build without WINDFALL_TRIAL is not installed; with it, it is under that name.
pub fn install(each: &mut dyn FnMut(f32)) -> Result<PathBuf, String> { Places::real().install(each) }
/// Starts the program that takes over from this one: it waits in [`only_one`] until this one has ended, for ten seconds at most, instead of finding it still there and going away.
pub fn start_after_me(program: &Path, with: &[&str]) -> Result<(), String> { run::start(program, with, &[(run::AFTER, std::process::id().to_string())], &[]).map(|_| ()) }
/// Takes away all of it, also those that run (they are asked first), and of the data what is large and can be fetched again: only `….json` and `macros` stay.
/// `all`: also settings and what was kept. Never `%USERPROFILE%\Windfall`, where what was made for the person lies. The caller has taken us out of other AI apps before
/// (`wf_door::link`), writes nothing to the log afterwards (that would make the folder again), and may stand there as long as it likes: the program's own file goes when it ends.
pub fn remove(all: bool) -> Result<(), String> { Places::real().remove(all) }

/// The names are those of 0.17, so that the two never run together. Another one makes the first show itself and ends.
/// `quietly`: started with Windows or by another program, so that the first one does not show itself for it.
/// 0.17 that still runs, from wherever it was started, is closed and makes way; from a build folder it is left alone.
pub fn only_one(quietly: bool) -> Start { Places::real().only_one(quietly) }
/// The same for the page that installs, under a name of its own: two of them would fetch into the same files, and install over each other.
pub fn only_page() -> Start { one::only_one(&one::Names::new(&format!("{}-page", files::trial())), false, None) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Starts { On, Off, /** Switched off in Windows' own settings: only the person can switch it on there. */ OffInWindows }
pub fn with_windows() -> Starts { Places::real().with_windows() }
/// Gives what holds afterwards: `OffInWindows` when it was asked for and Windows' own switch is off.
pub fn set_with_windows(on: bool) -> Result<Starts, String> { Places::real().set_with_windows(on) }

/// A new version. What the web address says is only believed when it is signed with the key whose other half is in this program (ECDSA P-256). The
/// signature is over the bytes of the file as it lies there, which holds version, address, size, sum (SHA-256) and channel together, and is looked at
/// before a word of it is read. Only `https`, also after being sent on. Versions are compared number by number (0.18.10 is after 0.18.9), and one that
/// is not greater than this is none, so that nobody can hand us an old one.
#[derive(Debug, Clone, Default)]
pub struct New { pub version: String, /** "stable" or "early", as the person has set it. */ pub channel: String, pub from: String, pub bytes: u64, pub sum: String }
/// `at` is where the word about new versions lies: `<at>/<channel>.json` {version, url, bytes, sha256 (small hex), channel}, and beside it `<channel>.json.sig`, base64
/// of the 64 bytes (r and s) of ECDSA P-256 over the SHA-256 of that file; `tools/sign.mjs` writes both. The public half is [`KEY`], base64 of x and y. 0.17's place on GitHub
/// is `https://github.com/linkoinsight/windfall/releases/latest/download`. None when this
/// is the newest, when the newest is one that did not stand here before ([`fetch`], [`put_in_place`], [`went_back`]), and always unless [`Here::Installed`].
pub fn look_for_new(at: &str, channel: &str, stop: &Stop) -> Result<Option<New>, String> { Places::real().look_for_new(at, channel, stop) }
/// Fetches it into our own folder beside the running one, and goes on where it was broken off. Size and sum are right before anything of it is run; then it is tried
/// (`--are-you-well` has to write its version and end with 0 within 30 s; it shows nothing and opens nothing of the person's). One that is there already is only looked at
/// again. One that cannot run here, or that a virus scanner takes away, is not fetched a second time.
pub fn fetch(n: &New, stop: &Stop) -> Result<PathBuf, String> { Places::real().fetch(n, stop) }
/// Puts it in place, lets go of `only`, starts it with these arguments, and stays (without window, ear or hooks) until it has called [`is_well`]:
/// 15 s at most. The sum is reckoned once more just before. The word that it is well comes
/// through an event without a name that only the new process inherits (its number in `WINDFALL_WELL`). One that ends before or never does is taken away again, the old one is put back and started, and that version is not tried a
/// second time (one that was only too slow is, once: it may have been the computer). Whatever comes out, also when nothing could be changed, one of the two has been started, and the caller ends after it. The caller has closed the leaf, the ear, the hooks, the worker and the door before.
pub fn put_in_place(only: Only, n: &New, new: &Path, with: &[&str]) -> Result<(), String> { Places::real().put_in_place(only, n, new, with) }
/// Called once everything stands: the leaf is there and a worker has answered. Tells the one that waits, puts the program for other apps
/// (`tools\Windfall.Mcp.exe`) in its new version by renaming the old one away, since it may be running, and does what an installation or update that was broken off had left to do;
/// takes 0.17 away when it is still there. The version before stays where it is. Quick when there is nothing to do, and seconds when there is: on a thread beside.
pub fn is_well() { Places::real().is_well() }
/// Called a minute later, on a thread beside: takes away the note of [`went_back`], the version before, and what 0.17 or an older one left behind and could not take away
/// while it ran. Neither this nor [`is_well`] nor [`left`] does anything once this process has given the program away ([`put_in_place`], [`remove`], [`went_back`]): its clocks may go on.
pub fn stays_well() { Places::real().stays_well() }
/// Right after [`only_one`] has said that this is the first (another one started beside it must not count as a start): this version has fallen over in its first minute twice in a row and the one before it is still there, with the sum
/// that was noted when it was put aside (a broken file is not run; against a program of the same person that writes in our folder no sum helps, since
/// it could change this one as well). Then that one is put back and started (it waits until this one has ended), this version is not fetched again, and `true` tells the caller to end at
/// once. Else it notes that a start has begun; [`stays_well`] takes the note away, and [`left`] too.
pub fn went_back(_only: &Only) -> bool { Places::real().went_back() }
/// The program ends because it was asked to: by the person, by Windows, by an installer.
pub fn left() { Places::real().left() }

/// Every place there is. A trial gives others, so that nothing of the person's is touched.
#[doc(hidden)]
#[derive(Clone)]
pub struct Places {
    /// Our own folder.
    pub program: PathBuf,
    /// 0.17's.
    pub old: PathBuf,
    pub data: PathBuf,
    /// A folder with `menu`, `desktop` and `pinned` in place of the person's own.
    pub shell: Option<PathBuf>,
    pub registry: Registry,
    /// Goes after every name.
    pub mark: String,
    pub me: PathBuf,
    pub version: String,
    pub key: String,
    /// So long a new version has for saying that it is well.
    pub patience: Duration,
}
impl Places {
    pub fn real() -> Places {
        let (local, mark, me) = (files::local(), files::trial(), std::env::current_exe().unwrap_or_default());
        let registry = Registry::of_person();
        let old = Places::old_home(&me, &registry, mark).unwrap_or_else(|| local.join(format!("{}{mark}", put::OLD_NAME)));
        Places { program: local.join("Programs").join(format!("Windfall{mark}")), old, data: files::home().to_path_buf(), shell: None, registry, mark: mark.into(), me, version: version().into(), key: KEY.into(), patience: Duration::from_secs(15) }
    }
    /// 0.17 can have been installed in a folder of the person's own choice. Where we lie in it, that is known by what lies beside us; else its own entry says where it is.
    #[doc(hidden)]
    pub fn old_home(me: &Path, registry: &Registry, mark: &str) -> Option<PathBuf> {
        let is = |p: &Path| p.is_absolute() && p.join("Update.exe").is_file();
        let ours = me.parent().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("current"))).and_then(Path::parent).filter(|p| is(p)).map(Path::to_path_buf);
        ours.or_else(|| registry.text(&format!("{}\\{}{mark}", put::UNINSTALL, put::OLD_NAME), "InstallLocation").map(PathBuf::from).filter(|p| is(p) && p.join("current").is_dir()))
    }
    pub fn here(&self) -> Here {
        if self.shell.is_none() && store::is_ours() { return Here::Store; }
        if self.shell.is_none() && (!self.mark.is_empty() || self.me.ancestors().skip(1).take(2).any(|d| d.join(".fingerprint").is_dir())) { return Here::Trial; }
        // The person may have chosen the very folder for 0.17 that ours goes to.
        if is_in(&self.me, &self.old.join("current")) { return Here::OldPlace; }
        if is_in(&self.me, &self.program) || same(&self.me, &self.tool()) || same(&self.me, &self.now()) { Here::Installed } else if is_in(&self.me, &self.old) { Here::OldPlace } else { Here::Loose }
    }
    /// See [`only_one`].
    pub fn only_one(&self, quietly: bool) -> Start {
        let make_way = || self.end_those_before();
        one::only_one(&one::Names::new(&self.mark), quietly, if self.here() == Here::Trial { None } else { Some(&make_way) })
    }
}

fn plain(p: &Path) -> String { let s = p.to_string_lossy().replace('/', "\\").to_lowercase(); s.strip_prefix(r"\\?\").unwrap_or(&s).trim_end_matches('\\').to_string() }
/// Below that folder, by the names alone.
fn is_in(p: &Path, folder: &Path) -> bool { let f = plain(folder); !f.is_empty() && plain(p).strip_prefix(&f).is_some_and(|r| r.starts_with('\\')) }
/// That folder and what is below it, or that file.
fn is_at(p: &Path, place: &Path) -> bool { is_in(p, place) || plain(p) == plain(place) }
/// The same file or folder, also by way of a link, a short name or another drive letter.
fn same(a: &Path, b: &Path) -> bool { plain(a) == plain(b) || a.file_name().map(|n| n.to_ascii_lowercase()) == b.file_name().map(|n| n.to_ascii_lowercase()) && std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b) }

/// "0.18.10". Nothing but numbers and points, or it is no version.
fn version_parts(v: &str) -> Option<Vec<u32>> {
    let p: Vec<u32> = v.split('.').map(|p| if p.is_empty() || p.len() > 9 || !p.bytes().all(|c| c.is_ascii_digit()) { None } else { p.parse().ok() }).collect::<Option<_>>()?;
    (2..=4).contains(&p.len()).then_some(p)
}
fn is_after(a: &str, b: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (version_parts(a), version_parts(b)) else { return false };
    a.resize(4, 0);
    b.resize(4, 0);
    a > b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_number_by_number() {
        let after = |a, b| is_after(a, b);
        assert_eq!([after("0.18.10", "0.18.9"), after("0.18.9", "0.18.10"), after("0.18", "0.18.0"), after("1.0", "0.99.99"), after("0.18.1-beta", "0.18.0"), after("", "0.1"), after("0.18.1 ", "0.18.0"), after("0.99999999999", "0.1"), after("٣.1", "0.1")], [true, false, false, true, false, false, false, false, false]);
    }
    #[test]
    fn places_by_their_names() {
        let p = Path::new(r"C:\Users\Åsa\AppData\Local\Programs\Windfall");
        assert!(is_in(Path::new(r"c:\users\åsa\appdata\local\programs\windfall\Windfall.exe"), p) && is_in(Path::new(r"\\?\C:\Users\Åsa\AppData\Local\Programs\Windfall\a\b"), p));
        assert!(!is_in(p, p) && !is_in(Path::new(r"C:\Users\Åsa\AppData\Local\Programs\Windfall2\x"), p) && !is_in(p, Path::new("")));
    }
}
