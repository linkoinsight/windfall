use crate::ast::Line;
use crate::table::Table;
use crate::value::is_space;
use std::rc::Rc;

/// What is wrong with the script, in words the one who wrote it can mend it from.
#[derive(Debug, Clone, PartialEq)]
pub struct Wrong { pub line: Line, pub why: String }

#[derive(Debug)]
pub enum Tok {
    Name(Rc<str>), Num(f64), Str(Rc<str>),
    Template(Box<Template>),
    Regex(Rc<str>, Rc<str>),
    Mark(&'static str),
    /// A word that has only begun to come, on a line of its own: what stood before it is over, and what it is nobody knows yet.
    Soon,
    End,
}
/// The texts, the same as they were written, and what stands in each ${…}, with an End after it.
#[derive(Debug, Default)]
pub struct Template { pub texts: Vec<Rc<str>>, pub raw: Vec<Rc<str>>, pub between: Vec<Vec<Token>> }

/// From which byte to which it stands, and whether a new line began before it.
#[derive(Debug)]
pub struct Token { pub tok: Tok, pub line: Line, pub from: usize, pub to: usize, pub new_line: bool }

#[derive(Debug)]
pub enum Stop { Need, Wrong(Wrong) }
type Is<T> = Result<T, Stop>;

const MARKS: [&str; 57] = [
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", ">>", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".",
];

/// Longer than this no script is read. The longest a model can write is a third of it.
pub(crate) const MOST: usize = 256 << 10;

/// What a slash means after the last word: it divides a value, or it begins a pattern. After } it is the new line that tells.
#[derive(Clone, Copy, PartialEq)]
enum After { Value, Brace, Open }

/// The script as far as it has come, cut into its words and signs.
pub struct Tokens {
    pub src: String, pub all: Vec<Token>,
    /// Why there are no more of them: the text goes on, or it cannot be read from here. After the last of a whole script stands End.
    pub rest: Stop,
    pub whole: bool,
    pub soon: Token,
    i: usize, line: Line, names: Table<Rc<str>>, level: u32, after: After,
    /// For every open ( whether it belongs to if, while or for: after its ) a slash begins a pattern.
    open: Vec<bool>, head: bool,
    /// Inside of a text that is not over: nothing new can be read before this sign comes.
    until: Option<char>,
}

impl Tokens {
    pub fn new() -> Self { Self { src: String::new(), all: Vec::new(), rest: Stop::Need, whole: false, soon: Token { tok: Tok::Soon, line: 1, from: 0, to: 0, new_line: true }, i: 0, line: 1, names: Table::default(), level: 0, after: After::Open, open: Vec::new(), head: false, until: None } }

    pub fn push(&mut self, more: &str) {
        self.src.push_str(more);
        if self.src.len() > MOST { if matches!(self.rest, Stop::Need) { self.rest = Stop::Wrong(Wrong { line: self.line, why: "the script is longer than 256 KB: put what is long into a file".into() }); } return; }
        if self.until.is_none_or(|q| more.contains(q) || (q != '`' && more.contains('\n'))) { self.fill(); }
    }
    pub fn close(&mut self) { if !self.whole { self.whole = true; self.fill(); } }

    /// Whether a word has begun after the end of a line that cannot go on with what stood before.
    pub fn is_soon(&self) -> bool {
        if !matches!(self.rest, Stop::Need) { return false; }
        let gap = &self.src[self.all.last().map_or(0, |t| t.to)..];
        let word = gap.trim_start();
        gap[..gap.len() - word.len()].contains('\n') && word.starts_with(|c: char| c.is_alphabetic()) && !["instanceof", "of", "else", "catch", "finally", "while", "case", "default"].iter().any(|w| w.starts_with(word))
    }

    fn fill(&mut self) {
        while let Stop::Need = self.rest {
            if matches!(self.all.last(), Some(Token { tok: Tok::End, .. })) { return; }
            (self.until, self.level) = (None, 0);
            let was = (self.i, self.line, self.after, self.head);
            match self.next() {
                Ok(t) => self.all.push(t),
                Err(Stop::Need) => { (self.i, self.line, self.after, self.head) = was; self.soon.line = self.line; return; }
                Err(s) => self.rest = s,
            }
        }
    }

    fn wrong<T>(&self, why: impl Into<String>) -> Is<T> { Err(Stop::Wrong(Wrong { line: self.line, why: why.into() })) }
    fn need<T>(&mut self, why: &str, until: Option<char>) -> Is<T> { if self.whole { self.wrong(why) } else { self.until = until; Err(Stop::Need) } }
    fn left(&self) -> &str { &self.src[self.i..] }
    fn peek(&self, n: usize) -> Option<char> { self.left().chars().nth(n) }

    /// White space and comments. True when a line ended in it.
    fn space(&mut self) -> Is<bool> {
        let mut new_line = false;
        loop {
            let rest = self.left();
            match rest.chars().next() {
                Some('\n') => { new_line = true; self.line += 1; self.i += 1; }
                Some(c) if is_space(c) => self.i += c.len_utf8(),
                Some('/') if rest.starts_with("//") => match rest.find('\n') { Some(n) => self.i += n, None if self.whole => self.i = self.src.len(), None => return self.need("", Some('\n')) },
                Some('#') if self.i == 0 && rest.starts_with("#!") => match rest.find('\n') { Some(n) => self.i += n, None => return self.need("nothing stands after the first line", Some('\n')) },
                Some('/') if rest.starts_with("/*") => match rest.find("*/") {
                    Some(n) => { let lines = rest[..n].matches('\n').count(); new_line |= lines > 0; self.line += lines as Line; self.i += n + 2; }
                    None => return self.need("a comment without its */", Some('/')),
                },
                Some('/') if rest.len() == 1 && !self.whole => return Err(Stop::Need),
                _ => return Ok(new_line),
            }
        }
    }

    fn next(&mut self) -> Is<Token> {
        let new_line = self.space()?;
        if self.after == After::Brace { self.after = if new_line { After::Open } else { After::Value }; }
        let (from, line) = (self.i, self.line);
        let tok = self.token()?;
        // What reaches the end of what has come may go on: "ope" may become "open", "<" may become "<=".
        if !self.whole && self.i == self.src.len() && !matches!(tok, Tok::Str(_) | Tok::Template(..) | Tok::Mark(";" | "}" | ")" | "]" | "," | "{" | "(" | "[")) { return Err(Stop::Need); }
        self.after = match &tok {
            Tok::Mark("(") => { self.open.push(self.head); After::Open }
            Tok::Mark(")") => if self.open.pop() == Some(true) { After::Open } else { After::Value },
            Tok::Mark("}") => After::Brace,
            Tok::Mark(m) => if matches!(*m, "]" | "++" | "--") { After::Value } else { After::Open },
            Tok::Name(n) => if matches!(&**n, "return" | "typeof" | "case" | "in" | "of" | "delete" | "void" | "throw" | "else" | "do" | "new" | "await" | "instanceof") { After::Open } else { After::Value },
            _ => After::Value,
        };
        self.head = matches!(&tok, Tok::Name(n) if matches!(&**n, "if" | "while" | "for"));
        Ok(Token { tok, line, from, to: self.i, new_line })
    }

    /// The same text is the same piece of memory wherever it stands, so that names are told apart by where they are.
    fn one(&mut self, from: usize, to: usize) -> Rc<str> { self.names.one(&self.src[from..to]) }

    fn token(&mut self) -> Is<Tok> {
        let Some(c) = self.peek(0) else { return if self.whole { Ok(Tok::End) } else { Err(Stop::Need) } };
        if c.is_alphabetic() || c == '_' || c == '$' {
            let from = self.i;
            self.i += self.left().find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(self.src.len() - self.i);
            return Ok(Tok::Name(self.one(from, self.i)));
        }
        if c.is_ascii_digit() || (c == '.' && self.peek(1).is_some_and(|d| d.is_ascii_digit())) { return self.number(); }
        match c {
            '"' | '\'' => return self.text(c),
            '`' => return self.template(),
            '/' if self.after != After::Value => return self.regex(),
            // Models sometimes write the quotes of a printed page.
            '“' | '”' | '‘' | '’' => return self.wrong("curly quotes: write texts between \" or `"),
            '#' if !self.whole && self.i == 0 && self.src.len() == 1 => return Err(Stop::Need),
            '#' => return self.wrong("'#' has no meaning here: a comment begins with //"),
            '?' if self.left().starts_with("?.") && self.peek(2).is_some_and(|d| d.is_ascii_digit()) => { self.i += 1; return Ok(Tok::Mark("?")); }
            _ => {}
        }
        // ".." may become "...", which none of the marks before it says.
        if !self.whole && self.left().len() < 4 && MARKS.iter().any(|m| m.len() > self.left().len() && m.starts_with(self.left())) { return Err(Stop::Need); }
        match MARKS.iter().find(|m| self.left().starts_with(**m)) {
            Some(m) => { self.i += m.len(); Ok(Tok::Mark(m)) }
            None => self.wrong(format!("'{c}' has no meaning here")),
        }
    }

    fn number(&mut self) -> Is<Tok> {
        let b = &self.src.as_bytes()[self.i..];
        let mut n = 0;
        let run = |n: &mut usize, is: fn(&u8) -> bool| while b.get(*n).is_some_and(|c| is(c) || *c == b'_') { *n += 1; };
        let radix = match b { [b'0', b'x' | b'X', ..] => 16, [b'0', b'b' | b'B', ..] => 2, [b'0', b'o' | b'O', ..] => 8, _ => 10 };
        if radix != 10 { n = 2; run(&mut n, u8::is_ascii_alphanumeric); }
        else {
            run(&mut n, u8::is_ascii_digit);
            if b.get(n) == Some(&b'.') { n += 1; run(&mut n, u8::is_ascii_digit); }
            if matches!(b.get(n), Some(b'e' | b'E')) { let m = n + 1 + matches!(b.get(n + 1), Some(b'+' | b'-')) as usize; if b.get(m).is_some_and(u8::is_ascii_digit) { n = m; run(&mut n, u8::is_ascii_digit); } }
        }
        // More of it may come.
        if !self.whole && matches!(b.get(n..).unwrap_or_default(), [] | [b'e' | b'E'] | [b'e' | b'E', b'+' | b'-']) { return Err(Stop::Need); }
        let text = self.src[self.i..self.i + n].replace('_', "");
        self.i += n;
        // 5n is a number here like all others.
        if self.src.as_bytes().get(self.i) == Some(&b'n') { self.i += 1; }
        let digits = text.get(2..).unwrap_or("");
        let v = if radix == 10 { text.parse().ok() } else if digits.is_empty() { None } else { digits.chars().try_fold(0.0, |n, c| c.to_digit(radix).map(|d| n * radix as f64 + d as f64)) };
        let more: String = self.left().chars().take_while(|c| c.is_alphanumeric()).take(20).collect();
        match v {
            Some(v) if more.is_empty() => Ok(Tok::Num(v)),
            _ if !self.whole && more.len() == self.left().len() && more.chars().count() < 20 => Err(Stop::Need),
            _ => self.wrong(format!("{text}{more} is no number")),
        }
    }

    /// One character after a backslash. The end of a line stands for nothing.
    fn escaped(&mut self, out: &mut String, end: char) -> Is<()> {
        self.i += 1;
        let Some(c) = self.peek(0) else { return self.need("a text without an end", Some(end)) };
        self.i += c.len_utf8();
        match c {
            'n' => out.push('\n'), 't' => out.push('\t'), 'r' => out.push('\r'), 'b' => out.push('\u{8}'), 'f' => out.push('\u{c}'), 'v' => out.push('\u{b}'), '0' => out.push('\0'),
            '\n' => self.line += 1,
            '\r' => {}
            'x' | 'u' => {
                let first = self.hex(c, end)?;
                let mut code = first;
                if (0xD800..0xDC00).contains(&first) && self.left().starts_with("\\u") {
                    let was = self.i;
                    self.i += 2;
                    let second = self.hex('u', end)?;
                    if (0xDC00..0xE000).contains(&second) { code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00); } else { self.i = was; }
                }
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            c => out.push(c),
        }
        Ok(())
    }

    fn hex(&mut self, kind: char, end: char) -> Is<u32> {
        let rest = self.left();
        let (from, to, next) = if kind == 'u' && rest.starts_with('{') { let Some(n) = rest.find('}') else { return self.need("\\u{ without its }", Some(end)) }; (1, n, n + 1) } else { let n = if kind == 'x' { 2 } else { 4 }; (0, n, n) };
        if rest.len() < to { return self.need("an escape without its digits", Some(end)); }
        match rest.get(from..to).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit())).and_then(|h| u32::from_str_radix(h, 16).ok()) {
            Some(v) => { self.i += next; Ok(v) }
            None => self.wrong(format!("\\{kind} needs {} digits after it. In a path write \\\\ for each \\, or /", if kind == 'x' { "two" } else { "four" })),
        }
    }

    /// "C:\Users\Anna" with single backslashes means one thing only, and not what the escapes would make of it.
    fn is_path(&self) -> bool { let b = &self.src.as_bytes()[self.i..]; matches!(b, [d, b':', b'\\', n, ..] if d.is_ascii_alphabetic() && n.is_ascii_alphabetic() && !b"nrtbfvux".contains(n)) }

    fn text(&mut self, quote: char) -> Is<Tok> {
        self.i += 1;
        let from = self.i;
        if self.left().len() < 4 && !self.left().contains(quote) { return self.need("a text without its last quote", None); }
        let path = self.is_path();
        let mut out = String::new();
        loop {
            match self.peek(0) {
                None => return self.need("a text without its last quote", Some(quote)),
                Some(c) if c == quote => {
                    self.i += 1;
                    // Short ones are often keys.
                    return Ok(Tok::Str(if out.len() == self.i - 1 - from && out.len() <= 40 { self.one(from, self.i - 1) } else { out.into() }));
                }
                Some('\n') => return self.wrong("a text in quotes ends on the line it began on. Write \\n in it, or put the text between ` and `"),
                Some('\\') if !path => self.escaped(&mut out, quote)?,
                Some(c) => { out.push(c); self.i += c.len_utf8(); }
            }
        }
    }

    fn template(&mut self) -> Is<Tok> {
        self.level += 1;
        if self.level > 30 { return self.wrong("too much inside of each other"); }
        let (open, after) = (std::mem::take(&mut self.open), self.after);
        let r = self.template_parts();
        self.level -= 1;
        (self.open, self.after) = (open, after);
        r.map(|t| Tok::Template(Box::new(t)))
    }
    fn template_parts(&mut self) -> Is<Template> {
        self.i += 1;
        // After a value it belongs to a function, such as String.raw, and that takes it as it was written.
        let tagged = self.after == After::Value;
        let (mut t, mut out, mut from) = (Template::default(), String::new(), self.i);
        if self.left().len() < 4 && !self.left().contains('`') { return self.need("a text without its last `", None); }
        let path = self.is_path();
        loop {
            match self.peek(0) {
                None => return self.need("a text without its last `", Some('`')),
                Some('`') => { t.raw.push(self.src[from..self.i].replace('\r', "").into()); t.texts.push(out.into()); self.i += 1; return Ok(t); }
                Some('\\') if !path => {
                    let (i, line) = (self.i, self.line);
                    match self.escaped(&mut out, '`') { Err(Stop::Wrong(_)) if tagged => { (self.i, self.line) = (i + 1, line); out.push('\\'); } r => r? }
                }
                Some('$') if self.left().starts_with("${") => {
                    t.raw.push(self.src[from..self.i].replace('\r', "").into());
                    self.i += 2;
                    self.after = After::Open;
                    // The words inside tell where it ends: a } in a text of its own does not end it.
                    let (mut depth, mut inner) = (0, Vec::new());
                    loop {
                        let mut n = self.next()?;
                        match n.tok {
                            Tok::Mark("{") => depth += 1,
                            Tok::Mark("}") if depth == 0 => { n.tok = Tok::End; inner.push(n); break; }
                            Tok::Mark("}") => depth -= 1,
                            Tok::End => return self.wrong("${ without its }"),
                            _ => {}
                        }
                        inner.push(n);
                    }
                    t.between.push(inner);
                    t.texts.push(std::mem::take(&mut out).into());
                    from = self.i;
                }
                Some(c) => { if c == '\n' { self.line += 1; } if c != '\r' { out.push(c); } self.i += c.len_utf8(); }
            }
        }
    }

    fn regex(&mut self) -> Is<Tok> {
        let from = self.i + 1;
        let (mut i, mut in_class) = (from, false);
        loop {
            match self.src[i..].chars().next() {
                None => return self.need("a pattern without its last /", Some('/')),
                Some('\n') => return self.wrong("a pattern without its last /"),
                Some('\\') => { i += 1; let Some(c) = self.src[i..].chars().next() else { return self.need("a pattern without its last /", None) }; i += c.len_utf8(); }
                Some('[') => { in_class = true; i += 1; }
                Some(']') => { in_class = false; i += 1; }
                Some('/') if !in_class => break,
                Some(c) => i += c.len_utf8(),
            }
        }
        let flags = &self.src[i + 1..];
        let n = flags.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(flags.len());
        self.i = i + 1 + n;
        Ok(Tok::Regex(self.one(from, i), self.one(i + 1, self.i)))
    }
}
