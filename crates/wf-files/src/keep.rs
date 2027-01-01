//! Changing files so that nothing is lost: what was there is noted and kept before anything is done to it.
use crate::disk::{self, Found};
use crate::list::{meant_by, not_there};
use crate::notes::{self, Kind, Note, Notes, Record, away_of, value_json};
use crate::watch::{Ahead, Bare, Watch};
use crate::{Changed, Kept, back, bin, paths, registry};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::{obj, time};

type Done<T = ()> = Result<T, String>;
/// So much is copied at most where there is no recycle bin.
const COPIED: i64 = 512 << 20;
const STOPPED: &str = "stopped";
/// So long an act waits at most for what was in the files that it left to be summed up, and so long the end of a request does for what is left of that.
const SUMS: Duration = Duration::from_millis(3);
const SUMS_AT_THE_END: Duration = Duration::from_millis(700);

/// What came of what somebody else did in the folders that were watched.
#[derive(Debug, Clone, Default)]
pub struct Seen { /** It can be put back. */ pub kept: Vec<Changed>, /** Changed too, and nothing is known of how to put it back. All of it, however much. */ pub left: Vec<Changed>, /** Something more may have changed that nobody saw. */ pub is_blind: bool }
/// One that was named and cannot be stood for: `which` is the first file that is the reason, itself or one in it, and that is what the person is asked about.
#[derive(Debug, Clone, PartialEq)]
pub struct NotKept { pub named: PathBuf, pub which: PathBuf, pub why: Bare }

/// Keeps what was there before anything is changed. One for each request; what it holds is what "undo" takes back.
/// The folder and its format are those of 0.17 (`undo\`), so that what was kept there can still be put back.
pub struct Keep { root: PathBuf, place: PathBuf, title: String, at: f64, stop: Stop, notes: Option<Arc<Notes>>, list: Vec<Option<Note>>, left: Vec<Changed>, /** See [`Record::lost_at`]. */ lost_at: usize, is_blind: bool, step: usize, copies: Arc<AtomicUsize>, watch: Option<Watch>, ahead: Arc<Ahead>, /** Of these it is not written down yet what is in them; and what each is a copy of. */ unsummed: Vec<(usize, Option<PathBuf>)>, /** For those who look now not everything could be seen from the beginning. */ is_part_blind: bool, spare: fn(&Path) -> bool, is_ended: bool }

impl Keep {
    /// `folder` is `undo\`. Nothing is made on the disk until something is changed. Whatever takes long ends within 20 ms of the stop.
    pub fn begin(folder: &Path, title: &str, stop: &Stop) -> Keep {
        Keep { root: folder.into(), place: folder.join(disk::new_name(32)), title: title.into(), at: time::now(), stop: stop.clone(), notes: None, list: Vec::new(), left: Vec::new(), lost_at: 0, is_blind: false, step: 0, copies: Arc::default(), watch: None, ahead: Arc::default(), unsummed: Vec::new(), is_part_blind: false, spare: |_| false, is_ended: false }
    }
    /// What is never read ahead nor given a second name, for no copy of it should lie anywhere: what holds keys. It is asked by several threads at once,
    /// for each file. When a command changes such a one, that is told as changed without a copy. What the request writes itself is kept all the same.
    pub fn spare(&mut self, is: fn(&Path) -> bool) { self.spare = is; }
    /// The name it is taken back by ([`undo`]). Good from the first change on, also when the program ends in the middle.
    pub fn id(&self) -> String { self.place.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
    /// Nothing has been changed yet that could be put back.
    pub fn is_empty(&self) -> bool { self.list.iter().all(Option::is_none) }
    fn notes(&mut self) -> Done<Arc<Notes>> {
        if let Some(n) = &self.notes { return Ok(n.clone()); }
        let n = Arc::new(Notes::begin(&self.place, &self.title, self.at)?);
        self.notes = Some(n.clone());
        Ok(n)
    }
    /// Before it is done.
    fn plan(&mut self, n: Note, lasting: bool) -> Done<usize> { let no = self.list.len(); self.notes()?.note(no, &n, lasting)?; self.list.push(Some(n)); Ok(no) }
    /// The same thing once more, as it is about to be now.
    fn plan_again(&mut self, no: usize, lasting: bool, change: impl FnOnce(&mut Note)) -> Done {
        let notes = self.notes()?;
        let Some(Some(n)) = self.list.get_mut(no) else { return Err("the notes are broken".into()) };
        n.is_sure = false;
        change(n);
        notes.note(no, n, lasting)
    }
    fn sure(&mut self, no: usize, change: impl FnOnce(&mut Note)) {
        let (Some(Some(n)), Some(notes)) = (self.list.get_mut(no), &self.notes) else { return };
        change(n);
        (n.is_sure, n.beside, n.away) = (true, None, None);
        let _ = notes.note(no, n, false);
    }
    fn not(&mut self, no: usize) { if let Some(n) = self.list.get_mut(no) { *n = None; } if let Some(n) = &self.notes { n.not(no); } }
    fn known(&self, no: usize) -> Option<&Note> { self.list.get(no)?.as_ref() }

    fn full(&self, p: &Path) -> Done<PathBuf> {
        if self.stop.is_set() { return Err(STOPPED.into()); }
        let p = &disk::plain(p);
        let p = match p.to_str() { Some(s) if p.is_absolute() => paths::checked(paths::tidied(&s.replace('/', "\\")), s)?, Some(s) => paths::whole_path(s)?, None => p.into() };
        if disk::is_in(&p, &self.root) { return Err(format!("{} is where Windfall keeps what can be undone", p.display())); }
        // One that is switched off is not waited for longer than this.
        if disk::is_far(&p) {
            let it = p.clone();
            if disk::aside(&self.stop, Duration::from_secs(8), move |_| disk::at(&it).is_ok()).is_none() { return Err(if self.stop.is_set() { STOPPED.into() } else { format!("the computer that {} is on does not answer", p.display()) }); }
        }
        Ok(p)
    }
    /// To be changed.
    fn to_change(&self, p: &Path) -> Done<PathBuf> {
        let p = self.full(p)?;
        if is_own(&p, wf_base::files::home()) { return Err(format!("{} is Windfall's own, or holds it", p.display())); }
        Ok(p)
    }
    fn there(&self, p: &Path) -> Done<Option<Found>> { disk::at(p).map_err(|e| disk::told(&e, p)) }
    fn copy_name(&self) -> PathBuf { self.place.join(self.copies.fetch_add(1, Ordering::SeqCst).to_string()) }
    fn drive(&self) -> u32 { disk::at(&self.place).ok().flatten().map_or(0, |f| f.key.drive) }
    /// What is done here is not taken for the work of the one who is watched. What they did before it is noted first, so that the order holds.
    fn mine<T>(&mut self, act: impl FnOnce(&mut Keep) -> Done<T>) -> Done<T> {
        if self.watch.is_some() { self.take_in(); }
        self.step += 1;
        let done = act(self);
        self.sum_up(SUMS);
        if let Some(w) = &self.watch { w.forget(); }
        done
    }

    /// The whole file. The folders on the way to it are made.
    pub fn write(&mut self, path: &Path, bytes: &[u8]) -> Done { let p = self.to_change(path)?; self.mine(|k| k.write_in(&p, bytes)) }
    fn write_in(&mut self, p: &Path, bytes: &[u8]) -> Done {
        let Some(f) = self.there(p)? else {
            self.make(p.parent())?;
            let tmp = self.filled(p, bytes)?;
            return self.put_new(&tmp, p, Some(disk::sum_in(bytes)));
        };
        if f.is_link { let to = disk::behind(p).map_err(|e| disk::told(&e, p))?; return if disk::same(&to, p) { Err(format!("{} is a link that leads nowhere", p.display())) } else { self.write_in(&to, bytes) }; }
        let p = &disk::named(p);
        if f.is_folder { return Err(format!("{} is a folder", p.display())); }
        if f.is_read_only() { return Err(format!("{} is marked read-only, so somebody did not want it changed: write to another name, or ask", p.display())); }
        if f.size == bytes.len() as i64 && !f.is_away() && std::fs::read(disk::raw(p)).is_ok_and(|b| b == bytes) { return Ok(()); }
        // What this request made itself needs no second copy: taking it back leads to what was there before the first.
        let own = self.list.iter().rposition(|n| n.as_ref().is_some_and(|n| disk::same(&n.now, p) || disk::same(&n.path, p)))
            .filter(|&i| self.known(i).is_some_and(|n| matches!(n.kind, Kind::New | Kind::Contents) && !n.is_open && n.key == f.key && f.is_as(n.size, n.written)))
            // Moved there in the same step: that goes by the number of this very file.
            .filter(|&i| self.known(i).is_some_and(|n| !self.list.iter().flatten().any(|b| b.kind == Kind::Back && b.step == n.step && b.key == n.key)));
        // One that has several names is written in where it lies, or the other names would keep the old contents. The same where nothing new can be made.
        let tmp = if f.links > 1 { None } else { match self.filled(p, bytes) { Err(e) if e == STOPPED => return Err(e), t => t.ok() } };
        let new = tmp.as_deref().and_then(|t| disk::at(t).ok().flatten()).unwrap_or(Found { size: -1, ..Default::default() });
        // The old one goes in one stroke with the new one coming, and is the copy then. On another disk it is copied before.
        let is_moved = own.is_none() && tmp.is_some() && f.key.drive == self.drive();
        let kept = if own.is_some() { Ok(None) } else if is_moved { Ok(Some(self.copy_name())) } else { self.keep_file(p).map(Some) }.inspect_err(|_| forget(&tmp))?;
        let sum = Some(disk::sum_in(bytes));
        let as_new = |n: &mut Note| {
            (n.key, n.size, n.written, n.is_open, n.beside, n.sum) = (new.key, new.size, new.written, tmp.is_none(), tmp.clone(), sum.clone());
            if n.kind == Kind::New { n.print = Some(print_of_file(p, &new)); }
        };
        let before = own.and_then(|no| self.known(no).cloned());
        let kept_at = kept.clone();
        let no = match own {
            Some(no) => self.plan_again(no, true, as_new).map(|()| no),
            None => { let mut n = Note::new(Kind::Contents, p, p, self.step); (n.was, n.kept) = (Some(f.into()), kept); as_new(&mut n); self.plan(n, true) }
        }.inspect_err(|_| forget(&tmp))?;
        let done = match &tmp {
            Some(t) => match &kept_at { Some(k) if is_moved => disk::patiently(&self.stop, || disk::replace(p, t, k)), _ => { let out = self.beside(p); disk::replace_known(p, t, &out, &f, &self.stop) } },
            None => disk::to_write(p, &f).and_then(|mut w| { w.set_len(0)?; w.write_all(bytes)?; w.sync_all() }),
        };
        let now = self.there(p).ok().flatten();
        if let Err(e) = done {
            forget(&tmp);
            // Written in half: then it is a change like any other, and can be put back.
            if tmp.is_none() && now.is_some_and(|x| !x.is_as(f.size, f.written)) { self.close(no, now, None); return Err(disk::told(&e, p)); }
            match before { Some(b) => { if let Some(n) = &self.notes { let _ = n.note(no, &b, false); } if let Some(n) = self.list.get_mut(no) { *n = Some(b); } } None => self.not(no) }
            return Err(disk::told(&e, p));
        }
        self.close(no, now, sum);
        Ok(())
    }
    /// As it is now, that is how it was left. `sum` is of what is in it when that is known, else it is made later.
    fn close(&mut self, no: usize, now: Option<Found>, sum: Option<String>) {
        // And what was moved there in the same step is that now.
        if let (Some(n), Some(x)) = (self.known(no).cloned(), now) && n.key != x.key { for j in 0..self.list.len() { if self.known(j).is_some_and(|b| b.kind == Kind::Back && b.step == n.step && b.key == n.key && disk::same(&b.now, &n.now)) { self.sure(j, |b| b.key = x.key); } } }
        self.sure(no, |n| { if let Some(x) = now { (n.key, n.size, n.written) = (x.key, x.size, x.written); if n.kind == Kind::New { n.print = Some(print_of_file(&n.now, &x)); } } (n.is_open, n.is_own, n.sum) = (false, sum.is_some(), sum); });
        if self.known(no).is_some_and(|n| n.sum.is_none()) { self.unsummed.push((no, None)); }
    }
    /// What is in the files that were left as they are now, for as long as there is time. Read at once, by the one who left them so: a hand that did it
    /// beside would be in the way of the next command.
    fn sum_up(&mut self, most: Duration) {
        if self.unsummed.is_empty() { return; }
        let (from, mut all, mut later) = (Instant::now(), std::mem::take(&mut self.unsummed).into_iter(), Vec::new());
        while from.elapsed() < most && let Some((no, of)) = all.next() {
            let Some(mut n) = self.known(no).filter(|n| n.sum.is_none() && n.is_sure && !n.is_folder && !n.is_open).cloned() else { continue };
            // Whoever looks for viruses reads a new file as soon as somebody opens it: ten times as long as we do (measured: 9 ms for 1 MB), and from
            // another computer it is longer still. What it was copied from has been looked at, and is the same as long as it has the same size and time.
            let takes = |each: u32| Duration::from_nanos(if n.size > 64 << 20 { 2 << 20 } else { n.size.max(0) as u64 }) * if disk::is_far(&n.now) { 20 } else { each };
            let has_time = |each: u32| from.elapsed() + takes(each) <= most;
            if of.is_some() && !has_time(1) { later.push((no, of)); continue; }
            n.sum = of.and_then(|of| disk::sum_at(&of).ok().flatten()).filter(|(f, _)| f.is_as(n.size, n.written)).map(|(_, sum)| sum);
            // Somebody may still have it open for a moment.
            if n.sum.is_none() && (!has_time(10) || notes::summed(&mut n).is_err()) { later.push((no, None)); continue; }
            if let Some(sum) = n.sum { self.sure(no, |n| n.sum = Some(sum)); }
        }
        later.extend(all);
        self.unsummed = later;
    }
    /// A copy of what is in it now.
    fn keep_file(&mut self, p: &Path) -> Done<PathBuf> {
        self.notes()?;
        let kept = self.copy_name();
        disk::copy(p, &kept, &self.stop).map_err(|e| format!("nothing was done, for what is in it now could not be kept: {}", disk::told(&e, p)))?;
        let _ = disk::mark(&kept, 0x80);
        lasting(&kept);
        Ok(kept)
    }
    /// A name beside it for a moment, noted before it is used so that nothing stays lying there.
    fn beside(&mut self, p: &Path) -> PathBuf { let t = disk::beside(p); if let Ok(n) = self.notes() { let _ = n.line(&obj! { "Beside": t.to_string_lossy().into_owned() }, false); } t }
    /// Written whole, beside the place where it is to be.
    fn filled(&mut self, p: &Path, bytes: &[u8]) -> Done<PathBuf> {
        if self.stop.is_set() { return Err(STOPPED.into()); }
        let t = self.beside(p);
        std::fs::OpenOptions::new().write(true).create_new(true).open(disk::raw(&t)).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() }).map_err(|e| { let _ = disk::delete(&t); disk::told(&e, p) })?;
        Ok(t)
    }
    /// What lies ready beside it gets its name.
    fn put_new(&mut self, tmp: &Path, p: &Path, sum: Option<String>) -> Done {
        let ready = |k: &mut Keep| -> Done<usize> {
            let f = k.there(tmp)?.ok_or_else(|| format!("{} was taken away while it was being made", p.display()))?;
            let mut n = Note::new(Kind::New, p, p, k.step).left_as(&f);
            (n.print, n.beside, n.is_own, n.sum) = (Some(disk::print_of(tmp, &k.stop).ok_or(STOPPED)?), Some(tmp.into()), sum.is_some(), sum);
            k.plan(n, false)
        };
        let no = ready(self).inspect_err(|_| { let _ = disk::delete_all(tmp); })?;
        if let Err(e) = disk::patiently(&self.stop, || disk::rename(tmp, p)) { self.not(no); let _ = disk::delete_all(tmp); return Err(disk::told(&e, p)); }
        let key = self.number_now(p, disk::is_coarse(p));
        self.sure(no, |n| if let Some(k) = key { n.key = k; });
        self.unsummed.push((no, None));
        Ok(())
    }

    /// Where a disk is not of Windows' own kind (a stick with FAT) the number of a file is only where it stands in its folder: with another name or in
    /// another place it has another one. None where it stays the same.
    fn number_now(&self, p: &Path, is_coarse: bool) -> Option<disk::Key> { if is_coarse { disk::at(p).ok().flatten().map(|f| f.key) } else { None } }
    /// Makes one, and those it lies in. One that is there is fine.
    pub fn folder(&mut self, path: &Path) -> Done { let p = self.to_change(path)?; self.mine(|k| k.make(Some(&p)).map(|_| ())) }
    fn make(&mut self, folder: Option<&Path>) -> Done<Vec<usize>> {
        let (mut missing, mut p) = (Vec::new(), folder);
        while let Some(f) = p {
            match self.there(f)? { Some(x) if x.is_folder => break, Some(_) => return Err(format!("{} is a file, so nothing can be put in it", f.display())), None => missing.push(f) }
            p = f.parent();
        }
        if let (None, Some(top)) = (p, missing.last()) { return Err(format!("there is no {}", top.display())); }
        let mut made = Vec::new();
        for f in missing.into_iter().rev() {
            let mut n = Note::new(Kind::New, f, f, self.step);
            (n.is_folder, n.print) = (true, Some(disk::print(f, [(f, true, 0, 0)].into_iter())));
            let no = self.plan(n, false)?;
            if let Err(e) = std::fs::create_dir(disk::raw(f)) { self.not(no); self.unmake(&made); return Err(disk::told(&e, f)); }
            let key = self.there(f)?.unwrap_or_default().key;
            self.sure(no, |n| n.key = key);
            made.push(no);
        }
        Ok(made)
    }
    fn unmake(&mut self, made: &[usize]) { for &no in made.iter().rev() { if self.known(no).is_some_and(|n| disk::delete(&n.now).is_ok()) { self.not(no); } } }

    /// Where it is to be when `to` is a folder: in it, under its own name.
    fn target(&self, from: &Path, to: &Path, as_written: &Path) -> Done<PathBuf> {
        let is_folder = as_written.as_os_str().to_string_lossy().ends_with(['/', '\\']) || !disk::same(from, to) && self.there(to)?.is_some_and(|t| t.is_folder && !t.is_link || t.is_link && to.is_dir());
        if !is_folder { return Ok(to.into()); }
        from.file_name().map(|n| to.join(n)).ok_or_else(|| format!("{} has no name", from.display()))
    }
    /// A name that is taken is an error, unless `over`: then what was there goes to the recycle bin. When `to` is a folder it is put in it.
    /// Tells where it is now.
    pub fn move_to(&mut self, from: &Path, to: &Path, over: bool) -> Done<PathBuf> {
        let (f, t) = (self.to_change(from)?, self.to_change(to)?);
        let t = self.target(&f, &t, to)?;
        let pair = [(f, t.clone())];
        self.mine(|k| k.shift(&pair, over))?;
        Ok(t)
    }
    /// Many at once, as one piece: all names are looked at first, those that stand in each other's way are led round, and it is done whole or not
    /// at all.
    pub fn move_all(&mut self, pairs: &[(PathBuf, PathBuf)], over: bool) -> Done {
        let sources: HashSet<String> = pairs.iter().map(|(f, _)| disk::fold(f)).collect();
        let all = pairs.iter().map(|(f, t)| { let (a, b) = (self.to_change(f)?, self.to_change(t)?); let b = if sources.contains(&disk::fold(&b)) { b } else { self.target(&a, &b, t)? }; Ok((a, b)) }).collect::<Done<Vec<_>>>()?;
        self.mine(|k| k.shift(&all, over))
    }
    /// Everything is looked at before anything is touched: gives the files as they are, and what stands in the way.
    #[allow(clippy::type_complexity)]
    fn checked(&self, pairs: &[(PathBuf, PathBuf)], over: bool) -> Done<(Vec<Found>, Vec<(PathBuf, Found)>)> {
        let mut found = Vec::new();
        let (mut by_from, mut by_to) = (HashSet::new(), HashSet::new());
        for (from, to) in pairs {
            found.push(self.there(from)?.ok_or_else(|| not_there(from))?);
            if paths::is_whole_place(from) { return Err(format!("{} is one of the main folders of this computer and is not moved: name what is in it", from.display())); }
            if disk::is_in(to, from) && !disk::same(to, from) { return Err(format!("{} cannot be moved into itself", from.display())); }
            if !by_from.insert(disk::fold(from)) { return Err(format!("{} is named twice: nothing was moved", from.display())); }
            if !by_to.insert(disk::fold(to)) { return Err(format!("two would be called {}: nothing was moved", to.display())); }
        }
        let (mut taken, mut away) = (Vec::new(), Vec::new());
        for (from, to) in pairs {
            if let Some(up) = from.ancestors().skip(1).chain(to.ancestors().skip(1)).find(|up| by_from.contains(&disk::fold(up))) { return Err(format!("{} is moved too, and {} has to do with what is in it: do that in two goes", up.display(), from.display())); }
            if !by_from.contains(&disk::fold(to)) && let Some(t) = self.there(to)? { if over { away.push((to.clone(), t)); } else { taken.push(to.display().to_string()); } }
        }
        let n = taken.len();
        if n == 0 { return Ok((found, away)); }
        taken.truncate(5);
        Err(format!("nothing was moved, for there is already something called {}{}. With over: true it is replaced, and what was there goes to the recycle bin", taken.join(", "), if n > 5 { format!(" and {} more", n - 5) } else { String::new() }))
    }
    fn shift(&mut self, pairs: &[(PathBuf, PathBuf)], over: bool) -> Done {
        let pairs: Vec<(PathBuf, PathBuf)> = pairs.iter().map(|(a, b)| (disk::named(a), b.clone())).filter(|(a, b)| a != b).collect();
        let (found, away) = self.checked(&pairs, over)?;
        // What was made on the way is taken away again when it comes to nothing.
        let (mut made, mut cleared, mut done, mut base) = (Vec::new(), Vec::new(), Vec::new(), usize::MAX);
        let mut between: HashMap<usize, PathBuf> = HashMap::new();
        let mut coarse: HashMap<u32, bool> = HashMap::new();
        let went = (|| -> Done {
            let mut ups = HashSet::new();
            for up in pairs.iter().filter_map(|(_, to)| to.parent()) { if ups.insert(disk::fold(up)) { made.extend(self.make(Some(up))?); } }
            for (p, t) in &away { cleared.push(self.put_away(p, t)?); }
            // A line for each before the first of them is moved.
            base = self.list.len();
            for ((from, to), f) in pairs.iter().zip(&found) { self.plan(Note::new(Kind::Back, from, to, self.step).left_as(f), false)?; }
            for go in order(&pairs) {
                if self.stop.is_set() { return Err(STOPPED.into()); }
                let i = match go { Go::Aside(i) | Go::On(i) => i };
                let (from, to) = &pairs[i];
                if let Go::Aside(_) = go {
                    let tmp = disk::beside(from);
                    self.plan_again(base + i, false, |n| n.beside = Some(tmp.clone()))?;
                    disk::patiently(&self.stop, || disk::rename(from, &tmp)).map_err(|e| disk::told(&e, from))?;
                    between.insert(i, tmp);
                    continue;
                }
                let now = between.get(&i).unwrap_or(from).clone();
                match disk::patiently(&self.stop, || disk::rename(&now, to)) {
                    Ok(()) => { let is_coarse = *coarse.entry(found[i].key.drive).or_insert_with(|| disk::is_coarse(to)); let key = self.number_now(to, is_coarse); self.sure(base + i, |n| if let Some(k) = key.filter(|k| *k != n.key) { n.was = Some(notes::Was { key: n.key, size: n.size, written: n.written }); n.key = k; }); }
                    Err(e) if disk::code(&e) == 17 => self.carry(base + i, &now, to, &found[i])?,
                    Err(e) => return Err(disk::told(&e, if matches!(disk::code(&e), 80 | 183) { to } else { from })),
                }
                between.remove(&i);
                done.push(i);
            }
            Ok(())
        })();
        let Err(why) = went else { return Ok(()) };
        // Whole or not at all: back the way it came, the last one first.
        let quiet = Stop::new();
        let mut stuck = Vec::new();
        for &i in done.iter().rev() {
            let (from, to) = &pairs[i];
            if disk::patiently(&quiet, || disk::take_to(to, from, &quiet).map(|_| ())).is_ok() { self.not(base + i); } else { stuck.push(to.display().to_string()); }
        }
        for (i, tmp) in &between { if disk::patiently(&quiet, || disk::rename(tmp, &pairs[*i].0)).is_ok() { self.not(base + i); } else { stuck.push(tmp.display().to_string()); self.sure(base + i, |n| n.now = tmp.clone()); } }
        for no in base.min(self.list.len())..self.list.len() { if self.known(no).is_some_and(|n| !n.is_sure) { self.not(no); } }
        for &no in cleared.iter().rev() { self.take_back(no); }
        self.unmake(&made);
        Err(if !stuck.is_empty() { format!("{why}. These could not be put back and still have their new names: {}", stuck.join(", ")) } else if pairs.len() > 1 { format!("{why}. Nothing was moved") } else { why })
    }
    fn take_back(&mut self, no: usize) { if let Some(n) = self.known(no).cloned() && back::put_back(&n, &self.place, &Stop::new()).is_ok() { self.not(no); } }
    /// To another disk: copied whole, and only then the original goes.
    fn carry(&mut self, no: usize, from: &Path, to: &Path, f: &Found) -> Done {
        let tmp = self.beside(to);
        let copied = disk::copy_all(from, &tmp, &self.stop).map_err(|e| disk::told(&e, if matches!(disk::code(&e), 112 | 39 | 223) { to } else { from }))?;
        let drop = |k: &mut Keep, p: &Path, e: std::io::Error| { let _ = disk::delete_all(p); k.not(no); Err(disk::told(&e, from)) };
        let t = match disk::at(&tmp) { Ok(Some(t)) => t, _ => return drop(self, &tmp, disk::stopped()) };
        self.plan_again(no, true, |n| (n.key, n.size, n.written, n.was, n.beside) = (t.key, t.size, t.written, Some((*f).into()), Some(tmp.clone()))).inspect_err(|_| { let _ = disk::delete_all(&tmp); })?;
        if let Err(e) = disk::rename(&tmp, to) { return drop(self, &tmp, e); }
        let away = disk::beside(from);
        let _ = self.plan_again(no, false, |n| n.away = Some(away.clone()));
        if let Err(e) = disk::clear(from, &copied, &away, &self.stop) { return drop(self, to, e); }
        let key = self.number_now(to, disk::is_coarse(to));
        self.sure(no, |n| if let Some(k) = key { n.key = k; });
        Ok(())
    }

    /// Where the copy is. A folder is copied with everything in it; a link in it stays a link.
    pub fn copy(&mut self, from: &Path, to: &Path, over: bool) -> Done<PathBuf> {
        let (from, t) = (self.full(from)?, self.to_change(to)?);
        let to = self.target(&from, &t, to)?;
        self.mine(|k| {
            k.there(&from)?.ok_or_else(|| not_there(&from))?;
            if disk::same(&from, &to) { return Err(format!("{} would be copied onto itself: give the copy another name", from.display())); }
            if disk::is_in(&to, &from) { return Err(format!("{} cannot be copied into itself", from.display())); }
            let taken = k.there(&to)?;
            if taken.is_some() && !over { return Err(format!("nothing was copied, for there is already something called {}. With over: true it is replaced, and what was there goes to the recycle bin", to.display())); }
            k.make(to.parent())?;
            let tmp = k.beside(&to);
            disk::copy_all(&from, &tmp, &k.stop).map_err(|e| disk::told(&e, if matches!(disk::code(&e), 112 | 39 | 223) { &to } else { &from }))?;
            let cleared = taken.map(|t| k.put_away(&to, &t)).transpose().inspect_err(|_| { let _ = disk::delete_all(&tmp); })?;
            let done = k.put_new(&tmp, &to, None);
            if let (Ok(()), Some(new)) = (&done, k.unsummed.last_mut()) { new.1 = Some(from.clone()); }
            if let (Err(_), Some(no)) = (&done, cleared) { k.take_back(no); }
            done
        })?;
        Ok(to)
    }

    /// Something that takes its time to make (a zip, what comes out of one): `make` makes it under another name beside it, and when it is whole it gets
    /// its own. A folder that is there gets what was made added to it. What is in the way is an error, unless `over`: then it goes to the recycle bin.
    pub fn made(&mut self, to: &Path, over: bool, make: impl FnOnce(&Path, &Stop) -> Done) -> Done {
        let mut to = self.to_change(to)?;
        if self.there(&to)?.is_some_and(|f| f.is_link) { to = self.to_change(&disk::behind(&to).map_err(|e| disk::told(&e, &to))?)?; }
        self.mine(|k| {
            let there = k.there(&to)?;
            let into = there.filter(|f| f.is_folder).map(|_| to.join("x"));
            if there.is_some() && into.is_none() && !over { return Err(format!("nothing was done, for there is already something called {}. With over: true it is replaced, and what was there goes to the recycle bin", to.display())); }
            if into.is_none() { k.make(to.parent())?; }
            let tmp = k.beside(into.as_deref().unwrap_or(&to));
            let ready = make(&tmp, &k.stop).and_then(|()| k.there(&tmp)?.ok_or_else(|| format!("{} was not made", to.display())));
            let done = ready.and_then(|new| if into.is_some() { if new.is_folder { k.lay_in(&tmp, &to, over) } else { Err(format!("{} is a folder", to.display())) } } else { k.lay(&[(tmp.clone(), to.clone(), there)]) });
            let _ = disk::delete_all(&tmp);
            done
        })
    }
    /// What is in `from` is put into the folder `to`: whole where nothing is yet.
    fn lay_in(&mut self, from: &Path, to: &Path, over: bool) -> Done {
        let (mut all, mut open) = (Vec::new(), vec![(from.to_path_buf(), to.to_path_buf())]);
        while let Some((a, b)) = open.pop() {
            for e in std::fs::read_dir(disk::raw(&a)).map_err(|e| disk::told(&e, &a))?.flatten() {
                let (new, old) = (a.join(e.file_name()), b.join(e.file_name()));
                match self.there(&old)? { Some(f) if f.is_folder && !f.is_link && e.file_type().is_ok_and(|t| t.is_dir()) => open.push((new, old)), f => all.push((new, old, f)) }
            }
        }
        let taken: Vec<&Path> = all.iter().filter(|a| a.2.is_some()).map(|a| &*a.1).collect();
        if let Some(first) = taken.first().filter(|_| !over) { return Err(format!("nothing was done, for {}{} there already. With over: true they are replaced, and what was there goes to the recycle bin", first.display(), if taken.len() > 1 { format!(" and {} more are", taken.len() - 1) } else { " is".into() })); }
        self.lay(&all)
    }
    /// All of them or none.
    fn lay(&mut self, all: &[(PathBuf, PathBuf, Option<Found>)]) -> Done {
        let from = self.list.len();
        let done = all.iter().try_for_each(|(new, to, old)| { if let Some(f) = old { self.put_away(to, f)?; } self.put_new(new, to, None) });
        if done.is_err() { for no in (from..self.list.len()).rev() { self.take_back(no); } }
        done
    }

    /// To the recycle bin, and known by this request so that it can come back. On a disk without one a copy is kept, and when it is too large for
    /// that, nothing is done.
    pub fn remove(&mut self, path: &Path) -> Done {
        let p = self.to_change(path)?;
        self.mine(|k| {
            let f = k.there(&p)?.ok_or_else(|| not_there(&p))?;
            if paths::is_whole_place(&p) { return Err(format!("{} is one of the main folders of this computer and is not removed: name what is in it", p.display())); }
            k.put_away(&p, &f).map(|_| ())
        })
    }
    fn put_away(&mut self, p: &Path, f: &Found) -> Done<usize> {
        let p = &disk::named(p);
        self.notes()?;
        let is_ours = f.key.drive == self.drive();
        if !(f.is_link && is_ours) && !disk::is_far(p) && disk::long(p) < 248 {
            let no = self.plan(Note::new(Kind::Back, p, Path::new(""), self.step).left_as(f), false)?;
            // A second name for it, until it is known to have arrived: whatever Windows does with the first, its contents are not gone.
            let net = Some(self.copy_name()).filter(|to| is_ours && !f.is_folder && !f.is_away() && disk::link(p, to).is_ok());
            let went = bin::put(std::slice::from_ref(p), &self.stop).pop();
            let is_gone = !matches!(went, Some(Err(None)) | None) && disk::at(p).is_ok_and(|f| f.is_none());
            let now = match &went { Some(Ok(now)) if !now.as_os_str().is_empty() => Some(now.clone()), _ if is_gone => bin::find(p, f.key), _ => None };
            if let Some(now) = now { if let Some(n) = &net { let _ = disk::delete(n); } self.sure(no, |n| n.now = now); return Ok(no); }
            if is_gone && let Some(net) = net { self.sure(no, |n| n.now = net); return Ok(no); }
            if let Some(n) = &net { let _ = disk::delete(n); }
            match went {
                // It stays unsure, and is looked for by its number later on.
                Some(Ok(_)) => return Ok(no),
                Some(Err(None)) => self.not(no),
                // It may still go there: what came of it is looked at in the end.
                Some(Err(Some(e))) if disk::code(&e) == 1223 => return Err(STOPPED.into()),
                Some(Err(Some(e))) => { self.not(no); return Err(disk::told(&why_not(p).unwrap_or(e), p)); }
                None => return Err(STOPPED.into()),
            }
        }
        // There is no bin for it. On our own disk it moves in with the copies as it is.
        let to = self.copy_name();
        if is_ours {
            // On the disk before it is done: without this line nobody would know what lies there, and it would be swept away with the copies.
            let no = self.plan(Note::new(Kind::Back, p, &to, self.step).left_as(f), true)?;
            if let Err(e) = disk::patiently(&self.stop, || disk::rename(p, &to)) { self.not(no); return Err(disk::told(&e, p)); }
            self.sure(no, |_| {});
            return Ok(no);
        }
        let inside = if f.is_folder && !f.is_link { disk::all_in(p, 100_000, &self.stop).map_err(|e| disk::told(&e, p))? } else { Some(Vec::new()) };
        let Some(inside) = inside.filter(|i| i.iter().map(|i| i.size).sum::<i64>() + f.size <= COPIED) else { return Err(if self.stop.is_set() { STOPPED.into() } else { format!("{} is on a disk without a recycle bin and too large to keep a copy of, so it could not be had back: nothing was done", p.display()) }) };
        let copied = disk::copy_all(p, &to, &self.stop).map_err(|e| format!("nothing was done, for no copy could be kept: {}", disk::told(&e, p)))?;
        for i in inside.iter().filter(|i| !i.is_folder && !i.is_link) { lasting(&disk::moved_along(&i.path, p, &to)); }
        if !f.is_folder { lasting(&to); }
        let mut n = Note::new(Kind::Back, p, &to, self.step).left_as(&self.there(&to)?.unwrap_or_default());
        let away = disk::beside(p);
        (n.was, n.away) = (Some((*f).into()), Some(away.clone()));
        let no = self.plan(n, true)?;
        if let Err(e) = disk::clear(p, &copied, &away, &self.stop) {
            self.not(no);
            let _ = disk::delete_all(&to);
            return Err(disk::told(&e, p));
        }
        self.sure(no, |_| {});
        Ok(no)
    }

    /// None takes it away. The keys on the way are made. The kind that was there is kept when the value fits it; "hex:01ff" is bytes, a list is several
    /// texts, and "" is the unnamed value of the key.
    pub fn set_registry(&mut self, path: &str, name: &str, value: Option<&Json>) -> Done {
        if self.stop.is_set() { return Err(STOPPED.into()); }
        let (path, name) = (registry::plain(path)?, if name.eq_ignore_ascii_case("(default)") { "" } else { name });
        let old = registry::get(&path, name)?;
        let new = value.map(|v| registry::from_json(v, old.as_ref().map(|o| o.kind))).transpose()?;
        if old == new { return Ok(()); }
        self.step += 1;
        let made = if new.is_some() { registry::missing(&path) } else { Vec::new() };
        let mut n = Note::new(Kind::Value, Path::new(&path), Path::new(&path), self.step);
        n.more = obj! { "Name": name, "Old": value_json(old.as_ref()), "New": value_json(new.as_ref()), "Made": Json::List(made.into_iter().map(Json::from).collect()) };
        let no = self.plan(n, true)?;
        registry::put(&path, name, new.as_ref()).inspect_err(|_| self.not(no))?;
        self.sure(no, |_| {});
        Ok(())
    }

    /// The folder where the copies of this request are, for those who take one themselves (a workbook, through its program): see [`Keep::copied`].
    pub fn place(&mut self) -> Done<PathBuf> { self.notes()?; Ok(self.place.clone()) }
    /// `copy` holds what is in `of`, which is about to be changed by somebody else, now or later in this request. What it is like then is looked at in
    /// the end; when nothing came of it, nothing is kept.
    pub fn copied(&mut self, of: &Path, copy: &Path) -> Done {
        let of = disk::named(&self.to_change(of)?);
        let was = self.there(&of)?.ok_or_else(|| not_there(&of))?;
        if self.list.iter().flatten().any(|n| n.is_open && n.kind == Kind::Contents && disk::same(&n.now, &of)) { return Ok(()); }
        self.step += 1;
        let mut n = Note::new(Kind::Contents, &of, &of, self.step);
        (n.key, n.size, n.was, n.kept, n.is_open) = (was.key, -1, Some(was.into()), Some(copy.into()), true);
        self.plan(n, true).map(|_| ())
    }
    /// What was done by other hands and is known by the one who did it: what was on the screen, or a file that is new or was moved. For the contents of
    /// a file there has to be a copy ([`Keep::copied`]); without one it is told of as something that cannot be put back.
    pub fn note(&mut self, c: Changed) {
        self.step += 1;
        let at = |p: &Path| disk::at(p).ok().flatten();
        let n = match &c {
            Changed::Screen(s) => { let mut n = Note::new(Kind::Screen, Path::new(""), Path::new(""), self.step); n.more = Json::Str(s.clone()); Some(n) }
            Changed::New(p) => at(p).map(|f| { let mut n = Note::new(Kind::New, p, p, self.step).left_as(&f); n.print = disk::print_of(p, &self.stop); n }),
            Changed::Moved(a, b) => at(b).map(|f| Note::new(Kind::Back, a, b, self.step).left_as(&f)),
            _ => None,
        };
        match n { Some(mut n) => { n.is_sure = true; if let Ok(no) = self.plan(n, false) && matches!(c, Changed::New(_)) { self.unsummed.push((no, None)); self.sum_up(SUMS); } } None => self.lose(c) }
    }
    /// See [`Record::lost_at`].
    fn lost_up_to_now(&mut self) {
        if std::mem::replace(&mut self.lost_at, self.step) != self.step && let Ok(n) = self.notes() { let _ = n.line(&obj! { "LostAt": self.lost_at as i64 }, false); }
    }
    fn lose(&mut self, c: Changed) {
        if matches!(c, Changed::Gone(_)) { self.lost_up_to_now(); }
        if self.left.contains(&c) { return; }
        if let Ok(n) = self.notes() { let _ = n.line(&obj! { "Lost": notes::changed_json(&c) }, false); }
        self.left.push(c);
    }

    /// Before somebody else (a command, a program, the assistant's own step) works in these folders: afterwards [`Keep::seen`] tells what changed, and
    /// that too can be put back. What is in the files is read ahead: up to 8 MB of one and 256 MB of all, the newest first and 20,000 at most. That
    /// takes a tenth of a second for 2,000 files and is not waited for longer than 0.8 s where there are many; what was not had by the time somebody
    /// changed it stands in [`Kept::left`]. Name files too when it is known which: they come first.
    pub fn before(&mut self, folders: &[PathBuf]) { self.looks_at(folders, true); }
    /// The same without waiting until what is there has been read: [`Keep::not_kept`] tells of what is named whether it has been. The rest is read while the others work.
    pub fn before_soon(&mut self, folders: &[PathBuf]) { self.looks_at(folders, false); }
    fn looks_at(&mut self, folders: &[PathBuf], waits: bool) {
        if self.watch.is_some() { self.seen(); }
        let Ok(notes) = self.notes() else { self.is_part_blind = true; return };
        if self.ahead.is_stale() { self.ahead.close(); self.ahead = Arc::default(); }
        // One that is no path is not left out in silence.
        let what: Vec<PathBuf> = folders.iter().filter_map(|p| self.full(p).inspect_err(|_| self.is_part_blind = true).ok()).collect();
        self.watch = Some(Watch::begin(&what, &self.place, notes, self.copies.clone(), self.ahead.clone(), self.spare, waits, &self.stop));
    }
    /// Asked after [`Keep::before`], with paths that were handed to that too: which of them cannot be stood for. All the others are again
    /// where they are at this moment, and with what is in them now, when the request is undone, whatever is done to them. It only looks, and copies
    /// nothing. Stood for is a file that is copied to the last byte (a second name for it is no copy), what is not there yet, and a folder when that holds
    /// for every single file below it. The last name may
    /// be a pattern, as commands take them: `C:\x\*.tmp` is about what is called so in that folder or below it, and nothing else in there counts.
    /// When nobody looks (no [`Keep::before`], or it did not work) nothing is stood for.
    /// After a question that stood open for a while comes [`Keep::forget`], and then this is asked again.
    pub fn not_kept(&self, named: &[PathBuf]) -> Vec<NotKept> {
        named.iter().filter_map(|p| {
            // "photo [1].jpg" that is there is that one.
            let (from, name) = meant_by(&disk::plain(p)).filter(|_| !disk::at(&disk::plain(p)).is_ok_and(|f| f.is_some())).map_or_else(|| (p.clone(), None), |(up, n)| (up, Some(n)));
            let (which, why) = match (self.full(&from), &self.watch) { (Ok(at), Some(w)) => w.bare(&at, name.as_ref(), &self.stop)?, _ => (p.clone(), Bare::Unread) };
            Some(NotKept { named: p.clone(), which, why })
        }).collect()
    }
    /// What has changed since [`Keep::before`] was done by somebody else and not for this request (the person worked on while a question stood open):
    /// it is not taken back with it, and what is in those files now is what counts as before.
    pub fn forget(&mut self) { if let Some(w) = &self.watch { w.forget(); } }
    /// It is not done after all: nothing that has changed since [`Keep::before`] is this request's, and nobody looks any more.
    pub fn look_away(&mut self) {
        self.is_part_blind = false;
        if self.watch.take().is_some() && let Some(n) = &self.notes { let _ = n.line(&obj! { "Looked": true }, false); }
    }
    /// What has changed since then, also what cannot be put back: which that is stands in [`Kept::left`].
    pub fn seen(&mut self) -> Vec<Changed> { let s = self.seen_all(); s.kept.into_iter().chain(s.left).collect() }
    /// The same, told apart: what can be put back, what cannot, and whether there may be more.
    pub fn seen_all(&mut self) -> Seen {
        let from = (self.list.len(), self.left.len());
        let is_blind = self.take_in();
        (self.watch, self.is_part_blind) = (None, false);
        if let Some(n) = &self.notes { let _ = n.line(&obj! { "Looked": true }, false); }
        let new: Vec<Note> = self.list[from.0..].iter().flatten().cloned().collect();
        Seen { kept: notes::in_all(&new, &self.place).into_iter().map(|(c, _)| c).collect(), left: self.left[from.1..].to_vec(), is_blind }
    }
    /// Where something that is at `p` now was called what the notes of that step call it; or, the other way, where it is now. What is moved in one step
    /// is moved at the same time, and what lies deepest is meant.
    fn followed(&self, mut p: PathBuf, steps: std::ops::RangeInclusive<usize>, is_back: bool) -> PathBuf {
        let within = steps;
        let mut steps: std::collections::BTreeMap<usize, Vec<(&Path, &Path)>> = Default::default();
        for n in self.list.iter().flatten().filter(|n| within.contains(&n.step) && n.kind == Kind::Back && !n.is_put_away(&self.place)) { steps.entry(n.step).or_default().push(if is_back { (&n.now, &n.path) } else { (&n.path, &n.now) }); }
        let mut go = |s: &Vec<(&Path, &Path)>| if let Some((f, t)) = s.iter().filter(|m| disk::is_in(&p, m.0)).max_by_key(|m| m.0.as_os_str().len()) { p = disk::moved_along(&p, f, t); };
        if is_back { steps.values().rev().for_each(&mut go) } else { steps.values().for_each(&mut go) }
        p
    }
    /// The print of a new folder as undo will find it, when all that came after it has been taken back. What is in it by a note of the same step has
    /// gone by then too.
    fn print_then(&self, no: usize) -> Option<String> {
        let me = self.known(no)?;
        let mut later: std::collections::BTreeMap<usize, Vec<&Note>> = Default::default();
        for n in self.list.iter().flatten().filter(|n| n.step > me.step) { later.entry(n.step).or_default().push(n); }
        // What there is now of all that it has to do with.
        let now = |n: &Note| self.followed(n.now.clone(), n.step + 1..=self.step, false);
        let tops: Vec<PathBuf> = std::iter::once(now(me)).chain(later.values().flatten().filter(|n| n.kind == Kind::Back).map(|n| now(n))).collect();
        let mut all: HashMap<PathBuf, (bool, i64, i64)> = HashMap::new();
        for t in tops {
            let Some(f) = disk::at(&t).ok()? else { continue };
            if f.is_folder && !f.is_link { all.extend(disk::all_in(&t, 200_000, &Stop::new()).ok()??.into_iter().map(|i| (i.path, (i.is_folder, i.size, i.written)))); }
            all.insert(t, (f.is_folder, f.size, f.written));
        }
        let put = |all: &mut HashMap<PathBuf, _>, at: &Path, p: &Path, x| { all.retain(|q, _| !disk::same(q, at)); all.insert(p.into(), x); };
        for l in later.values().rev() {
            for n in l.iter().filter(|n| n.kind == Kind::Contents) { if let Some((size, written)) = back::was(n) { put(&mut all, &n.now, &n.now.with_file_name(n.path.file_name()?), (false, size, written)); } }
            all = all.into_iter().filter_map(|(p, x)| match l.iter().filter(|n| matches!(n.kind, Kind::Back | Kind::New) && disk::is_in(&p, &n.now)).max_by_key(|n| n.now.as_os_str().len()) {
                Some(n) if n.kind == Kind::New => None,
                Some(n) => Some((disk::moved_along(&p, &n.now, &n.path), x)),
                None => Some((p, x)),
            }).collect();
            for n in l { match (n.kind, back::was(n)) { (Kind::Folder, _) => put(&mut all, &n.path, &n.path, (true, 0, 0)), (Kind::Gone, Some((size, written))) => put(&mut all, &n.path, &n.path, (false, size, written)), _ => {} } }
        }
        let apart: Vec<&Path> = self.list.iter().flatten().filter(|n| n.step == me.step && matches!(n.kind, Kind::Back | Kind::New) && disk::is_in(&n.now, &me.now) && !disk::same(&n.now, &me.now)).map(|n| n.now.as_path()).collect();
        Some(disk::print(&me.now, all.iter().filter(|(p, _)| disk::is_in(p, &me.now) && !apart.iter().any(|a| disk::is_in(p, a))).map(|(p, x)| (p.as_path(), x.0, x.1, x.2))))
    }
    /// Changed or gone after this request had already changed or made it: taking back the first takes back both.
    /// What is gone has the name it had before the last step, and what was changed the one after it; what is looked for is older than that step.
    fn is_ours(&mut self, p: &Path, is_gone: bool, older: usize, again: &mut HashSet<usize>) -> bool {
        let mut at = (usize::MAX, p.to_path_buf());
        for no in (0..older).rev() {
            let Some(n) = self.known(no).filter(|n| matches!(n.kind, Kind::New | Kind::Contents | Kind::Back)) else { continue };
            if n.step != at.0 { at = (n.step, self.followed(p.to_path_buf(), n.step + 1..=self.step - is_gone as usize, true)); }
            // It left this place then, so what is there after that is another one.
            if n.kind == Kind::Back { if disk::is_in(&at.1, &n.path) && !disk::is_in(&at.1, &n.now) { return false; } continue; }
            if !disk::is_in(&at.1, &n.now) { continue; }
            let is_it = disk::same(&n.now, &at.1);
            if is_it { if !is_gone && let Ok(Some(f)) = disk::at(p) { self.close(no, Some(f), None); } return true; }
            if n.kind == Kind::New && n.is_folder { again.insert(no); return true; }
        }
        false
    }
    /// Tells whether something may have been missed.
    fn take_in(&mut self) -> bool {
        self.is_blind |= self.is_part_blind;
        let Some(w) = &self.watch else { return self.is_part_blind };
        let (mut events, mut copies, mut is_blind) = w.so_far();
        is_blind |= self.is_part_blind;
        // What was done on a stick that has been taken out since cannot be looked at. That is told, and it is not taken for gone.
        let (away, mut unseen, mut paths) = (w.away(), Vec::new(), HashSet::new());
        if !away.is_empty() {
            let is_away = |p: &Path| away.iter().any(|r| disk::is_in(p, r));
            is_blind = true;
            copies.retain(|c| !is_away(&c.path));
            events.retain(|e| { let is = is_away(&e.path); if is && let Some(c) = e.told() && paths.insert(e.path.clone()) { unseen.push(c); } !is });
        }
        self.is_blind |= is_blind;
        for c in unseen { self.lose(c); }
        // Where some of it was not told, the copies tell.
        if events.is_empty() && !(is_blind && !copies.is_empty()) { return is_blind; }
        self.step += 1;
        // Told also when it was stopped, for it has happened.
        let (new, left, lost) = crate::watch::come_to(&events, &copies, &self.place, self.step, &Stop::new());
        let used: HashSet<PathBuf> = new.iter().filter_map(|n| n.kept.clone()).collect();
        let older = self.list.len();
        for mut n in new { n.is_sure = true; if let Ok(no) = self.plan(n, false) { self.unsummed.push((no, None)); } }
        let mut again = HashSet::new();
        // What the request had made itself is no loss, unless that was all there was of something lost before: then what came of it is that now.
        let is_lost = |c: &Changed| matches!(c, Changed::Other(p) | Changed::Gone(p) if lost.contains(p));
        for l in left { let is_ours = match &l { Changed::Other(p) => self.is_ours(p, false, older, &mut again), Changed::Gone(p) => self.is_ours(p, true, older, &mut again), _ => false }; if is_lost(&l) && (!is_ours || self.lost_at > 0) { self.lost_up_to_now(); } if !is_ours { self.lose(l); } }
        for no in again { let print = self.print_then(no); self.sure(no, |n| n.print = print); }
        self.sum_up(SUMS);
        if let Some(w) = &self.watch { w.go_on(|k| used.contains(k)); }
        is_blind
    }

    #[cfg(test)]
    pub(crate) fn lost_at(&self) -> usize { self.lost_at }
    /// As if the program had ended at this moment.
    #[cfg(test)]
    pub(crate) fn broken_off(mut self) -> String { self.is_ended = true; self.watch = None; if let Some(n) = &self.notes { n.leave(); } self.id() }
    /// Written down, with its title and time. None when nothing was changed.
    pub fn end(mut self) -> Option<Kept> { self.finish() }
    fn finish(&mut self) -> Option<Kept> {
        if std::mem::replace(&mut self.is_ended, true) { return None; }
        if self.watch.is_some() { self.seen(); }
        self.ahead.close();
        self.sum_up(SUMS_AT_THE_END);
        let notes = self.notes.take()?;
        // The disk went away in the middle of something that we did there: how far that came can only be seen when it is back, and until then the notes stay.
        if away_of(self.list.iter().flatten().filter(|n| !n.is_sure || n.is_open), std::iter::empty(), &self.place).is_some() {
            notes.leave();
            let r = Record { title: self.title.clone(), at: self.at, place: self.place.clone(), notes: std::mem::take(&mut self.list).into_iter().flatten().collect(), left: std::mem::take(&mut self.left), lost_at: self.lost_at, is_blind: self.is_blind, ..Default::default() };
            return Some(r.told());
        }
        let list = std::mem::take(&mut self.list).into_iter().flatten().filter_map(|n| if n.is_sure || n.is_open { Some(n) } else { notes::settle(n, &self.place) }).filter_map(notes::closed).collect();
        let mut r = Record { title: self.title.clone(), at: self.at, place: self.place.clone(), notes: simpler(list, &self.stop).into_iter().map(coarse).collect(), left: std::mem::take(&mut self.left), lost_at: self.lost_at, is_blind: self.is_blind, ..Default::default() };
        r.notes.sort_by_key(|n| n.step);
        if r.notes.is_empty() && r.left.is_empty() { notes.end(&self.place); let _ = disk::delete_all(&self.place); return None; }
        // When it cannot be written down whole, the notes stay and are enough.
        match r.write() { Ok(()) => { notes.end(&self.place); r.sweep(); } Err(e) => wf_base::log::note("files", format!("what was done could not be written down: code {}", disk::code(&e))) }
        Some(r.told())
    }
}
impl Drop for Keep { fn drop(&mut self) { self.finish(); } }

/// Windfall's own home, what is in it, and a folder that holds it; but not the one in it where scripts have their files.
fn is_own(p: &Path, home: &Path) -> bool { disk::is_in(p, home) && !disk::is_in(p, &home.join("work")) || disk::is_in(home, p) }
#[test]
fn what_is_our_own() {
    let home = Path::new(r"C:\Users\somebody\AppData\Local\Windfall");
    for (p, is) in [(r"C:\Users\somebody\AppData\Local\Windfall", true), (r"c:\users\SOMEBODY\appdata\local\windfall\config.json", true), (r"C:\Users\somebody\AppData\Local", true), (r"C:\", true), (r"C:\Users\somebody\AppData\Local\Windfall\work", false), (r"C:\Users\somebody\AppData\Local\Windfall\work\a.txt", false), (r"C:\Users\somebody\AppData\Local\Windfall\workings", true), (r"C:\Users\somebody\AppData\Local\Windfall 2", false), (r"C:\Users\somebody\Documents\a.txt", false)] { assert_eq!(is_own(Path::new(p), home), is, "{p}"); }
}

fn forget(tmp: &Option<PathBuf>) { if let Some(t) = tmp { let _ = disk::delete(t); } }
fn print_of_file(p: &Path, f: &Found) -> String { disk::print(p, [(p, false, f.size, f.written)].into_iter()) }
/// On the disk itself, and not only on its way there.
fn lasting(p: &Path) { let _ = std::fs::OpenOptions::new().write(true).open(disk::raw(p)).and_then(|f| f.sync_all()); }
/// The shell has words of its own for why it did not go. Windows says it when it is asked for the same right.
fn why_not(p: &Path) -> Option<std::io::Error> { disk::open(p, 0x0001_0000, 0x0020_0000).err() }

pub(crate) enum Go { /** To a name in between, for it stands in a ring. */ Aside(usize), /** To where it is to be. */ On(usize) }
/// The order in which things can be moved that stand in each other's way: first the one whose place is free.
pub(crate) fn order(pairs: &[(PathBuf, PathBuf)]) -> Vec<Go> {
    let by_from: HashMap<String, usize> = pairs.iter().enumerate().map(|(i, (f, _))| (disk::fold(f), i)).collect();
    let by_to: HashMap<String, usize> = pairs.iter().enumerate().map(|(i, (_, t))| (disk::fold(t), i)).collect();
    let in_the_way = |i: usize| by_from.get(&disk::fold(&pairs[i].1)).copied().filter(|&j| j != i);
    let waits = |i: usize| by_to.get(&disk::fold(&pairs[i].0)).copied().filter(|&j| j != i);
    let (mut out, mut is_done, mut is_aside) = (Vec::new(), vec![false; pairs.len()], vec![false; pairs.len()]);
    let mut ready: Vec<usize> = (0..pairs.len()).rev().filter(|&i| in_the_way(i).is_none()).collect();
    let mut from = 0;
    loop {
        if let Some(i) = ready.pop() {
            out.push(Go::On(i));
            is_done[i] = true;
            // Its place is free now, unless it was already.
            if !is_aside[i] { ready.extend(waits(i)); }
        } else {
            while from < pairs.len() && (is_done[from] || is_aside[from]) { from += 1; }
            if from == pairs.len() { return out; }
            out.push(Go::Aside(from));
            is_aside[from] = true;
            ready.extend(waits(from));
        }
    }
}

/// A new folder on a disk with a coarse clock carries what is in all its files, when it is as it was left and that is not too much.
fn coarse(mut n: Note) -> Note {
    if n.kind == Kind::New && n.is_folder && n.sum.is_none() && disk::is_coarse(&n.now) && let Some(sum) = disk::sum_below(&n.now, &Stop::new()) && disk::print_of(&n.now, &Stop::new()) == n.print { n.sum = Some(sum); }
    n
}
/// What was made and taken away again by the same request was never there. What was made in a folder that was made is part of that folder.
fn simpler(mut all: Vec<Note>, stop: &Stop) -> Vec<Note> {
    let mut i = 0;
    while i < all.len() {
        let n = &all[i];
        let gone = if n.kind == Kind::New { all.iter().skip(i + 1).position(|b| b.kind == Kind::Back && b.key == n.key && b.path == n.now && notes::is_in_bin(&b.now)).map(|j| i + 1 + j) } else { None };
        if let Some(j) = gone {
            let top = n.now.clone();
            let is_within = |x: &Note| disk::is_in(&x.now, &top) || disk::is_in(&x.path, &top);
            if all[i..j].iter().all(|x| !is_within(x) || x.kind == Kind::New) {
                let mut at = 0;
                all.retain(|x| { at += 1; let me = at - 1; me != j && !((i..j).contains(&me) && is_within(x)) });
                continue;
            }
        }
        i += 1;
    }
    let folders: HashSet<String> = all.iter().filter(|n| n.kind == Kind::New && n.is_folder).map(|n| disk::fold(&n.now)).collect();
    let tops: Vec<usize> = (0..all.len()).filter(|&i| all[i].kind == Kind::New && all[i].is_folder && !all[i].now.ancestors().skip(1).any(|a| folders.contains(&disk::fold(a)))).collect();
    let mut drop = HashSet::new();
    for t in tops {
        let top = all[t].now.clone();
        let within: Vec<usize> = (0..all.len()).filter(|&i| i != t && (disk::is_in(&all[i].now, &top) || disk::is_in(&all[i].path, &top))).collect();
        if within.is_empty() || !within.iter().all(|&i| all[i].kind == Kind::New) { continue; }
        // By that name there may be another one now, for this one was moved on or taken away.
        if disk::at(&top).ok().flatten().is_none_or(|f| f.key != all[t].key) { continue; }
        // A folder that was copied whole has more in it than was noted one by one.
        let Ok(Some(inside)) = disk::all_in(&top, 200_000, stop) else { continue };
        let known: HashMap<String, usize> = within.iter().map(|&i| (disk::fold(&all[i].now), i)).collect();
        if inside.len() != known.len() || !inside.iter().all(|x| known.get(&disk::fold(&x.path)).is_some_and(|&i| x.is_folder == all[i].is_folder && (x.is_folder || (x.size, x.written) == (all[i].size, all[i].written)))) { continue; }
        // Where the clock is coarse, what somebody has written in since may look the same: then each stands for itself.
        if disk::is_coarse(&top) && within.iter().any(|&i| all[i].sum.is_some() && disk::sum_of(&all[i].now) != all[i].sum) { continue; }
        all[t].print = Some(disk::print(&top, std::iter::once((top.as_path(), true, 0, 0)).chain(inside.iter().map(|x| (x.path.as_path(), x.is_folder, x.size, x.written)))));
        drop.extend(within);
    }
    let mut at = 0;
    all.retain(|_| { at += 1; !drop.contains(&(at - 1)) });
    all
}
