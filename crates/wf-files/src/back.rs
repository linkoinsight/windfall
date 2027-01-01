//! Putting back what a request changed. Each thing is looked at again just before, and is touched only when it is as it was left; so it can be
//! stopped or broken off anywhere and gone on with, and what is there already counts as done.
use crate::disk::{self, Found, Key};
use crate::notes::{self, Kind, Note, copy_of};
use crate::{Changed, bin, registry};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use wf_base::stop::Stop;

/// Why something was not put back. Nothing was done to it then.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /** It has been changed since, and that is somebody's work. What was in it before the request lies here. */ Newer(Option<PathBuf>),
    /** The same, and what was in it before the request lies beside it now, under this name. */ Beside(PathBuf),
    /** Something else is in its place. */ Taken,
    /** It is no longer where the request left it. */ Missing,
    /** These programs have it open, as far as Windows tells. */ Busy(Vec<String>),
    /** The disk or the other computer it is on is not there now: "E:\", "\\pc\share\". It can be put back when that is. */ Away(PathBuf),
    NoRoom,
    /** Nothing is known of what was there before. */ NoCopy,
    /** It is new, and the request took something away of which there is no copy: this may be all there is of it (moved to another disk, packed, converted). */ Only,
    /** It was in a window, and is put back there. */ OnScreen,
    Stopped,
    Other(String),
}
impl Why {
    /// Whether it may go another time.
    pub fn may_pass(&self) -> bool { matches!(self, Why::Busy(_) | Why::Away(_) | Why::NoRoom | Why::Stopped | Why::Other(_)) }
    /// The last two are what the shell says for the first and the second when it was to go to the recycle bin.
    fn from(e: &std::io::Error, p: &Path) -> Why { match disk::code(e) { 5 | 32 | 33 | 1175 | 1224 | 0x8027_0021 | 0x8027_0027 => Why::Busy(disk::who_has(p)), 39 | 112 => Why::NoRoom, 1223 | 995 => Why::Stopped, 80 | 183 => Why::Taken, _ => disk::away(p).map_or_else(|| Why::Other(disk::told(e, p)), Why::Away) } }
}
/// For the model and the log.
impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Why::Newer(None) => f.write_str("it has been changed since, so it was left as it is"),
            Why::Newer(Some(p)) => write!(f, "it has been changed since, so it was left as it is; what was in it before is kept for three days in {}", p.display()),
            Why::Beside(p) => write!(f, "it has been changed since, so it was left as it is; what was in it before is in {}", p.display()),
            Why::Taken => f.write_str("there is something else in its place now"),
            Why::Missing => f.write_str("it is no longer where it was left"),
            Why::Busy(w) if w.is_empty() => f.write_str("a program has it open, or it needs an administrator"),
            Why::Busy(w) => write!(f, "it is open in {}", w.join(" and ")),
            Why::Away(r) => write!(f, "{} is not there now, so nothing on it was looked at or changed: it can be undone when that is back", r.display()),
            Why::NoRoom => f.write_str("there is no room left on the disk"),
            Why::NoCopy => f.write_str("there is no copy of what was there before"),
            Why::Only => f.write_str("it was left where it is, for something else is gone and there is no copy of that: this may be all there is of it"),
            Why::OnScreen => f.write_str("it was done in a window and has to be taken back there"),
            Why::Stopped => f.write_str("stopped"),
            Why::Other(s) => f.write_str(s),
        }
    }
}

struct Undoing<'a> {
    place: &'a Path, stop: &'a Stop,
    /** A file that comes from a copy has another number than it had. */ keys: HashMap<Key, Key>,
    /** Folders whose files have all got new ones, for they came from another disk. */ renumbered: Vec<PathBuf>,
    /** Folders that were gone and that we have made again. */ made: Vec<PathBuf>,
    /** Which disks these places were on. */ disks: Disks, /** And of those that are not there now, where they begin. */ gone: Vec<PathBuf>,
    /** What was moved and could not come back: what was done to it before that cannot be taken back either. */ stuck: Vec<(PathBuf, Why)>, /** The same for what the registry holds. */ values: Vec<String>,
    /** Up to this step something may be all there is of a file that is gone: what others made by then is not taken away. */ lost_at: usize,
    /** Not all that was done was seen: what is taken away here may be all there is of something, and stays its three days. */ is_unsure: bool,
}
fn at(p: &Path) -> Option<Found> { disk::at(p).ok().flatten() }
/// By where a path begins, the numbers of the disks that were there when these notes were made. A letter goes to the next stick that is put in.
/// The disk that the notes lie on themselves is there, whatever they say: a folder on it may lead to another one.
#[derive(Default)]
pub(crate) struct Disks { known: HashMap<PathBuf, std::collections::HashSet<u32>>, own: Option<PathBuf> }
impl Disks {
    pub fn of<'a>(all: impl Iterator<Item = &'a Note>, place: &Path) -> Disks {
        let mut d = Disks { own: disk::root_of(place), ..Default::default() };
        for n in all.filter(|n| !matches!(n.kind, Kind::Value | Kind::Screen)) {
            let (from, to) = (disk::root_of(&n.path), disk::root_of(&n.now));
            // Broken off on its way to another disk: it has only its old number yet, and that says nothing about where it was to go.
            let is_on_its_way = n.was.is_none() && from != to;
            for (r, drive) in [(to.filter(|_| !is_on_its_way), n.key.drive), (from, n.was.map_or(n.key.drive, |w| w.key.drive))] { if drive != 0 && let Some(r) = r { d.known.entry(r).or_default().insert(drive); } }
        }
        d
    }
    /// Where the disk begins that is not there now, be it that nothing is there or another one. `drive` is what is known of what is there.
    pub fn away(&self, p: &Path, drive: Option<u32>) -> Option<PathBuf> {
        if drive.is_none() && let Some(r) = disk::away(p) { return Some(r); }
        let r = disk::root_of(p).filter(|r| self.own.as_ref() != Some(r))?;
        let known = self.known.get(&r)?;
        drive.or_else(|| disk::drive_of(p)).is_some_and(|d| !known.contains(&d)).then_some(r)
    }
}
fn no(p: &Path) -> impl Fn(std::io::Error) -> Why { move |e| Why::from(&e, p) }

impl Undoing<'_> {
    fn key(&self, mut k: Key) -> Key { for _ in 0..self.keys.len() { match self.keys.get(&k) { Some(n) if *n != k => k = *n, _ => break } } k }
    fn is_it(&self, f: &Found, n: &Note) -> bool { f.key == self.key(n.key) || (f.is_as(n.size, n.written) && self.renumbered.iter().any(|r| disk::is_in(&n.now, r))) || (f.is_folder && n.is_folder && self.made.iter().any(|m| disk::same(m, &n.now))) }
    fn is_same_now(&mut self, was: Key, p: &Path) { if let Some(f) = at(p) && f.key != was && was != Key::default() { self.keys.insert(was, f.key); } }
    /// The folder it goes into. One that is about to come back itself is waited for.
    fn up(&mut self, p: &Path, others: &[&Note]) -> Result<(), Why> {
        let Some(up) = p.parent() else { return Ok(()) };
        // What has that name now is another one, and goes from there first.
        if others.iter().any(|o| o.kind == Kind::Back && disk::is_in(up, &o.now) || matches!(o.kind, Kind::Folder | Kind::Back) && o.path != p && disk::is_in(up, &o.path)) { return Err(Why::Missing); }
        if at(up).is_some() { return Ok(()); }
        let gone: Vec<PathBuf> = up.ancestors().take_while(|a| at(a).is_none()).map(Path::to_path_buf).collect();
        std::fs::create_dir_all(disk::raw(up)).map_err(no(up))?;
        self.made.extend(gone);
        Ok(())
    }
    /// Before it is said that something is gone, is another one or was changed: whether that is so, or its disk is not there.
    fn here(&self, p: &Path, now: Option<&Found>) -> Result<(), Why> { self.disks.away(p, now.map(|f| f.key.drive)).map_or(Ok(()), |r| Err(Why::Away(r))) }
    /// Whether it is as the request left it, to the last byte. One that nobody can read at the moment is not taken for changed.
    fn is_so_in_it(&self, n: &Note) -> Result<bool, Why> {
        let Some(sum) = &n.sum else { return Ok(true) };
        if n.is_folder { return Ok(disk::sum_below(&n.now, self.stop).as_ref() == Some(sum)); }
        disk::sum_at(&n.now).map(|s| s.is_some_and(|s| s.1 == *sum)).map_err(no(&n.now))
    }
    /// What was kept is what is in the file: size and time alone are the same for a file and its copy.
    fn is_kept_in(&self, n: &Note, p: &Path) -> bool { n.kept.as_deref().and_then(copy_of).is_none_or(|c| at(&c.file).is_none() || c.is_in(p)) }
    /// The old contents, laid beside the place where they are to be.
    fn laid(&self, n: &Note, p: &Path) -> Result<PathBuf, Why> {
        let c = n.kept.as_deref().and_then(copy_of).ok_or(Why::NoCopy)?;
        if at(&c.file).is_none() { return Err(Why::NoCopy); }
        self.laid_as(n, p, disk::beside(p))
    }
    fn laid_as(&self, n: &Note, p: &Path, tmp: PathBuf) -> Result<PathBuf, Why> {
        let c = n.kept.as_deref().and_then(copy_of).ok_or(Why::NoCopy)?;
        let Some((from, long)) = c.part else {
            // Under a second name, so that the copy stays until the thing is done.
            if disk::link(&c.file, &tmp).is_err() { disk::copy(&c.file, &tmp, self.stop).map_err(no(p))?; }
            return Ok(tmp);
        };
        let laid = || -> std::io::Result<()> {
            let mut pack = std::fs::File::open(disk::raw(&c.file))?;
            pack.seek(SeekFrom::Start(from))?;
            let mut b = Vec::new();
            pack.take(long).read_to_end(&mut b)?;
            if b.len() as u64 != long { return Err(std::io::Error::from_raw_os_error(38)); }
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(disk::raw(&tmp))?;
            f.write_all(&b)?;
            set_written(&f, was(n).map_or(0, |(_, w)| w))?;
            f.sync_all()
        };
        laid().map_err(|e| { let _ = disk::delete(&tmp); Why::from(&e, p) })?;
        Ok(tmp)
    }
    /// The old contents as a file of the person's, beside the one that is newer: "Budget (earlier).xlsx". Never over anything, and not twice.
    fn beside(&self, n: &Note, p: &Path) -> Option<PathBuf> {
        // A copy of its own: with a second name for the kept one, whoever writes in it would write in both.
        let tmp = self.laid(n, p).ok()?;
        let own = disk::beside(p);
        let is = disk::copy(&tmp, &own, self.stop).is_ok();
        let _ = disk::delete(&tmp);
        let (stem, ending) = (p.file_stem()?.to_string_lossy().into_owned(), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
        let is_own = |t: &Path| copy_of(&own).is_some_and(|c| c.is_in(t));
        // No name is longer than 255 as Windows counts.
        let named = |more: String| { let mut room = 255usize.saturating_sub(more.encode_utf16().count() + ending.encode_utf16().count()); let stem: String = stem.chars().take_while(|c| { let fits = c.len_utf16() <= room; if fits { room -= c.len_utf16(); } fits }).collect(); p.with_file_name(format!("{stem}{more}{ending}")) };
        let to = if !is { None } else { (1..1000).map(|i| named(if i == 1 { " (earlier)".into() } else { format!(" (earlier {i})") })).find(|t| at(t).is_none() || is_own(t)) };
        let to = to.filter(|t| at(t).is_some() || disk::rename(&own, t).is_ok());
        let _ = disk::delete(&own);
        to
    }
    /// It has been changed since: what was in it before is laid beside it, and where that cannot be it is told where it lies.
    fn newer(&self, n: &Note, p: &Path) -> Why {
        if let Some(b) = self.beside(n, p) { return Why::Beside(b); }
        if self.stop.is_set() { return Why::Stopped; }
        let Some(c) = n.kept.as_deref().and_then(copy_of).filter(|c| at(&c.file).is_some()) else { return Why::Newer(None) };
        // Under a name of its own: one of many in one file nobody could find there, and it stays for as long as is said.
        Why::Newer(self.laid_as(n, p, self.place.join(format!("{}{}{}", notes::EARLIER_IS, disk::new_name(8), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()))).ok().or_else(|| c.part.is_none().then_some(c.file)))
    }
    /// The old contents in the place of the new ones. What the request had made of it stays with the copies for as long as those are kept.
    fn exchange(&self, p: &Path, f: &Found, tmp: &Path, written: i64) -> std::io::Result<()> {
        let out = self.place.join(format!("undone-{}", disk::new_name(8)));
        if f.links == 1 && at(self.place).is_some_and(|h| h.key.drive == f.key.drive) { return disk::patiently(self.stop, || disk::replace(p, tmp, &out)); }
        disk::copy(p, &out, self.stop)?;
        // One with several names is one file: written in, or the others would keep what is new.
        if f.links > 1 { return written_in(p, f, tmp, written); }
        disk::replace_known(p, tmp, &disk::beside(p), f, self.stop)
    }

    fn put(&mut self, n: &Note, others: &[&Note]) -> Result<(), Why> {
        self.put_it(n, others)?;
        // With the capitals it had: something else that was made there may be called "A" and not "a".
        if matches!(n.kind, Kind::Folder | Kind::Contents | Kind::Gone) { let now = disk::named(&n.path); if now != n.path && disk::same(&now, &n.path) { let _ = disk::rename(&now, &n.path); } }
        Ok(())
    }
    fn put_it(&mut self, n: &Note, others: &[&Note]) -> Result<(), Why> {
        match n.kind {
            Kind::Folder => match at(&n.path) { Some(f) if f.is_folder => { self.is_same_now(n.key, &n.path); Ok(()) } f => { self.here(&n.path, f.as_ref())?; if f.is_some() { return Err(Why::Taken); } self.up(&n.path, others)?; std::fs::create_dir(disk::raw(&n.path)).map_err(no(&n.path))?; self.is_same_now(n.key, &n.path); Ok(()) } },
            Kind::Back => {
                let (there, now, was) = (at(&n.path), at(&n.now), self.key(n.was.map_or(n.key, |w| w.key)));
                // On a disk where the number only says where a file stands, whatever has come there since has it too.
                let is_by_place = n.was.is_some_and(|w| w.key.drive == n.key.drive && w.key != n.key);
                let looks = |f: &Found| !is_by_place || (f.size, f.written) == (n.size, n.written);
                // And when it went to another disk, that it is back is only said of what looks as it did before it went.
                let is_back = |t: &Found| match n.was { Some(w) if w.key.drive != n.key.drive && t.key == was && disk::is_coarse(&n.path) => (t.size, t.written) == (w.size, w.written), _ => looks(t) };
                let Some(f) = now.filter(|f| n.key != Key::default() && self.is_it(f, n) && looks(f)) else { return if there.is_some_and(|t| (t.key == was || self.is_it(&t, n)) && is_back(&t)) { self.is_same_now(was, &n.path); Ok(()) } else { self.here(&n.now, now.as_ref())?; self.here(&n.path, there.as_ref())?; Err(Why::Missing) } };
                // What came from another disk does not go to whichever has its letter now.
                if n.was.is_some_and(|w| w.key.drive != n.key.drive) { self.here(&n.path, there.as_ref())?; }
                if let Some(t) = there && t.key != f.key {
                    // Broken off after the copy had come back whole.
                    if !f.is_folder && !t.is_folder && t.is_as(f.size, f.written) && disk::is_in(&n.now, self.place) { return Ok(()); }
                    return Err(Why::Taken);
                }
                self.up(&n.path, others)?;
                let is_other = disk::take_to(&n.now, &n.path, self.stop).map_err(|e| disk::away(&n.path).map_or_else(|| Why::from(&e, &n.now), Why::Away))?;
                if notes::is_in_bin(&n.now) { bin::is_out(&n.now); }
                self.is_same_now(was, &n.path);
                if f.is_folder && (is_other || was != f.key) { self.renumbered.push(n.path.clone()); }
                Ok(())
            }
            Kind::New => if let Some(f) = self.is_as_made(n)? { self.away(&n.now, &f, None) } else { Ok(()) },
            Kind::Contents => {
                let p = &n.now;
                let (size, written) = was(n).ok_or(Why::NoCopy)?;
                let old = n.was.map_or(n.key, |w| w.key);
                let now = at(p);
                self.here(p, now.as_ref())?;
                match &now {
                    // It has been put back before.
                    Some(f) if !f.is_folder && f.is_as(size, written) && self.is_kept_in(n, p) => { self.is_same_now(old, p); return Ok(()); }
                    Some(f) if f.is_folder => return Err(Why::Taken),
                    Some(f) if !f.is_as(n.size, n.written) || !self.is_so_in_it(n)? => return Err(self.newer(n, p)),
                    _ => {}
                }
                self.up(p, others)?;
                let tmp = self.laid(n, p)?;
                let done = match &now {
                    None => disk::rename(&tmp, p).map_err(no(p)),
                    Some(f) => self.exchange(p, f, &tmp, written).map_err(no(p)),
                };
                if at(&tmp).is_some() { let _ = disk::delete(&tmp); }
                done?;
                self.is_same_now(old, p);
                Ok(())
            }
            Kind::Gone => {
                let p = &n.now;
                let (size, written) = was(n).ok_or(Why::NoCopy)?;
                match at(p) { Some(f) if !f.is_folder && f.is_as(size, written) && self.is_kept_in(n, p) => {} f => { self.here(p, f.as_ref())?; if f.is_some() { return Err(Why::Taken); } self.up(p, others)?; let tmp = self.laid(n, p)?; disk::rename(&tmp, p).map_err(|e| { let _ = disk::delete(&tmp); Why::from(&e, p) })?; } }
                self.is_same_now(n.key, p);
                Ok(())
            }
            Kind::Value => {
                let (path, name) = (n.path.to_string_lossy(), n.more.get("Name").text());
                let (old, new) = (notes::read_value(n.more.get("Old")), notes::read_value(n.more.get("New")));
                let now = registry::get(&path, name).map_err(Why::Other)?;
                if now != old { if now != new { return Err(Why::Newer(None)); } registry::put(&path, name, old.as_ref()).map_err(Why::Other)?; }
                for k in n.more.get("Made").list().iter().rev() { registry::drop_empty(k.text()); }
                Ok(())
            }
            Kind::Screen => Err(Why::OnScreen),
        }
    }
    /// None when it is gone already.
    fn is_as_made(&self, n: &Note) -> Result<Option<Found>, Why> {
        let newer = |f: &Found| self.here(&n.now, Some(f)).err().unwrap_or(Why::Newer(None));
        // Gone is only what can be looked for and is not there.
        let Some(f) = disk::at(&n.now).map_err(no(&n.now))? else { self.here(&n.now, None)?; return Ok(None) };
        // By another number it is still what was made when all that is in it says so: an earlier undoing may have copied it back there from another disk. But not
        // when that is another disk now.
        if n.key != Key::default() && !self.is_it(&f, n) && (f.key.drive != n.key.drive || f.is_folder || n.sum.is_none() || !f.is_as(n.size, n.written)) { return Err(newer(&f)); }
        let is_so = match &n.print { Some(p) => disk::print_of(&n.now, self.stop).ok_or(if self.stop.is_set() { Why::Stopped } else { Why::Missing })? == *p, None => !f.is_folder && f.is_as(n.size, n.written) };
        if is_so && self.is_so_in_it(n)? { Ok(Some(f)) } else { Err(newer(&f)) }
    }
    /// A file too large to be copied that a command has moved to another disk is gone there and new here, and this one is all there is of it. So is one
    /// that was copied first and then thrown away, and one that was made into another and has its place now.
    fn may_be_all(&self, n: &Note) -> bool { n.kind == Kind::New && !n.is_own && self.lost_at > 0 && n.step <= self.lost_at }
    /// To the recycle bin; on a disk that has none, to the copies.
    fn away(&self, p: &Path, f: &Found, went: Option<bin::Went>) -> Result<(), Why> {
        let is_plain = !disk::is_far(p) && disk::long(p) < 248 && !f.is_link;
        match went.or_else(|| if is_plain { bin::put(&[p.to_path_buf()], self.stop).pop() } else { None }) { Some(Ok(to)) => return match disk::away(p).filter(|_| to.as_os_str().is_empty()) { Some(r) => Err(Why::Away(r)), None => Ok(()) }, Some(Err(Some(e))) => return Err(no(p)(e)), _ => {} }
        disk::take_to(p, &self.place.join(format!("{}{}", if self.is_unsure { notes::THEIRS_IS } else { "undone-" }, disk::new_name(8))), self.stop).map(|_| ()).map_err(no(p))
    }

    /// All that was done in one go. One can be in the way of another, and is gone the next time round.
    fn step(&mut self, all: &mut [Option<Note>], open: Vec<usize>, whys: &mut HashMap<usize, Why>, save: &mut dyn FnMut(&[Option<Note>])) {
        let mut aside = Vec::new();
        self.rounds(all, open, whys, save, &mut aside);
        // Whoever stepped aside for nothing gets its name back.
        for (tmp, from) in aside.into_iter().rev() {
            if at(&tmp).is_none() || at(&from).is_some() || disk::patiently(&Stop::new(), || disk::rename(&tmp, &from)).is_err() { continue; }
            for o in all.iter_mut().flatten() { along(o, &tmp, &from); }
            save(all);
        }
    }
    fn rounds(&mut self, all: &mut [Option<Note>], mut open: Vec<usize>, whys: &mut HashMap<usize, Why>, save: &mut dyn FnMut(&[Option<Note>]), aside: &mut Vec<(PathBuf, PathBuf)>) {
        open.sort_by_key(|&i| all[i].as_ref().map(|n| (n.kind, n.path.as_os_str().len())));
        while !open.is_empty() {
            let before = open.len();
            for kind in [Kind::Folder, Kind::Back, Kind::New, Kind::Contents, Kind::Gone, Kind::Value, Kind::Screen] {
                let its: Vec<usize> = open.iter().copied().filter(|&i| all[i].as_ref().is_some_and(|n| n.kind == kind)).collect();
                let mut went = if kind == Kind::New { let its: Vec<usize> = its.iter().copied().filter(|&i| !all[i].as_ref().is_some_and(|n| self.may_be_all(n))).collect(); self.as_one(all, &its) } else { HashMap::new() };
                for i in its {
                    let Some(n) = all[i].clone() else { continue };
                    let others: Vec<&Note> = open.iter().filter(|&&j| j != i).filter_map(|&j| all[j].as_ref()).filter(|o| matches!(o.kind, Kind::Folder | Kind::Back)).collect();
                    // What was moved and written in goes back first, unless it is gone: then it is made again where it was last, and goes back after that.
                    // What lies in a folder that is still to leave from there is not what was there, whatever it is called.
                    let waits = match kind { Kind::New => others.iter().any(|o| o.kind == Kind::Back && disk::is_in(&o.now, &n.now)), Kind::Contents => others.iter().any(|o| o.kind == Kind::Back && disk::same(&o.now, &n.now) && at(&o.now).is_some()), Kind::Folder | Kind::Back | Kind::Gone => others.iter().any(|o| o.kind == Kind::Back && disk::is_in(&n.path, &o.now)), _ => false };
                    // What stands there is what another step brought, however much it looks like what was there: that goes first.
                    let is_taken = matches!(kind, Kind::Back | Kind::Gone) && at(&n.path).is_some_and(|f| open.iter().filter(|&&j| j != i).filter_map(|&j| all[j].as_ref()).any(|o| o.kind != Kind::Folder && self.key(o.key) == f.key && disk::same(&o.now, &n.path)));
                    let done = if self.stop.is_set() { Err(Why::Stopped) } else if let Some(r) = self.gone.iter().find(|r| disk::is_in(&n.now, r) || disk::is_in(&n.path, r)) { Err(Why::Away(r.clone())) } else if waits { Err(Why::Missing) } else if is_taken { Err(Why::Taken) } else if let Some((_, w)) = self.stuck.iter().find(|(p, _)| disk::is_in(&n.now, p)) { Err(w.clone()) } else if kind == Kind::Value && self.values.contains(&value(&n)) { Err(Why::Newer(None)) } else if let Some(w) = went.remove(&i) { w } else if self.may_be_all(&n) && at(&n.now).is_some() { Err(Why::Only) } else { self.put(&n, &others) };
                    match done {
                        Ok(()) => {
                            all[i] = None;
                            open.retain(|&j| j != i);
                            whys.remove(&i);
                            // Everything in a folder has moved with it. What was gone was not in it.
                            if kind == Kind::Back { for &j in &open { if let Some(o) = &mut all[j] { along(o, &n.now, &n.path); } } }
                        }
                        Err(w) => {
                            if let Why::Away(r) = &w && !self.gone.contains(r) { self.gone.push(r.clone()); }
                            // What was done to the same value before that waits for it, or it would come to a stand half way.
                            if kind == Kind::Value { self.values.push(value(&n)); }
                            whys.insert(i, w);
                        }
                    }
                }
            }
            if open.len() < before { continue; }
            if self.stop.is_set() { return; }
            // Each waits for the next: one of them steps aside.
            if let Some((i, near)) = self.in_a_ring(all, &open) && let Some(n) = &all[i] {
                let (from, tmp) = (n.now.clone(), disk::beside(&near));
                for &j in &open { if let Some(o) = &mut all[j] { along(o, &from, &tmp); } }
                save(all);
                if disk::patiently(self.stop, || disk::rename(&from, &tmp)).is_ok() { if let (Some(n), Some(f)) = (&mut all[i], at(&tmp)) { n.key = f.key; } aside.push((tmp, from)); continue; }
                for &j in &open { if let Some(o) = &mut all[j] { along(o, &tmp, &from); } }
            }
            // Nothing helps the first kind any more, but the others may have waited for it.
            let Some(first) = open.first().and_then(|&i| all[i].as_ref()).map(|n| n.kind) else { return };
            for &i in &open { if let Some(n) = all[i].as_ref().filter(|n| n.kind == first && n.kind == Kind::Back) { self.stuck.push((n.path.clone(), whys.get(&i).cloned().unwrap_or(Why::Missing))); } }
            open.retain(|&i| all[i].as_ref().is_some_and(|n| n.kind != first));
        }
    }
    /// One that stands in the way of somebody whom it waits for itself, whoever is between them; and next to what it can step aside.
    fn in_a_ring(&self, all: &[Option<Note>], open: &[usize]) -> Option<(usize, PathBuf)> {
        let its = |i: usize| all.get(i).and_then(Option::as_ref);
        let (mut stands, mut comes): (HashMap<String, usize>, HashMap<String, usize>) = Default::default();
        for &i in open {
            let Some(n) = its(i).filter(|n| matches!(n.kind, Kind::Folder | Kind::Back)) else { continue };
            comes.insert(disk::fold(&n.path), i);
            if n.kind == Kind::Back && at(&n.now).is_some_and(|f| self.is_it(&f, n)) { stands.insert(disk::fold(&n.now), i); }
        }
        // What has to leave its place, or that of a folder it is to lie in; and the folders it is to lie in that are not back yet.
        let in_the_way = |i: usize| its(i).into_iter().flat_map(|n| n.path.ancestors()).filter_map(|a| stands.get(&disk::fold(a)).copied()).collect::<Vec<_>>();
        let waits_for = |i: usize| its(i).into_iter().flat_map(|n| n.path.ancestors().skip(1)).filter_map(|a| comes.get(&disk::fold(a)).copied()).chain(in_the_way(i)).collect::<Vec<_>>();
        for &i in open.iter().filter(|&&i| its(i).is_some_and(|n| comes.contains_key(&disk::fold(&n.path)))) {
            for k in in_the_way(i) {
                let (mut seen, mut next) = (std::collections::HashSet::from([k]), vec![k]);
                while let Some(j) = next.pop() { if j == i { return Some((k, its(k)?.now.clone())); } next.extend(waits_for(j).into_iter().filter(|&w| seen.insert(w))); }
            }
        }
        // It lies in something new that has its place, or that of a folder it is to lie in.
        let backs: Vec<(usize, &Note)> = open.iter().filter_map(|&i| Some((i, its(i).filter(|n| n.kind == Kind::Back)?))).collect();
        for k in open.iter().filter_map(|&k| its(k)).filter(|n| n.kind == Kind::New && n.is_folder) {
            if let Some((i, _)) = backs.iter().find(|(_, n)| disk::is_in(&n.path, &k.now) && disk::is_in(&n.now, &k.now) && at(&n.now).is_some_and(|f| self.is_it(&f, n))) { return Some((*i, k.now.clone())); }
        }
        None
    }
    /// Many new things go to the recycle bin in one go: that is as quick as one.
    fn as_one(&self, all: &[Option<Note>], its: &[usize]) -> HashMap<usize, Result<(), Why>> {
        let mut out = HashMap::new();
        if its.len() < 2 { return out; }
        let mut ready: Vec<(usize, PathBuf, Found)> = Vec::new();
        for &i in its {
            let Some(n) = &all[i] else { continue };
            if self.stop.is_set() || disk::long(&n.now) >= 248 || self.stuck.iter().any(|(p, _)| disk::is_in(&n.now, p)) || disk::is_far(&n.now) { continue; }
            match self.is_as_made(n) { Ok(Some(f)) if !f.is_link => ready.push((i, n.now.clone(), f)), Err(Why::Away(_)) => break, _ => {} }
        }
        let paths: Vec<PathBuf> = ready.iter().map(|r| r.1.clone()).collect();
        for ((i, p, f), w) in ready.into_iter().zip(bin::put(&paths, self.stop)) { let w = self.away(&p, &f, Some(w)); out.insert(i, w); }
        out
    }
}
fn value(n: &Note) -> String { format!("{}\\{}", n.now.display(), n.more.get("Name").text()).to_lowercase() }
/// What was in it, or is it, is called something else now.
fn along(n: &mut Note, from: &Path, to: &Path) {
    if matches!(n.kind, Kind::Gone | Kind::Folder | Kind::Value | Kind::Screen) || !disk::is_in(&n.now, from) { return; }
    n.now = disk::moved_along(&n.now, from, to);
    if n.kind != Kind::Back { n.path = n.now.clone(); }
}
/// As it was before: how large, and written in when.
pub(crate) fn was(n: &Note) -> Option<(i64, i64)> {
    if n.kind == Kind::Gone && n.size >= 0 && n.written > 0 { return Some((n.size, n.written)); }
    n.was.map(|w| (w.size, w.written)).or_else(|| at(&copy_of(n.kept.as_deref()?)?.file).map(|f| (f.size, f.written)))
}
fn set_written(f: &std::fs::File, written: i64) -> std::io::Result<()> {
    let Some(since) = u64::try_from(written - 116_444_736_000_000_000).ok().filter(|_| written > 0) else { return Ok(()) };
    f.set_modified(UNIX_EPOCH + Duration::new(since / 10_000_000, (since % 10_000_000) as u32 * 100))
}
fn written_in(p: &Path, now: &Found, from: &Path, written: i64) -> std::io::Result<()> {
    let mut old = std::fs::File::open(disk::raw(from))?;
    let mut f = disk::to_write(p, now)?;
    f.set_len(0)?;
    std::io::copy(&mut old, &mut f)?;
    set_written(&f, written)?;
    f.sync_all()
}

/// One thing by itself, for a request that takes back what it has just done.
pub(crate) fn put_back(n: &Note, place: &Path, stop: &Stop) -> Result<(), Why> { Undoing { place, stop, keys: HashMap::new(), renumbered: Vec::new(), made: Vec::new(), disks: Disks::default(), gone: Vec::new(), stuck: Vec::new(), values: Vec::new(), lost_at: 0, is_unsure: false }.put(n, &[]) }

/// Puts back what the request `id` changed, the last thing first, and tells for each what came of it. What has been changed since by somebody else is
/// left as it is. Whatever could not be done now and may go later stays for another try with the same `id`.
#[allow(clippy::type_complexity)]
pub fn undo(folder: &Path, id: &str, stop: &Stop) -> Result<Vec<(Changed, Result<(), Why>)>, String> {
    let first = notes::record(folder, id)?;
    // It was broken off, and what it did cannot be looked at now: nothing is touched, not even the folder of the notes, for its time tells when that was.
    if let Some(root) = first.away.clone() {
        let all: Vec<Changed> = first.told().changes;
        return Ok(if all.is_empty() { vec![Changed::Other(root.clone())] } else { all }.into_iter().map(|c| (c, Err(Why::Away(root.clone())))).collect());
    }
    let place = first.place;
    let held = notes::hold_for_undo(&place).map_err(|e| if disk::code(&e) == 32 { "that is being undone already".into() } else { disk::told(&e, &place) })?;
    let mut r = notes::record(folder, id)?;
    let mut told = notes::in_all(&r.notes, &place);
    // What came to nothing in the end is told of all the same when it stays lying there.
    let is_told: std::collections::HashSet<usize> = told.iter().flat_map(|t| t.1.iter().copied()).collect();
    let untold: Vec<(Changed, Vec<usize>)> = r.notes.iter().enumerate().filter(|(i, _)| !is_told.contains(i)).map(|(i, n)| (n.by_itself(&place), vec![i])).collect();
    let from = told.len();
    told.extend(untold);
    let mut all: Vec<Option<Note>> = std::mem::take(&mut r.notes).into_iter().map(Some).collect();
    let mut steps: Vec<usize> = all.iter().flatten().map(|n| n.step).collect();
    steps.sort_unstable();
    steps.dedup();
    let folders: Vec<PathBuf> = all.iter().flatten().filter(|n| !matches!(n.kind, Kind::Value | Kind::Screen)).flat_map(|n| [n.path.parent().map(Path::to_path_buf), n.now.parent().map(Path::to_path_buf)]).flatten().filter(|p| !p.as_os_str().is_empty() && !disk::is_in(p, &place) && !notes::is_in_bin(p)).collect();
    let is_unsure = r.is_blind || r.left_more > 0;
    let mut u = Undoing { place: &place, stop, keys: HashMap::new(), renumbered: Vec::new(), made: Vec::new(), disks: Disks::of(all.iter().flatten(), &place), gone: Vec::new(), stuck: Vec::new(), values: Vec::new(), lost_at: r.lost_at, is_unsure };
    let mut whys = HashMap::new();
    let mut save = |all: &[Option<Note>]| { let r = notes::Record { notes: all.iter().flatten().cloned().collect(), ..r.clone() }; let _ = r.write(); };
    for s in steps.into_iter().rev() { let its = (0..all.len()).filter(|&i| all[i].as_ref().is_some_and(|n| n.step == s)).collect(); u.step(&mut all, its, &mut whys, &mut save); }
    // With the numbers that things have now, for the next try.
    for n in all.iter_mut().flatten() { if let Some(f) = at(&n.now) && f.key != n.key && u.is_it(&f, n) { n.key = f.key; } if let Some(w) = &mut n.was { w.key = u.key(w.key); } }
    r.is_over = all.iter().enumerate().all(|(i, n)| n.is_none() || whys.get(&i).is_some_and(|w| !w.may_pass()));
    r.notes = all.iter().flatten().cloned().collect();
    r.tried = Some(wf_base::time::now());
    let written = r.write();
    notes::let_go(&place, held);
    if let Err(e) = written { wf_base::log::note("files", format!("what is left to undo could not be written down: code {}", disk::code(&e))); }
    bin::look_again(folders.iter().map(PathBuf::as_path));
    // Of the untold only what failed, and of that what lies in no other.
    let lies = |of: &[usize]| of.iter().find_map(|&i| all.get(i)?.as_ref()).map(|n| n.now.clone());
    let lying: Vec<PathBuf> = told[from..].iter().filter_map(|t| lies(&t.1)).collect();
    let mut at = 0;
    told.retain(|t| { at += 1; at <= from || lies(&t.1).is_some_and(|p| !lying.iter().any(|l| !disk::same(l, &p) && disk::is_in(&p, l))) });
    Ok(told.into_iter().map(|(c, of)| (c, of.iter().filter(|&&i| all.get(i).is_some_and(|n| n.is_some())).find_map(|i| whys.get(i)).map_or(Ok(()), |w| Err(w.clone())))).chain(r.left.iter().map(|c| (c.clone(), Err(Why::NoCopy)))).collect())
}
