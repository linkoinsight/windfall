//! Why something is not there: told with the error, so that whoever wrote the script can mend it at once.
use crate::ast::{Expr, Un};
use crate::methods;
use crate::run::{Fault, Machine, Scope, kind_of};
use crate::value::Val;
use std::rc::Rc;

fn bare(e: &Expr) -> &Expr { match e { Expr::Chain(e) | Expr::Unary(Un::Await, e, _) => bare(e), e => e } }

/// As it was written, as far as it consists of names: rows[0].name, find(…). Nothing for what has none.
fn written(e: &Expr) -> String {
    match bare(e) {
        Expr::Name(n) => n.text.to_string(),
        Expr::Member(o, k, ..) => {
            let o = written(o);
            match &**k {
                Expr::Str(k) if k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') => if o.is_empty() { k.to_string() } else { format!("{o}.{k}") },
                k => { let k = match k { Expr::Str(k) => format!("\"{}\"", wf_base::text::cut(k, 30)), Expr::Num(n) => crate::value::number(*n), k => written(k) }; format!("{o}[{}]", if k.is_empty() { "…" } else { &k }) }
            }
        }
        Expr::Call(f, ..) => { let f = written(f); if f.is_empty() { f } else { format!("{f}(…)") } }
        _ => String::new(),
    }
}

impl Machine {
    /// What stands there now, where nothing has to be done to know it.
    fn seen(&self, e: &Expr, scope: &Rc<Scope>) -> Option<Val> {
        match bare(e) {
            Expr::Name(n) => match scope.find(n, |v| (!v.old).then(|| v.val().clone())) { Some(v) => v, None => methods::name(&n.text).or_else(|| self.host.global(&n.text)) },
            Expr::Num(n) => Some(Val::Num(*n)), Expr::Str(s) => Some(Val::Str(s.clone())),
            Expr::Member(o, k, ..) => { let (o, k) = (self.seen(o, scope)?, self.seen(k, scope)?); if matches!(o, Val::Map(_) | Val::List(_) | Val::Str(_)) { self.get(&o, &k).ok() } else { None } }
            _ => None,
        }
    }

    /// An error about nothing, and with it what was nothing and why. Every other one as it is.
    #[cold]
    pub(crate) fn explained(&self, mut f: Fault, e: &Expr, v: &Val, scope: &Rc<Scope>) -> Fault {
        let Fault::Thrown(t) = &mut f else { return f };
        let it = written(e);
        if !v.is_nothing() || it.is_empty() || it.len() > 200 { return f; }
        let more = match bare(e) {
            Expr::Call(..) => format!(": {it} gave {v}"),
            Expr::Member(o, k, ..) => {
                let (of, name) = (self.seen(o, scope), self.seen(k, scope));
                let on = written(o);
                match (of, name) {
                    (Some(Val::Undefined | Val::Null), _) | (None, _) | (_, None) => format!(": {it} is {v}"),
                    (Some(of), Some(name)) => {
                        let is = kind_of(&of);
                        let on = if on.is_empty() || *on == *is { is } else { format!("{on} is {is}") };
                        let there = matches!((&of, &name), (Val::Map(m), Val::Str(k)) if m.borrow().has(k));
                        format!(": {it} is {v}{}", if there { String::new() } else { format!(", and {on}{}", self.instead(&of, &name, &written(o))) })
                    }
                }
            }
            _ => format!(": {it} is {v}"),
        };
        if let Val::Map(m) = &t.value { let mut m = m.borrow_mut(); let was = m.by("message").map(|m| m.to_string()).unwrap_or_default(); m.set("message".into(), Val::from(was + &more)); }
        f
    }

    /// The name that was meant, for one that `of` does not have.
    fn instead(&self, of: &Val, name: &Val, on: &str) -> String {
        let Val::Str(name) = name else { return String::new() };
        match of {
            Val::Map(m) => methods::nearest(name, m.borrow().iter().map(|(k, _)| &**k)).map_or(String::new(), |n| format!(". Did you mean {n}?")),
            // The things in it have what the list was asked for.
            Val::List(l) if !on.is_empty() && matches!(l.borrow().first(), Some(Val::Map(m)) if m.borrow().has(name)) => format!(": {on}[0].{name} is the first one's"),
            _ => methods::near(of, name),
        }
    }
}
