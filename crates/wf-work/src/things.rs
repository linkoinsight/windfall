//! What a script can hold in its hand: a control, a window, a page of our own, a program, an answer from the net.
use crate::world::{Is, World, blind};
use std::any::Any as Whatever;
use std::rc::{Rc, Weak};
use wf_eyes::{Control, Of, Tri, Window};
use wf_lang::{Args, Fault, Machine, Object, Val, kind_of};
use wf_office::Any;

/// A thing of ours has to reach the world it came from, which holds the engine that holds the thing.
pub type Home = Weak<World>;
fn home(h: &Home) -> Is<Rc<World>> { h.upgrade().ok_or_else(|| Fault::stop("the work is over")) }
fn no_such<T>(what: &str, key: &str, has: &str) -> Is<T> { Err(Fault::error("TypeError", format!("{what} has no {key}. It has: {has}"))) }
fn fixed<T>(what: &str, key: &str, instead: &str) -> Is<T> { Err(Fault::error("TypeError", format!("{key} of {what} cannot be set like that: use {instead}"))) }

/// What a program that does not say what its members are has, by the name: `CharHeight`, `Text`. One in small letters may as well be something it does, and there is
/// no telling whether `dispose` is only looked at.
fn is_part(key: &str) -> bool { wf_safe::is_noun(key) && !["dispose", "flush", "finalize", "release", "commit", "recalc"].iter().any(|d| key.eq_ignore_ascii_case(d)) && (key.starts_with(|c: char| c.is_uppercase()) || wf_safe::is_looked_at(key)) }

// ---- a control

pub struct ControlThing { pub c: Control, pub home: Home }
pub fn control_label(c: &Control) -> String {
    let name = if c.name.is_empty() { c.hint.as_deref().unwrap_or("") } else { &c.name };
    if name.is_empty() { format!("the {} without a name", c.kind.name()) } else { format!("{} \"{}\"", c.kind.name(), wf_base::text::one_line(name, 80)) }
}
impl Object for ControlThing {
    fn name(&self) -> String { if self.c.n > 0 { format!("[{}] {}", self.c.n, control_label(&self.c)) } else { control_label(&self.c) } }
    fn get(&self, key: &str) -> Is<Val> {
        // As it is now, not as it was when it was found.
        let now = home(&self.home)?.screen.again(&self.c);
        let c = now.as_ref().unwrap_or(&self.c);
        let ticked = |t: Option<Tri>| match t { Some(Tri::Yes) => Val::Bool(true), Some(Tri::No) => Val::Bool(false), Some(Tri::Partly) => "partly".into(), None => Val::Null };
        Ok(match key {
            "name" | "label" | "title" => c.name.as_str().into(),
            "value" => match (&c.value, c.state.ticked) { (Some(v), _) => v.as_str().into(), (None, t) => ticked(t) },
            "text" => c.value.as_deref().unwrap_or(&c.name).into(),
            "kind" | "type" | "role" => c.kind.name().into(),
            "number" | "n" | "id" => (c.n as usize).into(),
            "hint" | "description" => c.hint.clone().into(),
            "ticked" | "checked" | "on" => ticked(c.state.ticked),
            "chosen" | "selected" => c.state.chosen.into(),
            "expanded" | "isOpen" => c.state.open.into(),
            "enabled" => (!c.state.is_off).into(),
            "disabled" | "off" => c.state.is_off.into(),
            "visible" => (now.is_some() && !c.state.is_out_of_sight).into(),
            "exists" | "there" => now.is_some().into(),
            "focused" => c.state.has_keyboard.into(),
            "readOnly" => c.state.is_read_only.into(),
            "count" | "length" => c.count.map(|n| n as usize).into(),
            "rect" | "box" => Val::map(vec![("x", c.rect.x.into()), ("y", c.rect.y.into()), ("w", c.rect.w.into()), ("h", c.rect.h.into())]),
            "x" => c.rect.middle().0.into(), "y" => c.rect.middle().1.into(),
            _ => return no_such(&self.name(), key, "name, value, text, kind, ticked, chosen, enabled, visible, exists, and click(), set(), type(), read(), find(), hover(), scroll()"),
        })
    }
    fn set(&self, key: &str, value: Val) -> Is<()> {
        match key { "value" | "text" | "ticked" | "checked" | "selected" | "on" => home(&self.home)?.set_one(&self.me(), &value, &Val::Undefined).map(drop), _ => fixed(&self.name(), key, "set(control, value)") }
    }
    fn call(&self, method: &str, args: Args, m: &Machine) -> Is<Val> {
        let w = home(&self.home)?;
        match method {
            "read" | "text" | "getText" | "innerText" => return w.text_from(Of::Control(&self.c)),
            // What is in it: a row, a list, a dialog.
            "find" | "findAll" | "has" => {
                let mut all = args.all;
                let mut how = match all.get(1) { Some(Val::Map(m)) => m.borrow().iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<Vec<_>>(), _ => Vec::new() };
                how.push(("in".into(), self.c.name.as_str().into()));
                all.truncate(1);
                all.push(Val::map(how.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()));
                return w.do_named(method, Args { all, line: args.line }, m);
            }
            _ => {}
        }
        let ours = crate::names::meant(method).unwrap_or(method);
        if !matches!(ours, "click" | "doubleClick" | "rightClick" | "set" | "check" | "uncheck" | "type" | "hover" | "scroll" | "drag" | "show" | "picture" | "focus" | "key") { return no_such(&self.name(), &format!("{method}()"), "click(), doubleClick(), rightClick(), set(value), type(text), read(), find(), hover(), scroll(), picture()"); }
        let mut all = vec![self.me()];
        all.extend(args.all);
        match ours {
            // Typing into it, and a key for it: it gets the keyboard first.
            "type" => { let text = all.get(1).cloned().unwrap_or_default(); let how = Val::map(vec![("into", all[0].clone()), ("enter", args_flag(&all, "enter"))]); w.do_named("type", Args { all: vec![text, how], line: args.line }, m) }
            "focus" => w.do_named("click", Args { all, line: args.line }, m),
            "key" => { w.do_named("click", Args { all: vec![all[0].clone()], line: args.line }, m)?; all.remove(0); w.do_named("key", Args { all, line: args.line }, m) }
            _ => w.do_named(ours, Args { all, line: args.line }, m),
        }
    }
    fn as_any(&self) -> &dyn Whatever { self }
}
fn args_flag(all: &[Val], key: &str) -> Val { all.last().map_or(Val::Undefined, |v| v.key(key)) }
impl ControlThing { fn me(&self) -> Val { Val::Object(Rc::new(ControlThing { c: self.c.clone(), home: self.home.clone() })) } }

// ---- a window

pub struct WindowThing { pub w: Window, pub home: Home }
impl Object for WindowThing {
    fn name(&self) -> String { format!("the window \"{}\"", wf_base::text::one_line(&self.w.title, 80)) }
    fn get(&self, key: &str) -> Is<Val> {
        let now = home(&self.home)?.screen.window(self.w.id);
        let w = now.as_ref().unwrap_or(&self.w);
        Ok(match key {
            "title" | "name" => w.title.as_str().into(),
            "app" | "process" => w.app.as_str().into(),
            "appName" => w.app_name.as_str().into(),
            "front" | "active" | "focused" => w.is_front.into(),
            "state" => match w.size { wf_eyes::Size::Usual => "normal", wf_eyes::Size::Maximised => "maximized", wf_eyes::Size::Minimised => "minimized" }.into(),
            "exists" | "open" => now.is_some().into(),
            "rect" | "box" => Val::map(vec![("x", w.rect.x.into()), ("y", w.rect.y.into()), ("w", w.rect.w.into()), ("h", w.rect.h.into())]),
            "id" => (w.id as i64).into(), "pid" => (w.pid as usize).into(),
            _ => return no_such(&self.name(), key, "title, app, front, state, exists, rect, and look(), find(), click(), set(), text(), focus(), place(), close()"),
        })
    }
    fn set(&self, key: &str, _: Val) -> Is<()> { fixed(&self.name(), key, "place(window, …)") }
    fn call(&self, method: &str, args: Args, m: &Machine) -> Is<Val> {
        let w = home(&self.home)?;
        let me = Val::Object(Rc::new(WindowThing { w: self.w.clone(), home: self.home.clone() }));
        let ours = crate::names::meant(method).unwrap_or(method);
        let mut all = args.all;
        match ours {
            "look" | "text" | "picture" | "focus" | "close" | "place" | "maximize" | "minimize" => all.insert(0, me),
            "find" | "findAll" | "has" | "click" | "doubleClick" | "rightClick" | "set" | "check" | "uncheck" | "hover" | "waitFor" | "scroll" | "type" | "key" => {
                let mut how: Vec<(String, Val)> = Vec::new();
                if let Some(Val::Map(m)) = all.last().filter(|v| all.len() > 1 && !v.is_error()) { how = m.borrow().iter().map(|(k, v)| (k.to_string(), v.clone())).collect(); }
                if !how.is_empty() { all.pop(); }
                how.push(("in".into(), me));
                all.push(Val::map(how.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()));
            }
            _ => return no_such(&self.name(), &format!("{method}()"), "look(), find(), click(), set(), type(), text(), waitFor(), focus(), place(), close()"),
        }
        w.do_named(ours, Args { all, line: args.line }, m)
    }
    fn as_any(&self) -> &dyn Whatever { self }
}

// ---- a program that can be told directly

pub struct ProgramThing { pub t: wf_office::Thing, /** "Excel.Application" */ pub program: Rc<str>, /** How it was come by, for whoever judges what is done with it: "Session.GetDefaultFolder(6).Items(1)". */ pub way: Rc<str>, pub home: Home }
impl ProgramThing {
    fn on(&self, member: &str) -> Rc<str> { if self.way.is_empty() { member.into() } else { format!("{}.{member}", self.way).into() } }
    fn val(&self, a: Any, member: &str) -> Val { any_to_val(a, &self.program, &self.on(member), &self.home) }
}
pub fn any_to_val(a: Any, program: &Rc<str>, way: &Rc<str>, home: &Home) -> Val {
    match a {
        Any::Nothing => Val::Null, Any::Bool(b) => b.into(), Any::Num(n) => n.into(), Any::Text(s) => s.into(),
        Any::Date(d) => Val::Date(Rc::new(std::cell::Cell::new(d))),
        Any::Thing(t) => Val::Object(Rc::new(ProgramThing { t, program: program.clone(), way: way.clone(), home: home.clone() })),
        Any::Table(rows) => Val::list(rows.into_iter().map(|r| Val::list(r.into_iter().map(|c| any_to_val(c, program, way, home)).collect())).collect()),
    }
}
pub fn val_to_any(v: &Val) -> Is<Any> {
    Ok(match v {
        Val::Undefined | Val::Null => Any::Nothing, Val::Bool(b) => Any::Bool(*b), Val::Num(n) => Any::Num(*n), Val::Str(s) => Any::Text(s.to_string()), Val::Date(d) => Any::Date(d.get()),
        Val::Object(o) => match o.as_any().downcast_ref::<ProgramThing>() { Some(p) => Any::Thing(p.t.clone()), None => return Err(Fault::error("TypeError", format!("{} cannot be given to another program", o.name()))) },
        Val::List(l) => {
            let l = l.borrow();
            // A list of lists is a table; a plain list is one row.
            if l.iter().any(|r| matches!(r, Val::List(_))) {
                let rows = l.iter().map(|r| match r { Val::List(c) => c.borrow().iter().map(val_to_any).collect(), one => Ok(vec![val_to_any(one)?]) }).collect::<Is<Vec<Vec<Any>>>>()?;
                let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
                Any::Table(rows.into_iter().map(|mut r| { r.resize_with(wide, Any::default); r }).collect())
            } else { Any::Table(vec![l.iter().map(val_to_any).collect::<Is<_>>()?]) }
        }
        v => return Err(Fault::error("TypeError", format!("{} cannot be given to another program", kind_of(v)))),
    })
}
/// What another program tells is out of the person's own things: their mail, their documents.
fn heard(w: &World, a: &Any) {
    match a {
        Any::Text(t) => w.has_read_theirs(t),
        Any::Table(rows) => { let mut all = String::new(); for c in rows.iter().flatten() { if let Any::Text(t) = c { all.push_str(t); all.push(' '); } if all.len() > 200_000 { break; } } w.has_read_theirs(&all) }
        _ => {}
    }
}
impl Object for ProgramThing {
    fn name(&self) -> String { self.t.name() }
    fn get(&self, key: &str) -> Is<Val> {
        let w = home(&self.home)?;
        // Programs that do not say what their members are would be asked about at every look.
        if !self.t.is_read(key) && is_part(key) && let Some(a) = { w.check()?; wf_office::under(&w.stop(), || self.t.only_looked_at(key)) } { heard(&w, &a); return Ok(self.val(a, key)); }
        w.told_directly(self, key, false, &[], &[], || self.t.get(key)).map(|a| { heard(&w, &a); self.val(a, key) })
    }
    fn set(&self, key: &str, value: Val) -> Is<()> {
        let (w, v) = (home(&self.home)?, val_to_any(&value)?);
        w.told_directly(self, key, true, &[value], std::slice::from_ref(&v), || self.t.set(key, v.clone()))
    }
    fn call(&self, method: &str, args: Args, _: &Machine) -> Is<Val> {
        let w = home(&self.home)?;
        // find(words): members by what they are about, when the program has no such member with a thing to look in.
        if method == "help" { return Ok(self.t.find(&args.text(0, "what to look for")?, 12).join("\n").into()); }
        // A map as the last thing names its arguments: Sort({Key1: …, Order1: 1}).
        let mut all = args.all;
        let by_name = match all.last() { Some(Val::Map(m)) if m.borrow().iter().next().is_some() => { let n: Vec<(String, Val)> = m.borrow().iter().map(|(k, v)| (k.to_string(), v.clone())).collect(); all.pop(); n } _ => Vec::new() };
        let named = by_name.iter().map(|(k, v)| Ok((k.clone(), val_to_any(v)?))).collect::<Is<Vec<_>>>()?;
        let plain = all.iter().map(val_to_any).collect::<Is<Vec<_>>>()?;
        let way = format!("{method}({})", all.iter().map(|a| wf_base::text::one_line(&a.shown(), 40)).collect::<Vec<_>>().join(", "));
        // What is given by name counts as much as the rest: a file to write may stand there.
        all.extend(by_name.into_iter().map(|(_, v)| v));
        let given: Vec<Any> = plain.iter().chain(named.iter().map(|(_, v)| v)).cloned().collect();
        w.told_directly(self, method, false, &all, &given, || self.t.call(method, plain, named)).map(|a| { heard(&w, &a); self.val(a, &way) })
    }
    fn each(&self) -> Is<Vec<Val>> { home(&self.home)?.told_directly(self, "Item", false, &[], &[], || self.t.each()).map(|l| l.into_iter().map(|a| self.val(a, "Item")).collect()) }
    fn as_any(&self) -> &dyn Whatever { self }
}

// ---- an answer from the net, as fetch gives it in a browser

pub struct AnswerThing { pub status: u32, pub url: String, pub headers: String, pub body: Rc<str>, pub bytes: Vec<u8>, pub home: Home }
impl Object for AnswerThing {
    fn name(&self) -> String { format!("answer {} from {}", self.status, wf_base::text::one_line(&self.url, 100)) }
    fn get(&self, key: &str) -> Is<Val> {
        Ok(match key {
            "status" => (self.status as usize).into(), "ok" => (200..300).contains(&self.status).into(), "url" => self.url.as_str().into(), "body" => Val::Str(self.body.clone()),
            "headers" => Val::Map(Rc::new(std::cell::RefCell::new(self.headers.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (Rc::from(k.trim().to_lowercase()), Val::from(v.trim()))).collect()))),
            _ => return no_such("the answer", key, "status, ok, url, body, headers, and text(), json(), save(path)"),
        })
    }
    fn set(&self, key: &str, _: Val) -> Is<()> { fixed("the answer", key, "a name of your own") }
    fn call(&self, method: &str, args: Args, _: &Machine) -> Is<Val> {
        match method {
            "save" => home(&self.home)?.save_answer(self, &args),
            "text" => Ok(Val::Str(self.body.clone())),
            "json" => wf_base::json::Json::parse(&self.body).map(|j| Val::from_json(&j)).map_err(|_| Fault::error("SyntaxError", format!("the answer ({}) is not JSON: {}", self.status, wf_base::text::one_line(&self.body, 160)))),
            _ => no_such("the answer", &format!("{method}()"), "text(), json(), save(path)"),
        }
    }
    fn as_any(&self) -> &dyn Whatever { self }
}

// ---- a page of our own in the background

pub struct PageThing { pub p: wf_web::Page, pub home: Home }
impl Object for PageThing {
    fn name(&self) -> String { "a page in the background".into() }
    fn get(&self, key: &str) -> Is<Val> {
        let w = home(&self.home)?;
        let t = self.p.look(&w.stop()).map_err(Fault::new)?;
        Ok(match key { "url" | "address" => t.address.into(), "title" => t.title.into(), "asks" => t.asks.map(|a| match a { wf_web::Asks::SignIn => "to sign in", wf_web::Asks::Cookies => "a yes to cookies", wf_web::Asks::Person => "whether you are a person", wf_web::Asks::Box => "a question in a box" }).map_or(Val::Null, Val::from), _ => return no_such("the page", key, "url, title, and look(), text(), find(), click(), set(), type(), key(), scroll(), go(), back(), waitFor(), picture(), downloads(), show(), close()") })
    }
    fn set(&self, key: &str, _: Val) -> Is<()> { fixed("the page", key, "page.set(name, value)") }
    fn call(&self, method: &str, args: Args, _: &Machine) -> Is<Val> { home(&self.home)?.on_page(&self.p, crate::names::meant(method).unwrap_or(method), args) }
    fn as_any(&self) -> &dyn Whatever { self }
}
/// Something on such a page.
pub struct ItemThing { pub i: wf_web::Item, pub p: wf_web::Page, pub home: Home }
impl Object for ItemThing {
    fn name(&self) -> String { format!("[{}] {} \"{}\"", self.i.n, self.i.kind, wf_base::text::one_line(&self.i.name, 80)) }
    fn get(&self, key: &str) -> Is<Val> {
        // Somebody else wrote it.
        if matches!(key, "name" | "label" | "text" | "value") && let Ok(w) = home(&self.home) { w.has_read(self.i.value.as_deref().unwrap_or(&self.i.name)); }
        Ok(match key {
            "name" | "label" => self.i.name.as_str().into(), "text" => self.i.value.as_deref().unwrap_or(&self.i.name).into(), "value" => self.i.value.clone().into(), "kind" => self.i.kind.as_str().into(), "url" | "href" | "address" => self.i.address.clone().into(),
            "ticked" | "checked" => self.i.ticked.into(), "enabled" => (!self.i.is_off).into(), "number" | "n" => (self.i.n as usize).into(),
            _ => return no_such(&self.name(), key, "name, value, kind, url, ticked, enabled, and click(), set(value)"),
        })
    }
    fn set(&self, key: &str, _: Val) -> Is<()> { fixed(&self.name(), key, "set(value)") }
    fn call(&self, method: &str, args: Args, _: &Machine) -> Is<Val> {
        let mut all = vec![Val::Object(Rc::new(ItemThing { i: self.i.clone(), p: self.p.clone(), home: self.home.clone() }))];
        all.extend(args.all);
        home(&self.home)?.on_page(&self.p, crate::names::meant(method).unwrap_or(method), Args { all, line: args.line })
    }
    fn as_any(&self) -> &dyn Whatever { self }
}

/// The text of something on the screen, or why it cannot be read.
impl World {
    pub fn text_from(&self, of: Of) -> Is<Val> {
        let t = self.screen.text(of, 400_000, &self.stop()).map_err(|b| Fault::new(blind(&b)))?;
        self.has_read(&t);
        Ok(t.into())
    }
}
