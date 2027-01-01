//! Patterns as JavaScript has them, on a machine that goes back instead of calling itself: no pattern can use up the stack, and one that
//! would take for ever is stopped after a number of steps.
use std::cell::Cell;
use std::rc::Rc;

use crate::run::Fault;

const MOST_STEPS: usize = 20_000_000;
/// So many steps are gone between two looks at whether it is to stop: a few milliseconds.
const TURN: usize = 1 << 16;
const MOST_CODE: usize = 50_000;
const NONE: usize = usize::MAX;

#[derive(Debug, Clone)]
enum One { Char(char), Any, Class(Rc<Class>) }
#[derive(Debug, Clone, Default)]
struct Class { not: bool, parts: Vec<Part> }
#[derive(Debug, Clone)]
enum Part { Range(char, char), Kind(char), Inner(Class), Letters(Rc<str>, bool) }

/// One of these words stands in whatever fits: where none of them comes nothing has to be tried. This is what makes a pattern quick that begins
/// with "whatever": `.{0,100}(Population|people)`.
#[derive(Debug, Clone)]
struct Need { words: Vec<Rc<str>>, /** At most so many characters before it, when that is known. */ before: Option<usize> }

#[derive(Debug, Clone)]
enum Code {
    One(One),
    /// One character so many times: the least, the most, and as many as possible first.
    Many(One, usize, usize, bool),
    /// Go on at the first, and at the second when that fails.
    Fork(usize, usize), Jump(usize), Save(usize),
    Start, End, Word(bool), Back(usize), BackName(Rc<str>),
    /// Something looked at and not taken: ahead or behind, wanted or not, and where it goes on. What is behind is read backwards.
    Look { ahead: bool, not: bool, next: usize }, Seen,
    /// Remembers where a round began, and refuses one that took nothing.
    Round(usize), Moved(usize),
    /// The groups from one to before another have found nothing yet: each round begins anew.
    Forget(usize, usize),
}

pub struct Regex {
    pub source: Rc<str>, pub flags: Rc<str>, code: Rc<Vec<Code>>, need: Option<Rc<Need>>, pub groups: usize, pub names: Rc<Vec<(Rc<str>, usize)>>, slots: usize,
    any_case: bool, lines: bool, dot_all: bool, pub all: bool, pub sticky: bool,
    /// Where the next search with g or y begins, in characters.
    pub last: Cell<usize>,
}

/// The places of the whole and of each group, in bytes.
pub type Found = Vec<Option<(usize, usize)>>;

/// How far a search has gone, and who is asked whether it may go on.
struct Steps<'a> { n: usize, next: usize, go: &'a mut dyn FnMut(usize) -> Result<(), Fault> }

/// What is left to try: from another place in the pattern, after giving back what a group held, with one less or one more of the same.
enum Way { Try(usize, usize), Slot(usize, usize), Less(usize, usize, usize), More(usize, usize, usize) }

struct Maker<'a> { p: Vec<char>, i: usize, code: Vec<Code>, groups: usize, names: Vec<(Rc<str>, usize)>, rounds: usize, flags: &'a str, back: bool }

impl Regex {
    pub fn new(source: &str, flags: &str) -> Result<Regex, String> {
        if let Some((_, f)) = flags.chars().enumerate().find(|(i, c)| !"dgimsuvy".contains(*c) || flags.chars().take(*i).any(|x| x == *c)) { return Err(format!("Invalid flags supplied to RegExp constructor '{flags}': {f}")); }
        let flags: &str = &"dgimsuvy".chars().filter(|c| flags.contains(*c)).collect::<String>();
        let mut m = Maker { p: source.chars().collect(), i: 0, code: vec![Code::Save(0)], groups: 1, names: Vec::new(), rounds: 0, flags, back: false };
        m.either().map_err(|e| format!("Invalid regular expression: /{source}/: {e}"))?;
        if m.i < m.p.len() { return Err(format!("Invalid regular expression: /{source}/: Unmatched ')'")); }
        m.code.push(Code::Save(1));
        m.code.push(Code::Seen);
        // The rounds have their places after those of the groups, and the number of groups is known only now.
        let first = m.groups * 2;
        for c in &mut m.code { if let Code::Round(n) | Code::Moved(n) = c { *n += first; } }
        let has = |c| flags.contains(c);
        let need = needed(&m.code, 1, m.code.len(), 0).0.map(Rc::new);
        Ok(Regex { source: source.into(), flags: flags.into(), slots: first + m.rounds, need, code: Rc::new(m.code), groups: m.groups, names: Rc::new(m.names), any_case: has('i'), lines: has('m'), dot_all: has('s'), all: has('g'), sticky: has('y'), last: Cell::new(0) })
    }

    /// The same pattern with its own place to go on from.
    pub fn again(&self) -> Regex { Regex { source: self.source.clone(), flags: self.flags.clone(), code: self.code.clone(), need: self.need.clone(), names: self.names.clone(), last: Cell::new(0), ..*self } }

    /// The same, looking everywhere and not only where it stands.
    pub fn free(&self) -> Regex { Regex { sticky: false, ..self.again() } }

    /// The first place from there on that fits.
    pub fn find(&self, text: &str, from: usize) -> Result<Option<Found>, String> { self.find_while(text, from, &mut |_| Ok(())).map_err(|f| f.why()) }
    /// The same, and `go` is asked now and then whether to go on, with the steps gone since the last time.
    pub fn find_while(&self, text: &str, from: usize, go: &mut dyn FnMut(usize) -> Result<(), Fault>) -> Result<Option<Found>, Fault> {
        let mut steps = Steps { n: 0, next: TURN, go };
        let found = self.look(text, from, &mut steps)?;
        // What was not told yet: many short ones are as much as a long one.
        (steps.go)((steps.n + TURN).saturating_sub(steps.next))?;
        Ok(found)
    }
    fn look(&self, text: &str, from: usize, steps: &mut Steps) -> Result<Option<Found>, Fault> {
        let mut at = from;
        let need = self.need.as_ref().filter(|_| !self.sticky);
        // Where each of the words comes next, and where trying begins for the nearest.
        let mut next: Vec<Option<usize>> = need.map_or(Vec::new(), |n| vec![Some(0); n.words.len()]);
        let (mut near, mut low) = (0, 0);
        let (mut slots, mut ways) = (vec![NONE; self.slots], Vec::new());
        while at <= text.len() {
            if let Some(need) = need {
                if near < at || at == from {
                    for (w, n) in need.words.iter().zip(&mut next) { if n.is_some_and(|n| n < at || at == from) { *n = self.word(text, at, w); } }
                    let Some(n) = next.iter().flatten().min() else { return Ok(None) };
                    (steps.go)(((*n).saturating_sub(near.max(from)) / 64).min(TURN))?;
                    near = *n;
                    low = match need.before { Some(0) => near, Some(b) if near - at > b => { let mut p = near; for c in text[at..near].chars().rev().take(b) { p -= c.len_utf8(); } p } _ => at };
                }
                at = at.max(low);
            }
            if self.run(text, 0, at, &mut slots, false, steps, &mut ways)? { return Ok(Some((0..self.groups).map(|g| (slots[g * 2] != NONE && slots[g * 2 + 1] != NONE).then(|| (slots[g * 2], slots[g * 2 + 1]))).collect())); }
            if self.sticky { return Ok(None); }
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
        Ok(None)
    }

    /// Where a word comes next.
    fn word(&self, text: &str, from: usize, w: &str) -> Option<usize> {
        if !self.any_case { return text[from..].find(w).map(|n| from + n); }
        let mut heads = [false; 256];
        // Beside the large and the small one there are letters that are written small in the same way: the sign for kelvin is a k.
        let c = w.chars().next()?;
        for x in [small(c), large(c), c] { heads[x.encode_utf8(&mut [0; 4]).as_bytes()[0] as usize] = true; }
        match small(c) { 'k' | 'å' | 'ω' => heads[0xE2] = true, 'i' => heads[0xC4] = true, 'ß' => heads[0xE1] = true, c if !c.is_ascii() => for h in &mut heads[0xC2..] { *h = true; }, _ => {} }
        let b = text.as_bytes();
        (from..b.len()).find(|i| heads[b[*i] as usize] && { let mut t = text[*i..].chars(); w.chars().all(|x| t.next().is_some_and(|c| x == c || small(x) == small(c))) })
    }

    fn is(&self, one: &One, c: char) -> bool {
        match one {
            One::Char(x) => *x == c || (self.any_case && alike(*x, c)),
            One::Any => self.dot_all || !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'),
            One::Class(k) => k.not != (k.holds(c) || (self.any_case && [small(c), large(c)].into_iter().any(|o| o.is_ascii() == c.is_ascii() && k.holds(o)))),
        }
    }

    /// Runs from one instruction, and to the left when it is `back`.
    fn run(&self, text: &str, pc: usize, at: usize, slots: &mut [usize], back: bool, steps: &mut Steps, ways: &mut Vec<Way>) -> Result<bool, Fault> {
        ways.clear();
        let (mut pc, mut at) = (pc, at);
        let next = |at: usize| text[at..].chars().next();
        let before = |at: usize| text[..at].chars().next_back();
        // What comes in the way it goes, and the places after it and before it.
        let come = |at: usize| if back { before(at) } else { next(at) };
        let on = |at: usize, c: char| if back { at - c.len_utf8() } else { at + c.len_utf8() };
        loop {
            steps.n += 1;
            if steps.n >= steps.next { steps.next = steps.n + TURN; (steps.go)(TURN)?; }
            if steps.n > MOST_STEPS || ways.len() > 5_000_000 { return Err(Fault::error("RangeError", format!("the pattern /{}/ takes too long on this text: make it more exact", self.source))); }
            let mut ok = true;
            match &self.code[pc] {
                Code::One(o) => match come(at) { Some(c) if self.is(o, c) => { at = on(at, c); pc += 1; } _ => ok = false },
                Code::Many(o, least, most, greedy) => {
                    let (start, mut n) = (at, 0);
                    let wanted = if *greedy { *most } else { *least };
                    while n < wanted { match come(at) { Some(c) if self.is(o, c) => { at = on(at, c); n += 1; if n & 0xFFFF == 0 { (steps.go)(TURN / 8)?; } } _ => break } }
                    steps.n += n / 8;
                    if n < *least { ok = false; }
                    else if *greedy {
                        if n > *least { let mut low = start; for _ in 0..*least { if let Some(c) = come(low) { low = on(low, c); } } ways.push(Way::Less(pc + 1, low, at)); }
                        pc += 1;
                    } else { if n < *most { ways.push(Way::More(pc, at, *most - n)); } pc += 1; }
                }
                Code::Fork(a, b) => { ways.push(Way::Try(*b, at)); pc = *a; }
                Code::Jump(a) => pc = *a,
                Code::Save(n) | Code::Round(n) => { ways.push(Way::Slot(*n, slots[*n])); slots[*n] = at; pc += 1; }
                Code::Forget(a, b) => { for (n, s) in slots.iter_mut().enumerate().take(b * 2).skip(a * 2) { if *s != NONE { ways.push(Way::Slot(n, *s)); *s = NONE; } } pc += 1; }
                Code::Moved(n) => if slots[*n] == at { ok = false } else { pc += 1 },
                Code::Start => if at == 0 || (self.lines && before(at) == Some('\n')) { pc += 1 } else { ok = false },
                Code::End => if at == text.len() || (self.lines && next(at) == Some('\n')) { pc += 1 } else { ok = false },
                Code::Word(wanted) => { let w = |c: Option<char>| c.is_some_and(is_word); if (w(before(at)) != w(next(at))) == *wanted { pc += 1 } else { ok = false } }
                Code::Back(_) | Code::BackName(_) => {
                    let g = match &self.code[pc] { Code::Back(g) => Some(*g), Code::BackName(n) => self.names.iter().find(|(x, _)| x == n).map(|(_, g)| *g), _ => None }.unwrap_or(0);
                    if g * 2 + 1 < slots.len() && g < self.groups && slots[g * 2] != NONE && slots[g * 2 + 1] != NONE {
                        let was = &text[slots[g * 2]..slots[g * 2 + 1]];
                        let mut here = at;
                        let mut left = was.chars();
                        while let Some(c) = if back { left.next_back() } else { left.next() } { match come(here) { Some(x) if x == c || (self.any_case && alike(x, c)) => here = on(here, x), _ => { ok = false; break; } } }
                        if ok { at = here; }
                    }
                    if ok { pc += 1; }
                }
                Code::Look { ahead, not, next: then } => {
                    let mut inner = slots.to_vec();
                    let seen = self.run(text, pc + 1, at, &mut inner, !*ahead, steps, &mut Vec::new())?;
                    if seen == *not { ok = false; }
                    else {
                        if seen { for (i, v) in inner.iter().enumerate() { if slots[i] != *v { ways.push(Way::Slot(i, slots[i])); slots[i] = *v; } } }
                        pc = *then;
                    }
                }
                Code::Seen => return Ok(true),
            }
            if ok { continue; }
            loop {
                match ways.pop() {
                    None => return Ok(false),
                    Some(Way::Slot(n, v)) => { slots[n] = v; steps.n += 1; }
                    Some(Way::Try(p, a)) => { (pc, at) = (p, a); break; }
                    Some(Way::Less(p, low, a)) => {
                        let a = if back { a + next(a).map_or(0, char::len_utf8) } else { a - before(a).map_or(0, char::len_utf8) };
                        if a != low { ways.push(Way::Less(p, low, a)); }
                        (pc, at) = (p, a);
                        break;
                    }
                    Some(Way::More(p, a, left)) => {
                        let Code::Many(o, ..) = &self.code[p] else { continue };
                        if let Some(c) = come(a).filter(|c| self.is(o, *c)) {
                            let a = on(a, c);
                            if left > 1 { ways.push(Way::More(p, a, left - 1)); }
                            (pc, at) = (p + 1, a);
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// What has to stand in whatever a piece of the pattern takes, and how long that can be at most.
fn needed(code: &[Code], mut pc: usize, end: usize, deep: usize) -> (Option<Need>, Option<usize>) {
    let (mut best, mut len, mut word, mut before): (Option<Need>, Option<usize>, String, Option<usize>) = (None, Some(0), String::new(), Some(0));
    // A word that is surely near the beginning is worth more than one that may come late, and a long one more than a short one.
    let worth = |n: &Need| (n.before.is_some(), n.words.iter().map(|w| w.len()).min().unwrap_or(0));
    let better = |best: &mut Option<Need>, n: Need| if n.words.iter().all(|w| !w.is_empty()) && best.as_ref().is_none_or(|b| worth(&n) > worth(b)) { *best = Some(n); };
    let plus = |a: Option<usize>, b: Option<usize>| a.zip(b).and_then(|(a, b)| a.checked_add(b)).filter(|n| *n < 100_000);
    macro_rules! over { () => { if !word.is_empty() { better(&mut best, Need { words: vec![std::mem::take(&mut word).into()], before }); } } }
    while pc < end {
        match &code[pc] {
            Code::One(One::Char(c)) => { if word.is_empty() { before = len; } word.push(*c); len = plus(len, Some(1)); }
            Code::One(_) => { over!(); len = plus(len, Some(1)); }
            Code::Many(One::Char(c), least, most, _) if *least > 0 && *least < 100 => { if word.is_empty() { before = len; } for _ in 0..*least { word.push(*c); } if most != least { over!(); } len = plus(len, (*most != NONE).then_some(*most)); }
            Code::Many(_, _, most, _) => { over!(); len = plus(len, (*most != NONE).then_some(*most)); }
            Code::Back(_) | Code::BackName(_) => { over!(); len = None; }
            Code::Look { next, .. } => { pc = *next; continue; }
            Code::Seen | Code::Jump(_) => break,
            Code::Fork(a, b) => {
                over!();
                let last = |at: usize| match code.get(at.wrapping_sub(1)) { Some(Code::Jump(e)) if *a == pc + 1 && *e >= at => Some(*e), _ => None };
                if deep > 20 { return (best, None); }
                if let Some(out) = last(*b) {
                    // One of several: each has its own word, or there is none.
                    let (mut from, mut all, mut longest) = (pc, Some(Need { words: Vec::new(), before: Some(0) }), Some(0));
                    loop {
                        let (body, upto, more) = match &code[from] { Code::Fork(a, b) if *a == from + 1 && matches!(code.get(b.wrapping_sub(1)), Some(Code::Jump(e)) if *e == out) => (from + 1, b - 1, Some(*b)), _ => (from, out, None) };
                        let (n, l) = needed(code, body, upto, deep + 1);
                        all = all.zip(n).map(|(mut a, n)| { a.words.extend(n.words); a.before = a.before.zip(n.before).map(|(a, b)| a.max(b)); a }).filter(|a| a.words.len() <= 24);
                        longest = longest.zip(l).map(|(a, b): (usize, usize)| a.max(b));
                        match more { Some(m) => from = m, None => break }
                    }
                    if let Some(mut n) = all { n.before = plus(len, n.before); better(&mut best, n); }
                    len = plus(len, longest);
                    pc = out;
                } else {
                    // Once or not at all, or again and again: nothing in it is sure.
                    let out = *a.max(b);
                    len = if matches!(code.get(out - 1), Some(Code::Moved(_))) { plus(len, needed(code, pc + 1, out, deep + 1).1) } else { None };
                    pc = out;
                }
                continue;
            }
            Code::Save(_) | Code::Round(_) | Code::Moved(_) | Code::Forget(..) | Code::Start | Code::End | Code::Word(_) => {}
        }
        pc += 1;
    }
    over!();
    (best, len)
}

fn small(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }
fn large(c: char) -> char { c.to_uppercase().next().unwrap_or(c) }
/// One letter, large and small. İ, which becomes two when it is made small, is no i.
fn alike(x: char, c: char) -> bool { let lone = |c: char| c.is_ascii() || c.to_lowercase().count() == 1; small(x) == small(c) && lone(x) && lone(c) }
fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }

impl Class {
    fn has(&self, c: char) -> bool { self.not != self.holds(c) }
    fn holds(&self, c: char) -> bool {
        self.parts.iter().any(|p| match p {
            Part::Range(a, b) => (*a..=*b).contains(&c),
            Part::Kind('d') => c.is_ascii_digit(), Part::Kind('D') => !c.is_ascii_digit(), Part::Kind('w') => is_word(c), Part::Kind('W') => !is_word(c),
            Part::Kind('s') => c.is_whitespace() || c == '\u{feff}', Part::Kind(_) => !(c.is_whitespace() || c == '\u{feff}'),
            Part::Inner(k) => k.has(c),
            Part::Letters(name, not) => *not != of_kind(name, c),
        })
    }
}

/// The kinds of \p{…} that a script about files, names and texts asks for.
fn of_kind(name: &str, c: char) -> bool {
    match name.rsplit('=').next().unwrap_or(name) {
        "L" | "Letter" | "Alphabetic" | "Alpha" => c.is_alphabetic(), "Lu" | "Uppercase_Letter" | "Uppercase" => c.is_uppercase(), "Ll" | "Lowercase_Letter" | "Lowercase" => c.is_lowercase(),
        "N" | "Number" => c.is_numeric(), "Nd" | "Decimal_Number" => c.is_numeric(), "White_Space" | "Z" | "Zs" | "Separator" => c.is_whitespace(),
        "P" | "Punctuation" => c.is_ascii_punctuation() && !"$+<=>^`|~".contains(c) || matches!(c, '\u{a1}' | '\u{a7}' | '\u{ab}' | '\u{b6}' | '\u{b7}' | '\u{bb}' | '\u{bf}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205e}' | '\u{3001}'..='\u{3003}'),
        "S" | "Symbol" => "$+<=>^`|~".contains(c) || matches!(c, '\u{a2}'..='\u{a9}' | '\u{ac}' | '\u{ae}'..='\u{b1}' | '\u{b4}' | '\u{20a0}'..='\u{20cf}' | '\u{2100}'..='\u{2bff}') || of_kind("Emoji_Presentation", c),
        "Sc" | "Currency_Symbol" => matches!(c, '$' | '\u{a2}'..='\u{a5}' | '\u{20a0}'..='\u{20cf}'),
        "Emoji" | "Emoji_Presentation" | "Extended_Pictographic" => matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF),
        "Latin" => c.is_alphabetic() && (c as u32) < 0x250, "Cyrillic" => matches!(c as u32, 0x400..=0x52F), "Greek" => matches!(c as u32, 0x370..=0x3FF), "Han" => matches!(c as u32, 0x3400..=0x9FFF | 0x20000..=0x323AF),
        "Cc" | "Control" => c.is_control(), _ => false,
    }
}

type Is<T> = Result<T, String>;

impl Maker<'_> {
    fn peek(&self) -> Option<char> { self.p.get(self.i).copied() }
    fn eat(&mut self, c: char) -> bool { let yes = self.peek() == Some(c); self.i += yes as usize; yes }
    fn eat_all(&mut self, s: &str) -> bool { let yes = s.chars().enumerate().all(|(n, c)| self.p.get(self.i + n) == Some(&c)); if yes { self.i += s.chars().count(); } yes }
    fn put(&mut self, c: Code) -> Is<usize> { if self.code.len() >= MOST_CODE { return Err("it is too large".into()); } self.code.push(c); Ok(self.code.len() - 1) }

    fn either(&mut self) -> Is<()> {
        let from = self.code.len();
        self.row()?;
        let mut ends = Vec::new();
        let mut from = from;
        while self.eat('|') {
            // What was just written goes one step down, with a fork before it.
            self.shift(from, 1);
            ends.push(self.put(Code::Jump(0))?);
            let next = self.code.len();
            self.code[from] = Code::Fork(from + 1, next);
            from = next;
            self.row()?;
        }
        let end = self.code.len();
        for e in ends { self.code[e] = Code::Jump(end); }
        Ok(())
    }

    /// Makes room at a place. Everything that points past it follows.
    fn shift(&mut self, from: usize, by: usize) {
        self.code.splice(from..from, std::iter::repeat_n(Code::Start, by));
        for c in &mut self.code[from + by..] { move_by(c, from, by as isize); }
    }

    fn row(&mut self) -> Is<()> {
        let (start, mut parts) = (self.code.len(), Vec::new());
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' { break; }
            let (from, groups) = (self.code.len(), self.groups);
            let plain = self.atom()?;
            self.times(from, groups, plain)?;
            parts.push(from);
        }
        // What is read backwards meets the last thing first.
        if self.back && parts.len() > 1 {
            let mut end = self.code.len();
            for from in parts.into_iter().rev() { let by = self.code.len() as isize - from as isize; for i in from..end { let mut c = self.code[i].clone(); move_by(&mut c, 0, by); self.code.push(c); } end = from; }
            let by = self.code.len() - start;
            self.code.drain(start..start + by / 2);
            for c in &mut self.code[start..] { move_by(c, 0, -(by as isize / 2)); }
        }
        Ok(())
    }

    /// How often the last thing may come: * + ? {2,5}, and with ? as few as possible.
    fn times(&mut self, from: usize, groups: usize, can: bool) -> Is<()> {
        let (least, most) = match self.peek() {
            Some('*') => { self.i += 1; (0, NONE) } Some('+') => { self.i += 1; (1, NONE) } Some('?') => { self.i += 1; (0, 1) }
            Some('{') => { let was = self.i; match self.braces() { Some(b) => b, None => { self.i = was; if self.flags.contains(['u', 'v']) { return Err("Lone quantifier brackets".into()); } return Ok(()); } } }
            _ => return Ok(()),
        };
        if !can { return Err("Nothing to repeat".into()); }
        if most < least { return Err("numbers out of order in {} quantifier".into()); }
        let greedy = !self.eat('?');
        if let [Code::One(o)] = &self.code[from..] { let o = o.clone(); self.code[from] = Code::Many(o, least, most, greedy); return Ok(()); }
        let mut body: Vec<Code> = self.code.drain(from..).collect();
        if self.groups > groups && most > 1 { for c in &mut body { move_by(c, 0, 1); } body.insert(0, Code::Forget(groups, self.groups)); }
        if (body.len() + 3).saturating_mul(least.max(if most == NONE { 1 } else { most })) > MOST_CODE { return Err("it is too large".into()); }
        let copy = |m: &mut Self| { let to = m.code.len() as isize - from as isize; m.code.extend(body.iter().cloned().map(|mut c| { move_by(&mut c, 0, to); c })); };
        for _ in 0..least { copy(self); }
        if most == NONE {
            let round = self.rounds;
            self.rounds += 1;
            let fork = self.put(Code::Fork(0, 0))?;
            self.put(Code::Round(round))?;
            copy(self);
            self.put(Code::Moved(round))?;
            self.put(Code::Jump(fork))?;
            let out = self.code.len();
            self.code[fork] = if greedy { Code::Fork(fork + 1, out) } else { Code::Fork(out, fork + 1) };
        } else {
            let mut forks = Vec::new();
            for _ in least..most {
                forks.push(self.put(Code::Fork(0, 0))?);
                let round = self.rounds;
                self.rounds += 1;
                self.put(Code::Round(round))?;
                copy(self);
                self.put(Code::Moved(round))?;
            }
            let out = self.code.len();
            for f in forks { self.code[f] = if greedy { Code::Fork(f + 1, out) } else { Code::Fork(out, f + 1) }; }
        }
        Ok(())
    }

    fn braces(&mut self) -> Option<(usize, usize)> {
        self.i += 1;
        let least = self.digits()?;
        let most = if self.eat(',') { if self.peek() == Some('}') { NONE } else { self.digits()? } } else { least };
        self.eat('}').then_some((least, most))
    }
    fn digits(&mut self) -> Option<usize> {
        let from = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) { self.i += 1; }
        self.p[from..self.i].iter().collect::<String>().parse().ok()
    }

    /// One thing. False when it cannot be repeated.
    fn atom(&mut self) -> Is<bool> {
        let c = self.peek().unwrap_or(' ');
        self.i += 1;
        match c {
            '^' => { self.put(Code::Start)?; Ok(false) }
            '$' => { self.put(Code::End)?; Ok(false) }
            '.' => { self.put(Code::One(One::Any))?; Ok(true) }
            '[' => { let k = self.class()?; self.put(Code::One(One::Class(Rc::new(k))))?; Ok(true) }
            '(' => self.group(),
            '*' | '+' | '?' => Err("Nothing to repeat".into()),
            '\\' => self.escape(),
            c => { self.put(Code::One(One::Char(c)))?; Ok(true) }
        }
    }

    fn group(&mut self) -> Is<bool> {
        for (sign, ahead, not) in [("?=", true, false), ("?!", true, true), ("?<=", false, false), ("?<!", false, true)] {
            if self.eat_all(sign) {
                let at = self.put(Code::Seen)?;
                let was = std::mem::replace(&mut self.back, !ahead);
                self.either()?;
                self.back = was;
                if !self.eat(')') { return Err("Unterminated group".into()); }
                self.put(Code::Seen)?;
                self.code[at] = Code::Look { ahead, not, next: self.code.len() };
                return Ok(ahead);
            }
        }
        if self.eat_all("?:") { self.either()?; }
        else {
            let n = self.groups;
            self.groups += 1;
            if self.eat_all("?<") { let name = self.name()?; if self.names.iter().any(|(x, _)| *x == name) { return Err("Duplicate capture group name".into()); } self.names.push((name, n)); }
            else if self.peek() == Some('?') { return Err("Invalid group".into()); }
            self.put(Code::Save(n * 2 + self.back as usize))?;
            self.either()?;
            self.put(Code::Save(n * 2 + !self.back as usize))?;
        }
        if self.eat(')') { Ok(true) } else { Err("Unterminated group".into()) }
    }

    fn name(&mut self) -> Is<Rc<str>> {
        let from = self.i;
        while let Some(c) = self.peek() { self.i += 1; if c == '>' { return Ok(self.p[from..self.i - 1].iter().collect::<String>().into()); } }
        Err("Invalid capture group name".into())
    }

    fn escape(&mut self) -> Is<bool> {
        let Some(c) = self.peek() else { return Err("\\ at end of pattern".into()) };
        match c {
            'b' | 'B' => { self.i += 1; self.put(Code::Word(c == 'b'))?; Ok(false) }
            '1'..='9' => { let n = self.digits().unwrap_or(0); self.put(Code::Back(n))?; Ok(true) }
            'k' if self.p.get(self.i + 1) == Some(&'<') => { self.i += 2; let n = self.name()?; self.put(Code::BackName(n))?; Ok(true) }
            _ => { let one = match self.escaped()? { Part::Range(a, _) => One::Char(a), p => One::Class(Rc::new(Class { not: false, parts: vec![p] })) }; self.put(Code::One(one))?; Ok(true) }
        }
    }

    /// What \ and a letter stand for, in a class and outside of one.
    fn escaped(&mut self) -> Is<Part> {
        let Some(c) = self.peek() else { return Err("\\ at end of pattern".into()) };
        self.i += 1;
        let one = |c| Ok(Part::Range(c, c));
        match c {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => Ok(Part::Kind(c)),
            'c' if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) => { let c = self.p[self.i]; self.i += 1; one((c as u8 & 31) as char) }
            'n' => one('\n'), 'r' => one('\r'), 't' => one('\t'), 'v' => one('\u{b}'), 'f' => one('\u{c}'), '0' => one('\0'),
            'x' | 'u' => {
                let (from, len) = if c == 'u' && self.eat('{') { let n = self.p[self.i..].iter().position(|c| *c == '}').ok_or("Invalid Unicode escape")?; (self.i, n) } else { (self.i, if c == 'x' { 2 } else { 4 }) };
                let h: String = self.p.iter().skip(from).take(len).collect();
                let Some(v) = u32::from_str_radix(&h, 16).ok().filter(|_| h.len() == len) else { return one(c) };
                self.i = from + len;
                self.eat('}');
                // Two halves of one character.
                if (0xD800..0xDC00).contains(&v) && self.eat_all("\\u") { let h: String = self.p.iter().skip(self.i).take(4).collect(); if let Ok(w) = u32::from_str_radix(&h, 16) { self.i += 4; return one(char::from_u32(0x10000 + ((v - 0xD800) << 10) + (w.wrapping_sub(0xDC00) & 0x3FF)).unwrap_or('\u{fffd}')); } }
                one(char::from_u32(v).unwrap_or('\u{fffd}'))
            }
            'p' | 'P' if self.peek() == Some('{') => {
                self.i += 1;
                let from = self.i;
                while self.peek().is_some_and(|c| c != '}') { self.i += 1; }
                let name: String = self.p[from..self.i].iter().collect();
                if !self.eat('}') { return Err("Invalid property name".into()); }
                Ok(Part::Letters(name.into(), c == 'P'))
            }
            c => one(c),
        }
    }

    fn class(&mut self) -> Is<Class> {
        let mut k = Class { not: self.eat('^'), parts: Vec::new() };
        loop {
            let Some(c) = self.peek() else { return Err("Unterminated character class".into()) };
            self.i += 1;
            let part = match c {
                ']' => return Ok(k),
                '[' if self.flags.contains('v') => Part::Inner(self.class()?),
                '\\' if self.peek() == Some('b') => { self.i += 1; Part::Range('\u{8}', '\u{8}') }
                '\\' => self.escaped()?,
                c => Part::Range(c, c),
            };
            // a-z, and a - at the end that is only itself.
            if let Part::Range(a, _) = part && self.peek() == Some('-') && self.p.get(self.i + 1).is_some_and(|c| *c != ']') {
                self.i += 1;
                let to = if self.eat('\\') { self.escaped()? } else { let c = self.peek().unwrap_or(' '); self.i += 1; Part::Range(c, c) };
                match to { Part::Range(b, _) if a <= b => k.parts.push(Part::Range(a, b)), Part::Range(..) => return Err("Range out of order in character class".into()), other => k.parts.extend([part, Part::Range('-', '-'), other]) }
                continue;
            }
            k.parts.push(part);
        }
    }
}

fn move_by(c: &mut Code, from: usize, by: isize) {
    let go = |n: &mut usize| if *n >= from { *n = (*n as isize + by) as usize; };
    match c { Code::Fork(a, b) => { go(a); go(b); } Code::Jump(a) | Code::Look { next: a, .. } => go(a), _ => {} }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first(p: &str, f: &str, t: &str) -> Option<Vec<String>> { Regex::new(p, f).unwrap().find(t, 0).unwrap().map(|g| g.iter().map(|x| x.map_or("-".into(), |(a, b)| t[a..b].to_string())).collect()) }
    fn whole(p: &str, t: &str) -> String { first(p, "", t).map_or("none".into(), |g| g[0].clone()) }

    #[test]
    fn as_javascript_finds_them() {
        for (p, t, want) in [
            ("a+", "caaat", "aaa"), ("a+?", "caaat", "a"), ("<.+?>", "<b><i>", "<b>"), ("<.+>", "<b><i>", "<b><i>"), ("colou?r", "the color", "color"), ("^\\d{4}-\\d{2}$", "2026-12", "2026-12"), ("\\d{2,3}", "12345", "123"), ("\\d{2,3}?", "12345", "12"),
            ("(?:ab)+", "xababab", "ababab"), ("cat|dog|bird", "a dog", "dog"), ("(?=.*\\d)\\w+", "abc1", "abc1"), ("\\bfile\\b", "profile file", "file"), ("[^,]+", ",,ab,", "ab"), ("[a-c-]+", "x-a-b", "-a-b"), ("(?<=€)\\d+", "$5 €42", "42"), ("(?<!€)\\b\\d+", "€5 42", "42"),
            ("\\u00e5", "gå", "å"), ("[åäö]+", "böö", "öö"), ("(a*)*b", "aaab", "aaab"), ("(a|ab)(c|bcd)(d*)", "abcd", "abcd"), ("a.c", "a\nc abc", "abc"), ("x{0}y", "xy", "y"), ("a{,3}", "a{,3}", "a{,3}"), ("[\\]]", "a]", "]"), ("\\.", "a.b", "."), ("(?:a|b){2,}c", "ababc", "ababc"), ("", "abc", ""), ("\\/", "a/b", "/"), ("(?!foo)...", "foobar", "oob"),
        ] { assert_eq!(whole(p, t), want, "/{p}/ in {t}"); }
        assert_eq!(whole("^b", "a\nb"), "none");
        assert_eq!(first("^b$", "m", "a\nb\nc").unwrap()[0], "b");
        assert_eq!(first("a.b", "s", "a\nb").unwrap()[0], "a\nb");
        assert_eq!(first("ÅNGA", "i", "ånga").unwrap()[0], "ånga");
        assert_eq!(first("[a-z]+", "i", "ABC").unwrap()[0], "ABC");
        assert_eq!(first("\\p{Lu}\\p{L}+", "u", "vi i Åmål").unwrap()[0], "Åmål");
    }
    #[test]
    fn groups_and_what_they_held() {
        assert_eq!(first("(\\w+)@(\\w+)\\.(se|com)", "", "to anna@example.com now").unwrap(), ["anna@example.com", "anna", "example", "com"]);
        assert_eq!(first("(a)|(b)", "", "b").unwrap(), ["b", "-", "b"]);
        assert_eq!(whole("(['\"])(.*?)\\1", "say \"it's\" now"), "\"it's\"");
        assert_eq!(whole("(?<q>a|b)\\k<q>", "abb"), "bb");
        assert_eq!(*Regex::new("(?<year>\\d+)-(?<month>\\d+)", "").unwrap().names, [("year".into(), 1), ("month".into(), 2)]);
        assert_eq!(first("(?:(a)|b)+", "", "ab").unwrap()[0], "ab");
        assert_eq!(first("((a)|(b)|c)*?c", "", "abc").unwrap()[0], "abc");
        assert_eq!(first("(\\d+)(?:,(\\d+))?;", "", "12;").unwrap(), ["12;", "12", "-"]);
    }
    #[test]
    fn the_words_that_have_to_come_are_looked_for_first() {
        let need = |p: &str| { let r = Regex::new(p, "").unwrap(); r.need.as_ref().map_or("-".to_string(), |n| format!("{} {}", n.words.join("|"), n.before.map_or("?".into(), |b| b.to_string()))) };
        for (p, want) in [
            (".{0,100}(Population |population of).{0,200}", "Population |population of 100"), ("abc", "abc 0"), ("a?b", "b 1"), ("\\d+ kr", " kr ?"), ("(?:ab)+", "ab 0"), ("(?:ab)*", "-"), ("(?:ab)?cd", "cd 2"), ("a|b", "a|b 0"), ("a|\\d", "-"), ("(a|bc)(d|e)x", "a|bc 0"),
            ("(?=xyz)\\w+", "-"), ("(?<!€)12", "12 0"), ("x{2}y", "xxy 0"), ("x{2,}y", "xx 0"), ("(a)\\1b", "a 0"), ("^\\s*<title>(.*?)</title>", "</title> ?"), ("(?:a|b|)c", "c 1"), ("(?:(?:one|two) )?three|four", "three|four 4"), ("[^,]+,", ", ?"), ("(?:ab){2,3}", "abab 0"),
        ] { assert_eq!(need(p), want, "/{p}/"); }
        // Quick on a page of half a million letters, whether there is something or not.
        let page = "lorem ipsum dolor sit amet, consectetur 12 345 adipiscing elit. ".repeat(8000) + "The Population of Lund is 98 000." + &"\nand so on".repeat(100);
        for (p, f, want) in [(".{0,100}(Population |population of).{0,200}", "g", true), (".{0,100}(population|people).{0,200}", "gi", true), (".{0,80}inhabitants", "i", false), ("[A-Za-z ,.]*zebra", "", false)] {
            let since = std::time::Instant::now();
            let found = Regex::new(p, f).unwrap().find(&page, 0).unwrap();
            assert_eq!(found.is_some(), want, "/{p}/");
            assert!(since.elapsed().as_millis() < 700, "/{p}/ {:?}", since.elapsed());
        }
        assert_eq!(whole(".{0,3}(b|c)", "xxxxxxb"), "xxxb");
        assert_eq!(first(".{0,2}K", "i", "00\u{212A}").unwrap()[0], "00\u{212A}");
        assert_eq!(first("å.", "i", "xÅb").unwrap()[0], "Åb");
        let r = Regex::new("a.?b", "").unwrap();
        assert_eq!(r.find("ab ab axb", 1).unwrap().unwrap()[0], Some((3, 5)));
    }
    /// The same with and without that help, for whatever patterns and texts chance makes.
    #[test]
    fn looking_for_the_words_first_changes_nothing() {
        let mut n = 0x2545_F491_4F6C_DD1Du64;
        let mut dice = |most: usize| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; (n >> 11) as usize % most };
        const PIECES: [&str; 30] = ["a", "b", "ab", "å", "K", ".", "a?", "b*", "a+", ".{0,2}", "[ab]", "[^a]", "(a|b)", "(ab|b)", "(?:ab)?", "(?:a|)", "(?:ab)+", "(b)*", "\\1", "^", "$", "\\b", "(?=b)", "(?!a)", "(?<=a)", "|", "x{2}", "x{1,3}", "(?:x|ab){2}", ".*"];
        let mut tried = 0;
        for _ in 0..60_000 {
            let p: String = (0..1 + dice(5)).map(|_| PIECES[dice(PIECES.len())]).collect();
            let f = ["", "i", "m", "s"][dice(4)];
            let Ok(quick) = Regex::new(&p, f) else { continue };
            let plain = Regex { need: None, ..quick.again() };
            let t: String = (0..dice(14)).map(|_| ['a', 'b', 'x', 'A', 'å', 'Å', '\n', ' ', 'k', '\u{212A}'][dice(10)]).collect();
            assert_eq!(quick.find(&t, 0).unwrap(), plain.find(&t, 0).unwrap(), "/{p}/{f} in {t:?}");
            tried += 1;
        }
        assert!(tried > 20_000, "{tried}");
    }
    #[test]
    fn a_long_text_and_a_bad_pattern_do_no_harm() {
        let long = "x".repeat(200_000);
        assert_eq!(whole(".*", &long).len(), 200_000);
        assert_eq!(whole("(?:x|y)*", &long).len(), 200_000);
        assert!(Regex::new("(a+)+$", "").unwrap().find(&format!("{}b", "a".repeat(40)), 0).is_err());
        for p in ["(", ")", "[a", "*a", "a**", "a{3,1}", "(?<n", "\\", "[z-a]", "(?a)", "(((ab){100}){100}){100}"] { assert!(Regex::new(p, "").is_err(), "{p}"); }
        assert!(Regex::new("a", "x").is_err());
    }
}
