//! A script that is run while it is being written. What stands at its top, and in the blocks that are open there, is done statement by
//! statement as it comes: a condition is worked out when its bracket closes, the branch that applies runs line by line, and the other is
//! only read. The rounds of a loop after the first run from what was read. A name that is not known yet is waited for where it is needed,
//! because its function may stand further down. Everything goes this way, also a script that is there from the start, so nothing can
//! depend on how it came.
use crate::ast::*;
use crate::lex::{MOST, Stop, Tok, Tokens, Wrong};
use crate::parse::{self, Parser, block_of};
use crate::run::{Body, Ended, Failure, Fault, Flow, Machine, Scope};
use crate::value::{Val, bury, first};
use std::cell::Cell;
use std::rc::Rc;

type More<'a> = dyn FnMut() -> Result<Option<String>, Fault> + 'a;

pub struct Live {
    text: Tokens, at: usize,
    /// What has come and is not looked at yet.
    waits: String,
    more: *mut More<'static>,
    /// The scopes of the blocks that are open where the script is read, the innermost last.
    open: Vec<Rc<Scope>>,
    /// How many try blocks and the like need the rest of what is being read, also when something fails in it.
    nets: u32,
    /// The functions that were made before their turn came, by where they stand.
    early: Vec<u32>,
    /// How many functions were read.
    made: u32,
    /// How deep the statement stands that is being done.
    deep: u32,
    /// What the last statement came to, and the name it was put under.
    last: (Val, Option<Rc<str>>),
}

/// Why nothing more is read.
enum End { Fault(Fault), Wrong(Wrong), Over(Val) }
impl From<Fault> for End { fn from(f: Fault) -> End { End::Fault(f) } }
type Is<T> = Result<T, End>;
/// What was read, and what came of it.
type Done<T> = Is<(T, Result<Flow, Fault>)>;

/// A list or a block as long as a script is let go of bit by bit.
fn let_go(s: Stmt) {
    match s.kind {
        Kind::Decl(_, all) => for (_, e) in all { if let Some(Expr::List(mut items)) = e { bury(&mut items); } },
        Kind::Block(mut b) => bury(&mut b.all),
        Kind::If(_, a, b) => { let_go(*a); if let Some(b) = b { let_go(*b); } }
        Kind::For(_, b) | Kind::While(_, b) => let_go(*b),
        _ => {}
    }
}

/// Text is looked at in portions of this size, so that a stop is heard in between.
const PORTION: usize = 8 << 10;

impl Machine {
    /// A whole script.
    pub fn run(&self, source: &str) -> Ended {
        let mut once = Some(first(source, MOST + 1).to_string());
        self.run_while(&mut || Ok(once.take()))
    }

    /// A script that is still being written. `more` waits for the next piece and gives None after the last; a fault from it means that the
    /// rest will never come.
    pub fn run_while(&self, more: &mut dyn FnMut() -> Result<Option<String>, Fault>) -> Ended {
        // SAFETY: only the lifetime is taken off.
        // Only pull uses it, and only as long as this function runs: what is live is taken away again below.
        let more = unsafe { std::mem::transmute::<*mut More<'_>, *mut More<'static>>(more) };
        let live = Live { text: Tokens::new(), at: 0, waits: String::new(), more, open: Vec::new(), nets: 0, early: Vec::new(), made: 0, deep: 0, last: Default::default() };
        let was = (self.live.replace(Some(live)), self.base.replace(self.depth.get()), self.here.replace(0), self.used.take(), self.lost.take(), self.rounds.take());
        if was.0.is_none() { self.begin(); }
        for v in self.top.vars.borrow_mut().iter_mut() { v.old = true; }

        let mut ran = 0;
        let was_patient = crate::value::patient(true);
        let end = self.script(&mut ran);
        crate::text::forget();
        self.depth.set(self.base.get());
        let live = self.live.replace(was.0);
        self.base.set(was.1);
        let (here, rounds) = (self.here.replace(was.2) as usize, self.rounds.replace(was.5));
        self.used.replace(was.3);
        self.lost.replace(was.4);
        let Some(mut live) = live else { return Ended { value: Val::Undefined, named: None, failure: None, ran } };
        let mut ended = Ended { value: live.last.0, named: live.last.1, failure: None, ran };
        let left = |from: usize| [live.text.src.get(from..).unwrap_or(""), first(&live.waits, MOST)].concat().trim().to_string();
        match end {
            Ok(()) => {}
            Err(End::Over(v)) => (ended.value, ended.named) = (v, None),
            Err(End::Fault(f)) => {
                let line = match &f { Fault::Thrown(t) if t.line > 0 => t.line, _ => { let next = live.text.src.get(here..).map_or(0, |s| s.len() - s.trim_start().len()); live.text.src.get(..here + next).map_or(1, |s| 1 + s.matches('\n').count() as Line) } };
                ended.failure = Some(Failure { line, why: f.why(), stopped: matches!(f, Fault::Stop(_)), left: left(here), rounds });
            }
            Err(End::Wrong(w)) => ended.failure = Some(Failure { line: w.line, why: format!("SyntaxError: {}", w.why), stopped: false, left: left(here), rounds }),
        }
        if ended.failure.is_some() { (ended.value, ended.named) = (Val::Undefined, None); }
        bury(&mut live.text.all);
        // After a stop nobody waits for it: the next script does it, or the end of this machine.
        while self.host.pulse().is_ok() && crate::value::dig() {}
        crate::value::patient(was_patient);
        ended
    }

    fn script(&self, ran: &mut usize) -> Is<()> {
        let top = self.top.clone();
        loop {
            if self.read(|p| p.over())? { self.look_for_lost(true)?; return Ok(()); }
            let (s, r) = self.live(&top, None, true)?;
            let_go(s);
            match self.settle(r)?? { Flow::Go => *ran += 1, Flow::Return(v) => { *ran += 1; self.look_for_lost(true)?; return Err(End::Over(v)); } _ => return Err(Fault::error("SyntaxError", "break and continue belong in a loop").into()) }
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Live) -> T) -> Is<T> { self.live.borrow_mut().as_mut().map(f).ok_or_else(|| End::Fault(Fault::stop("nothing is being read"))) }

    /// Waits for the next piece of the script. False when nothing more comes.
    fn pull(&self) -> Is<bool> {
        loop {
            self.host.pulse()?;
            let (whole, waits, more) = self.with(|l| (l.text.whole, !l.waits.is_empty(), l.more))?;
            if whole { return Ok(false); }
            if waits {
                self.with(|l| { let mut n = PORTION.min(l.waits.len()); while !l.waits.is_char_boundary(n) { n += 1; } if n == l.waits.len() { l.text.push(&std::mem::take(&mut l.waits)); } else { let first: String = l.waits.drain(..n).collect(); l.text.push(&first); } })?;
                return Ok(true);
            }
            // Nothing is borrowed while it waits: it may ask this machine for something.
            // SAFETY: we are below `run_while` here, which has borrowed it for itself alone and is still running.
            match unsafe { (*more)() } {
                Ok(Some(t)) => self.with(|l| l.waits = t)?,
                Ok(None) => { self.with(|l| l.text.close())?; return Ok(true); }
                Err(f) => return Err(Fault::stop(f.why()).into()),
            }
        }
    }

    /// Reads something from where the script has come to, and waits for as long as it is not whole.
    fn read<T>(&self, what: impl Fn(&mut Parser) -> parse::Is<T>) -> Is<T> {
        let mut read = None;
        self.read_on(&mut |p| { read = Some(what(p)?); Ok(()) })?;
        read.ok_or_else(|| End::Fault(Fault::stop("nothing was read")))
    }
    fn read_on(&self, what: &mut dyn FnMut(&mut Parser) -> parse::Is<()>) -> Is<()> {
        // Where the last try ended, so that a long one is not read again for every word that comes.
        let mut seen = 0;
        let fault = Cell::new(None);
        let go_on = || self.goes_on(&fault);
        loop {
            let r = self.with(|l| {
                let new = l.text.all.len().saturating_sub(l.at);
                if seen > 0 && !l.text.whole && matches!(l.text.rest, Stop::Need) {
                    let mut open = 0i32;
                    for t in l.text.all.get(l.at..).unwrap_or_default() { match t.tok { Tok::Mark("(" | "[" | "{") => open += 1, Tok::Mark(")" | "]" | "}") => open -= 1, _ => {} } }
                    if new < seen + if open > 0 { seen / 4 } else { seen / 16 } { return None; }
                }
                seen = new.max(1);
                let mut p = Parser::new(&l.text, l.at);
                p.go_on = Some(&go_on);
                match what(&mut p) {
                    Ok(()) => { let (at, facts) = (p.at, std::mem::take(&mut p.facts)); l.at = at; l.made += facts.made; Some(Ok(facts.vars)) }
                    Err(Stop::Need) => None,
                    Err(Stop::Wrong(w)) => Some(Err(End::Wrong(w))),
                }
            })?;
            if let Some(f) = fault.take() { self.unread(); return Err(End::Fault(f)); }
            if let Some(r) = r {
                if r.is_err() { self.unread(); }
                for n in r? { if !self.top.has_here(&n) { self.top.declare(&n, Val::Undefined, false); } }
                return Ok(());
            }
            if let Err(e) = self.pull() { self.unread(); return Err(e); }
        }
    }
    fn goes_on(&self, fault: &Cell<Option<Fault>>) -> bool { match self.host.pulse() { Ok(()) => true, Err(f) => { fault.set(Some(f)); false } } }
    /// What is left begins where nothing was read yet.
    fn unread(&self) { if let Some(l) = self.live.borrow().as_ref() { self.here.set(l.text.all.get(l.at).map_or(l.text.all.last().map_or(0, |t| t.to), |t| t.from) as u32); } }

    /// What has become of something: a script that nothing waits for any more ends here, without the rest being read.
    fn settle(&self, r: Result<Flow, Fault>) -> Is<Result<Flow, Fault>> {
        let held = self.with(|l| l.nets > 0)?;
        match r { Err(f) if !held || matches!(f, Fault::Stop(_)) => Err(End::Fault(f)), Ok(Flow::Return(v)) if !held => { self.look_for_lost(true)?; Err(End::Over(v)) } r => Ok(r) }
    }

    /// One statement, done while it is read when `run` is set, and else only read.
    fn live(&self, scope: &Rc<Scope>, label: Option<&Rc<str>>, run: bool) -> Done<Stmt> {
        if !run { return Ok((self.read(|p| p.in_block())?, Ok(Flow::Go))); }
        let deep = self.with(|l| { l.deep += 1; l.deep })?;
        if deep > parse::DEEPEST || crate::bounds::stack_is_short() { return self.read(|p| p.wrong("too much inside of each other")); }
        let r = self.live_one(scope, label);
        self.with(|l| l.deep -= 1)?;
        r
    }
    fn live_one(&self, scope: &Rc<Scope>, label: Option<&Rc<str>>) -> Done<Stmt> {
        let (line, at, word, name) = self.read(|p| p.begins())?;
        self.stands(at);
        if !matches!(word, "" | ":") { let was = self.with(|l| std::mem::take(&mut l.last))?; drop(was); }
        let stmt = |kind| Stmt { line, at, kind };
        let told = |r: Result<Flow, Fault>| r.map_err(|f| f.at(line));
        let (kind, r) = match word {
            "{" => { let (b, r) = self.live_block(scope, true)?; (Kind::Block(b), r) }
            "if" => {
                let c = self.read(|p| { p.take()?; p.in_parens() })?;
                let (yes, mut r) = match self.tick().and_then(|_| self.eval(&c, scope)).and_then(|v| self.truth(v)) { Ok(v) => (v, Ok(Flow::Go)), Err(f) => (false, self.settle(told(Err(f)))?) };
                let ok = is_go(&r);
                let (first, x) = self.live(scope, None, yes)?;
                if yes { r = self.settle(told(x))?; }
                let no = if self.read(|p| p.eat_word("else"))? { let (s, x) = self.live(scope, None, ok && !yes)?; if ok && !yes { r = self.settle(told(x))?; } Some(Box::new(s)) } else { None };
                (Kind::If(c, Box::new(first), no), r)
            }
            "while" => {
                let c = self.read(|p| { p.take()?; p.in_parens() })?;
                let (body, r) = self.live_loop(|body, _| told(self.while_loop(&mut |sc| self.test(&c, sc), scope, label, (line, at), body)), None)?;
                (Kind::While(c, Box::new(body)), r)
            }
            "do" => {
                self.read(|p| p.take().map(|_| ()))?;
                let mut c = None;
                let mut first = true;
                let (body, r) = self.live_loop(|body, end| told(self.while_loop(&mut |sc| {
                    if std::mem::take(&mut first) { return Ok(true); }
                    if c.is_none() { match self.read(|p| p.after_do()) { Ok(e) => c = Some(e), Err(e) => { end.set(Some(e)); return Err(Fault::stop("")); } } }
                    c.as_ref().map_or(Ok(false), |c| self.test(c, sc))
                }, scope, label, (line, at), body)), None)?;
                let c = match c { Some(c) => c, None => self.read(|p| p.after_do())? };
                self.read(|p| p.eat(";"))?;
                (Kind::DoWhile(Box::new(body), c), r)
            }
            "for" => {
                let h = self.read(|p| p.head())?;
                let keeps = if let Head::Three(_, _, _, keeps) = &h { Some(keeps) } else { None };
                let (body, r) = self.live_loop(|body, _| told(self.for_loop(&h, scope, label, (line, at), body)), keeps)?;
                (Kind::For(Box::new(h), Box::new(body)), r)
            }
            "try" => {
                let (body, mut r) = self.in_net(|| self.live_block(scope, true))?;
                let caught = if self.read(|p| p.eat_word("catch"))? {
                    let p = self.read(|p| p.catch_name())?;
                    if let Err(Fault::Thrown(t)) = &r {
                        let t = (**t).clone();
                        let (mut b, mut end) = (None, None);
                        let x = self.in_net(|| Ok(self.caught(p.as_ref(), t, scope, &mut |own| match self.live_block(own, true) { Ok((x, r)) => { b = Some(x); r } Err(e) => { end = Some(e); Err(Fault::stop("")) } })))?;
                        if let Some(e) = end { return Err(e); }
                        r = x;
                        // It is not there when the error did not fit into its pattern.
                        Some((p, match b { Some(b) => b, None => self.live_block(scope, false)?.0 }))
                    } else { Some((p, self.live_block(scope, false)?.0)) }
                } else { None };
                let last = if self.read(|p| p.eat_word("finally"))? {
                    let here = self.here.get();
                    let (b, x) = self.live_block(scope, true)?;
                    if is_go(&x) { self.here.set(here); } else { r = x; }
                    Some(b)
                } else { None };
                if caught.is_none() && last.is_none() { return self.read(|p| p.unexpected("'catch'")); }
                (Kind::Try(Box::new(Try { body, caught, last })), r)
            }
            "switch" => self.live_switch(scope, line)?,
            ":" => {
                let l = name.unwrap_or_default();
                let (s, r) = self.live(scope, Some(&l), true)?;
                let r = match r { Ok(Flow::Break(Some(x))) if x == l => Ok(Flow::Go), r => r };
                (Kind::Label(l, Box::new(s)), r)
            }
            _ => {
                let s = self.read(|p| p.in_block())?;
                let r = match &s.kind { Kind::Func(f) => self.reached(f, s.at, line, scope), _ => self.simple(&s, scope) };
                return Ok((s, r));
            }
        };
        if matches!(kind, Kind::For(..) | Kind::While(..) | Kind::DoWhile(..)) { self.with(|l| std::mem::take(&mut l.last))?; }
        if is_go(&r) { self.look_for_lost(false)?; }
        Ok((stmt(kind), r))
    }

    /// A statement without a block of its own, and what it came to.
    fn simple(&self, s: &Stmt, scope: &Rc<Scope>) -> Result<Flow, Fault> {
        let last = match &s.kind {
            Kind::Empty => return Ok(Flow::Go),
            Kind::Expr(e) => {
                let v = self.tick().and_then(|_| self.eval(e, scope)).and_then(crate::methods::awaited).map_err(|f| f.at(s.line))?;
                let name = if let Expr::Assign(_, t, ..) = e && let Target::Expr(Expr::Name(n)) = &**t { Some(n.text.clone()) } else { None };
                (v, name)
            }
            kind => {
                let r = self.exec(s, scope, None)?;
                if !matches!(r, Flow::Go) { return Ok(r); }
                match kind { Kind::Decl(_, all) if let [(Pattern::Name(n), Some(_))] = &all[..] => (scope.value(n), Some(n.clone())), _ => Default::default() }
            }
        };
        self.look_for_lost(false)?;
        if let Some(l) = self.live.borrow_mut().as_mut() { let was = std::mem::replace(&mut l.last, last); drop(was); }
        Ok(Flow::Go)
    }

    /// The place in the script where a function stands.
    fn reached(&self, f: &Rc<Func>, at: u32, line: Line, scope: &Rc<Scope>) -> Result<Flow, Fault> {
        if self.live.borrow().as_ref().is_some_and(|l| l.early.contains(&at)) { return Ok(Flow::Go); }
        if self.used.borrow().contains(&f.name) { return Err(Fault::error("SyntaxError", format!("{} was used before this line, and meant something that is there already: give the function another name, or put it above its first use", f.name)).at(line)); }
        self.make(f, scope);
        Ok(Flow::Go)
    }

    fn in_net<T>(&self, f: impl FnOnce() -> Is<T>) -> Is<T> {
        self.with(|l| l.nets += 1)?;
        let r = f();
        self.with(|l| l.nets -= 1)?;
        r
    }

    fn live_block(&self, scope: &Rc<Scope>, run: bool) -> Done<Block> {
        if !run { return Ok((self.read(|p| p.block())?, Ok(Flow::Go))); }
        self.read(|p| { p.eat_word("try")?; p.must("{") })?;
        let own = Scope::new(Some(scope.clone()), false);
        self.with(|l| l.open.push(own.clone()))?;
        let (mut all, mut r) = (Vec::new(), Ok(Flow::Go));
        while !self.read(|p| p.eat("}"))? {
            let go = is_go(&r);
            let (s, x) = self.live(&own, None, go)?;
            all.push(s);
            if go { r = self.settle(x)?; }
        }
        self.with(|l| l.open.pop())?;
        // The names were found with this scope between them, so it has to be there in every round.
        Ok((Block { own: true, ..block_of(all) }, r))
    }

    /// The body of a loop: the first round while it is read, the others from what was read. Without a round it is read all the same.
    fn live_loop(&self, turn: impl FnOnce(Body, &Cell<Option<End>>) -> Result<Flow, Fault>, keeps: Option<&Cell<bool>>) -> Done<Stmt> {
        let made = self.with(|l| l.made)?;
        let (mut body, end) = (None, Cell::new(None));
        let r = turn(&mut |sc| {
            if let Some(b) = &body { return self.exec(b, sc, None); }
            match self.live(sc, None, true) {
                Ok((s, r)) => { if let Some(k) = keeps && self.with(|l| l.made).is_ok_and(|n| n > made) { k.set(true); } body = Some(s); r }
                Err(e) => { end.set(Some(e)); Err(Fault::stop("")) }
            }
        }, &end);
        if let Some(e) = end.take() { return Err(e); }
        let r = self.settle(r)?;
        Ok((match body { Some(b) => b, None => self.read(|p| p.in_block())? }, r))
    }

    fn live_switch(&self, scope: &Rc<Scope>, line: Line) -> Done<Kind> {
        let on = self.read(|p| { p.take()?; let e = p.in_parens()?; p.must("{")?; Ok(e) })?;
        let own = Scope::new(Some(scope.clone()), false);
        self.with(|l| l.open.push(own.clone()))?;
        let (v, mut r) = match self.tick().and_then(|_| self.eval(&on, scope)) { Ok(v) => (v, Ok(Flow::Go)), Err(f) => (Val::Undefined, self.settle(Err(f.at(line)))?) };
        let (mut cases, mut fits, mut over) = (Vec::<Case>::new(), false, false);
        while !self.read(|p| p.eat("}"))? {
            let when = self.read(|p| p.case())?;
            if let (Some(w), false, true) = (&when, fits || over, is_go(&r)) { match self.eval(w, &own) { Ok(x) => fits = x.same(&v), Err(f) => r = self.settle(Err(f.at(line)))? } }
            let mut body = Vec::new();
            while !self.read(|p| p.is_case_over())? {
                let go = fits && !over && is_go(&r);
                let (s, x) = self.live(&own, None, go)?;
                body.push(s);
                if go { match self.settle(x)? { Ok(Flow::Break(None)) => over = true, x => r = x } }
            }
            cases.push(Case { when, body });
        }
        self.with(|l| l.open.pop())?;
        // Whether default applies is known only when no case is left that could.
        if !fits && is_go(&r) && let Some(d) = cases.iter().position(|c| c.when.is_none()) { r = self.cases(&cases[d..], &own); }
        Ok((Kind::Switch(on, cases), r))
    }

    /// A name that nothing there has yet. A function further down is made now, as if it had stood above; for anything else the script has to
    /// come to its end before it is sure that the name means nothing.
    pub(crate) fn await_name(&self, name: &Rc<str>) -> Result<Option<Val>, Fault> {
        if matches!(&**name, "window" | "document" | "require" | "module" | "exports" | "process" | "global" | "globalThis" | "self" | "None" | "True" | "False" | "nil") { return Ok(None); }
        enum Found { Function(usize, usize), Later(Line), Undefined }
        let is_fault = |e| match e { End::Fault(f) => f, End::Wrong(w) => Fault::error("SyntaxError", &w.why).at(w.line), End::Over(_) => Fault::stop("") };
        if self.live.borrow().is_none() { return Ok(None); }
        let (mut i, mut deep, mut up) = (self.with(|l| l.at).map_err(is_fault)?, 0u32, 0usize);
        loop {
            let from = i;
            let found = self.with(|l| {
                let all = &l.text.all;
                while let Some(t) = all.get(i) {
                    let next = |n: usize| all.get(i + n).map(|t| &t.tok);
                    // What comes next decides, so it has to be there.
                    if next(1).is_none() && !matches!(t.tok, Tok::End) { return None; }
                    match &t.tok {
                        Tok::Mark("{" | "(" | "[") => deep += 1,
                        Tok::Mark("}") if deep == 0 => up += 1,
                        Tok::Mark("}" | ")" | "]") => deep = deep.saturating_sub(1),
                        Tok::Name(w) if deep == 0 && up <= l.open.len() && matches!(next(1), Some(Tok::Name(n)) if n == name) => match &**w {
                            "function" => { let is_async = i > 0 && matches!(&all[i - 1].tok, Tok::Name(a) if &**a == "async"); let at = i - is_async as usize; if at == 0 || all[at].new_line || matches!(all[at - 1].tok, Tok::Mark(";" | "}" | "{" | ":")) { return Some(Found::Function(at, l.open.len() - up)); } }
                            "let" | "const" => return Some(Found::Later(t.line)),
                            "var" => return Some(Found::Undefined),
                            _ => {}
                        },
                        _ => {}
                    }
                    i += 1;
                }
                None
            }).map_err(is_fault)?;
            self.work((i - from) * 8)?;
            match found {
                None => if self.with(|l| matches!(l.text.rest, Stop::Wrong(_))).map_err(is_fault)? || !self.pull().map_err(is_fault)? { return Ok(None); },
                Some(Found::Later(line)) => return Err(Fault::error("ReferenceError", format!("Cannot access '{name}' before initialization: it is made on line {line}. Put that line above"))),
                Some(Found::Undefined) => { self.top.declare(name, Val::Undefined, false); return Ok(Some(Val::Undefined)); }
                Some(Found::Function(at, level)) => {
                    let fault = Cell::new(None);
                    let go_on = || self.goes_on(&fault);
                    let r = self.with(|l| {
                        let mut p = Parser::new(&l.text, at);
                        p.go_on = Some(&go_on);
                        let r = p.statement();
                        if r.is_ok() { l.made += p.facts.made; }
                        (r, level.checked_sub(1).and_then(|n| l.open.get(n)).cloned())
                    }).map_err(is_fault)?;
                    if let Some(f) = fault.take() { return Err(f); }
                    match r {
                        (Ok(Stmt { kind: Kind::Func(f), at, .. }), scope) => {
                            let scope = scope.unwrap_or_else(|| self.top.clone());
                            self.make(&f, &scope);
                            self.with(|l| l.early.push(at)).map_err(is_fault)?;
                            return Ok(Some(scope.value(name)));
                        }
                        (Ok(_), _) => return Ok(None),
                        (Err(Stop::Wrong(w)), _) => return Err(is_fault(End::Wrong(w))),
                        (Err(Stop::Need), _) => { self.pull().map_err(is_fault)?; }
                    }
                }
            }
        }
    }
}

fn is_go(r: &Result<Flow, Fault>) -> bool { matches!(r, Ok(Flow::Go)) }
