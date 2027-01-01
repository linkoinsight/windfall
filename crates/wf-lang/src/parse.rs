use crate::ast::*;
use crate::lex::{Stop, Tok, Token, Tokens, Wrong};
use crate::value::Much;
use std::cell::Cell;
use std::rc::Rc;

pub type Is<T> = Result<T, Stop>;

/// A whole script at once, to see whether it can be read.
pub fn parse(src: &str) -> Result<Vec<Stmt>, Wrong> {
    let mut t = Tokens::new();
    t.push(src);
    t.close();
    let mut p = Parser::new(&t, 0);
    let mut all = Vec::new();
    loop {
        match p.over().and_then(|over| if over { Ok(None) } else { p.statement().map(Some) }) { Ok(Some(s)) => all.push(s), Ok(None) => return Ok(all), Err(Stop::Wrong(w)) => return Err(w), Err(Stop::Need) => return Err(Wrong { line: 1, why: "it ends too early".into() }) }
    }
}

/// What a function has to know of itself, gathered while it is read.
#[derive(Default)]
pub struct Facts { pub vars: Vec<Rc<str>>, this: bool, args: bool, /** How many functions stand in it. */ pub made: u32 }

pub struct Parser<'a> { all: &'a [Token], rest: &'a Stop, soon: Option<&'a Token>, src: &'a str, pub at: usize, in_ok: bool, depth: u32, pub facts: Facts,
    /// Asked again and again whether to go on: a statement may be as long as a script.
    pub go_on: Option<&'a dyn Fn() -> bool>, values: u32,
}

/// So many statements, brackets and the like may stand inside of each other.
pub const DEEPEST: u32 = 250;
/// More signs in a row than this (a + b + c …) are too many.
const LONG: usize = 1500;

impl<'a> Parser<'a> {
    pub fn new(t: &'a Tokens, at: usize) -> Self { Parser { all: &t.all, rest: &t.rest, soon: t.is_soon().then_some(&t.soon), src: &t.src, at, in_ok: true, depth: 0, facts: Facts::default(), go_on: None, values: 0 } }

    fn peek(&self) -> Is<&'a Token> { self.look(0) }
    fn look(&self, n: usize) -> Is<&'a Token> {
        let i = self.at + n;
        if let Some(t) = self.all.get(i).or(self.soon.filter(|_| i == self.all.len())).or(self.all.last().filter(|t| matches!(t.tok, Tok::End))) { return Ok(t); }
        Err(match self.rest { Stop::Need => Stop::Need, Stop::Wrong(w) => Stop::Wrong(w.clone()) })
    }
    pub fn take(&mut self) -> Is<&'a Token> { let t = self.peek()?; self.at += 1; Ok(t) }
    fn mark(&self, n: usize, m: &str) -> Is<bool> { Ok(matches!(&self.look(n)?.tok, Tok::Mark(x) if *x == m)) }
    pub fn is(&self, m: &str) -> Is<bool> { self.mark(0, m) }
    fn word(&self) -> Is<&'a str> { Ok(if let Tok::Name(n) = &self.peek()?.tok { n } else { "" }) }
    pub fn is_word(&self, w: &str) -> Is<bool> { Ok(self.word()? == w) }
    pub fn eat(&mut self, m: &str) -> Is<bool> { let yes = self.is(m)?; self.at += yes as usize; Ok(yes) }
    pub fn eat_word(&mut self, w: &str) -> Is<bool> { let yes = self.is_word(w)?; self.at += yes as usize; Ok(yes) }
    pub fn line(&self) -> Is<Line> { Ok(self.peek()?.line) }
    pub fn wrong<T>(&self, why: impl Into<String>) -> Is<T> { let line = self.all.get(self.at).or(self.all.last()).map_or(1, |t| t.line); Err(Stop::Wrong(Wrong { line, why: why.into() })) }
    pub fn unexpected<T>(&self, wanted: &str) -> Is<T> {
        let got = match &self.peek()?.tok {
            Tok::Soon => return Err(Stop::Need),
            Tok::End => "the end".to_string(), Tok::Mark(m) => format!("'{m}'"), Tok::Name(n) => format!("'{n}'"), Tok::Num(n) => format!("the number {}", crate::value::number(*n)),
            Tok::Str(s) => format!("the text \"{}\"", wf_base::text::cut(s, 30)), Tok::Template(..) => "a text".into(), Tok::Regex(..) => "a pattern".into(),
        };
        let hint = self.meant(wanted)?;
        self.wrong(format!("{wanted} was expected, and {got} stands there{}", if !hint.is_empty() { hint.into() } else if matches!(wanted, "')'" | "']'" | "'}'") { self.open() } else { self.word_meant(wanted) }))
    }
    /// What is written instead of this by those who come from another language, or in a hurry.
    fn meant(&self, wanted: &str) -> Is<&'static str> {
        let (before, t) = (self.at.checked_sub(1).and_then(|i| self.all.get(i)), self.peek()?);
        let touching = before.is_some_and(|b| b.to == t.from);
        let last = match before.map(|b| &b.tok) { Some(Tok::Name(n)) => n, Some(Tok::Mark(m)) => *m, Some(Tok::Str(_)) => "\"", _ => "" };
        Ok(match (last, self.word()?) {
            (_, "and") => ": write && for it", (_, "or") => ": write || for it", (_, "not") | ("not", _) => ": write ! for it", (_, "elif") | ("elif" | "elsif" | "elseif", _) => ": write else if (…) { … }", (_, "then" | "do") => ": the part that is done stands in { }", (_, "as") => ": leave out the type",
            ("if" | "while" | "switch", _) if wanted == "'('" => ": what is asked stands in ( ), and what is done in { }", ("for", _) if wanted == "'('" => ": write for (const x of list) { … }",
            ("def" | "fn" | "func" | "sub", _) => ": write function name(…) { … }", ("lambda", _) => ": write x => …", ("from", _) => ": nothing can be imported, everything there is stands ready",
            ("\"", w) if touching && !w.is_empty() => ": the text ended before it. A quote inside of a text is written \\' or \\\"", ("f", _) if touching && matches!(t.tok, Tok::Str(_)) => ": a text with values in it is written `…${value}…`",
            (")", _) if matches!(t.tok, Tok::Mark(":")) => ": what is done stands in { }", ("=", _) if matches!(t.tok, Tok::Mark(">")) => ": write => in one", _ => "",
        })
    }
    /// The word of the language that was meant, for a statement that begins with something like it: retrun x.
    fn word_meant(&self, wanted: &str) -> String {
        let Some(Token { tok: Tok::Name(n), .. }) = self.at.checked_sub(1).and_then(|i| self.all.get(i)) else { return String::new() };
        if wanted != "a new line or ;" || is_reserved(n) { return String::new(); }
        crate::methods::nearest(n, "const let var function return throw else switch case catch finally async await typeof".split(' ')).filter(|m| **m != **n).map_or(String::new(), |m| format!(". Did you mean {m} instead of {n}?"))
    }
    /// Which bracket is still open, when it is in another line.
    fn open(&self) -> String {
        let (mut inside, here) = (0, self.line().unwrap_or(0));
        for t in self.all.iter().take(self.at).rev() {
            match t.tok { Tok::Mark(")" | "]" | "}") => inside += 1, Tok::Mark(m @ ("(" | "[" | "{")) => { if inside == 0 { return if t.line == here { String::new() } else { format!(": the {m} of line {} is still open", t.line) }; } inside -= 1; } _ => {} }
        }
        String::new()
    }
    pub fn must(&mut self, m: &str) -> Is<()> { if self.eat(m)? { Ok(()) } else { self.unexpected(&format!("'{m}'")) } }
    fn name(&mut self) -> Is<Rc<str>> {
        let Tok::Name(n) = &self.peek()?.tok else { return self.unexpected("a name") };
        if is_reserved(n) { return self.wrong(format!("'{n}' is a word of the language and no name")); }
        self.at += 1;
        Ok(n.clone())
    }
    fn deeper(&mut self) -> Is<()> { self.depth += 1; if self.depth > DEEPEST || crate::bounds::stack_is_short() { self.wrong("too much inside of each other") } else { Ok(()) } }
    /// Whether nothing more comes. A lonely ; is passed over.
    pub fn over(&mut self) -> Is<bool> { while self.eat(";")? {} Ok(matches!(self.peek()?.tok, Tok::End)) }

    // ---- statements

    pub fn block(&mut self) -> Is<Block> {
        self.must("{")?;
        let mut all = Much(Vec::new());
        while !self.eat("}")? { all.0.push(self.in_block()?); }
        Ok(block_of(all.all()))
    }
    /// A statement where a } may stand too.
    pub fn in_block(&mut self) -> Is<Stmt> { if matches!(self.peek()?.tok, Tok::End) { return self.unexpected("'}'"); } self.statement() }

    /// The end of a statement: ; or a new line or what closes the block.
    fn end(&mut self) -> Is<()> {
        if self.eat(";")? { return Ok(()); }
        let t = self.peek()?;
        if t.new_line || matches!(t.tok, Tok::End | Tok::Mark("}")) { Ok(()) } else { self.unexpected("a new line or ;") }
    }
    pub fn statement(&mut self) -> Is<Stmt> {
        self.deeper()?;
        let t = self.peek()?;
        let kind = self.kind()?;
        self.depth -= 1;
        Ok(Stmt { line: t.line, at: t.from as u32, kind })
    }

    /// How a statement begins: its line, its place, and the word that says what it is. A name with a : after it is taken, and is ":".
    pub fn begins(&mut self) -> Is<(Line, u32, &'static str, Option<Rc<str>>)> {
        let t = self.peek()?;
        let word = match &t.tok {
            Tok::Soon => return Err(Stop::Need),
            Tok::End => return self.unexpected("'}'"),
            Tok::Mark("{") => "{",
            Tok::Name(n) => match ["if", "while", "do", "for", "try", "switch"].iter().find(|w| ***w == **n) { Some(w) => w, None => { let l = self.label()?; return Ok((t.line, t.from as u32, if l.is_some() { ":" } else { "" }, l)); } },
            _ => "",
        };
        Ok((t.line, t.from as u32, word, None))
    }

    fn kind(&mut self) -> Is<Kind> {
        let word = match &self.peek()?.tok { Tok::Name(n) => n, Tok::Mark("{") => return self.block().map(Kind::Block), Tok::Mark(";") => { self.at += 1; return Ok(Kind::Empty); } _ => return self.expression_statement() };
        match &**word {
            "let" | "const" | "var" => {
                self.at += 1;
                let d = decl(word);
                let all = self.declared(d)?;
                self.end()?;
                Ok(Kind::Decl(d, all))
            }
            "function" => { let f = self.function(false)?; if f.name.is_empty() { return self.wrong("a function needs a name here"); } Ok(Kind::Func(Rc::new(f))) }
            "async" if matches!(&self.look(1)?.tok, Tok::Name(n) if &**n == "function") => { self.at += 1; let f = self.function(true)?; Ok(Kind::Func(Rc::new(f))) }
            "if" => {
                self.at += 1;
                let c = self.in_parens()?;
                let yes = Box::new(self.statement()?);
                let no = if self.eat_word("else")? { Some(Box::new(self.statement()?)) } else { None };
                Ok(Kind::If(c, yes, no))
            }
            "while" => { self.at += 1; let c = self.in_parens()?; Ok(Kind::While(c, Box::new(self.statement()?))) }
            "do" => { self.at += 1; let body = Box::new(self.statement()?); Ok(Kind::DoWhile(body, self.do_while()?)) }
            "for" => { let made = self.facts.made; let h = self.head()?; let body = Box::new(self.statement()?); if let Head::Three(_, _, _, keeps) = &h { keeps.set(self.facts.made > made); } Ok(Kind::For(Box::new(h), body)) }
            "return" => { self.at += 1; let v = if self.is_over()? { None } else { Some(self.expr()?) }; self.end()?; Ok(Kind::Return(v)) }
            "break" | "continue" => {
                self.at += 1;
                let to = if self.is_over()? { None } else { Some(self.name()?) };
                self.end()?;
                Ok(if &**word == "break" { Kind::Break(to) } else { Kind::Continue(to) })
            }
            "throw" => { self.at += 1; let v = self.expr()?; self.end()?; Ok(Kind::Throw(v)) }
            "try" => {
                self.at += 1;
                let body = self.block()?;
                let caught = if self.eat_word("catch")? { Some((self.catch_name()?, self.block()?)) } else { None };
                let last = if self.eat_word("finally")? { Some(self.block()?) } else { None };
                if caught.is_none() && last.is_none() { return self.unexpected("'catch'"); }
                Ok(Kind::Try(Box::new(Try { body, caught, last })))
            }
            "switch" => {
                self.at += 1;
                let on = self.in_parens()?;
                self.must("{")?;
                let mut cases = Vec::new();
                while !self.eat("}")? {
                    let when = self.case()?;
                    let mut body = Vec::new();
                    while !self.is_case_over()? { body.push(self.statement()?); }
                    cases.push(Case { when, body });
                }
                Ok(Kind::Switch(on, cases))
            }
            "class" => self.wrong("classes are not part of this language: use functions and objects"),
            "import" | "export" => self.wrong("nothing can be imported: everything there is stands ready"),
            _ => { if let Some(l) = self.label()? { return Ok(Kind::Label(l, Box::new(self.statement()?))); } self.expression_statement() }
        }
    }

    /// A name and a colon: a place that break and continue can name.
    pub fn label(&mut self) -> Is<Option<Rc<str>>> { if let Tok::Name(n) = &self.peek()?.tok && !is_reserved(n) && self.mark(1, ":")? { self.at += 2; return Ok(Some(n.clone())); } Ok(None) }
    fn do_while(&mut self) -> Is<Expr> { if !self.eat_word("while")? { return self.unexpected("'while'"); } let c = self.in_parens()?; self.eat(";")?; Ok(c) }
    /// What follows `do { … }`.
    pub fn after_do(&mut self) -> Is<Expr> { self.do_while() }
    pub fn catch_name(&mut self) -> Is<Option<Pattern>> { Ok(if self.eat("(")? { let p = self.pattern()?; self.must(")")?; Some(p) } else { None }) }
    /// case x: or default:
    pub fn case(&mut self) -> Is<Option<Expr>> { let when = if self.eat_word("default")? { None } else if self.eat_word("case")? { Some(self.expr()?) } else { return self.unexpected("'case'"); }; self.must(":")?; Ok(when) }
    pub fn is_case_over(&self) -> Is<bool> { Ok(self.is("}")? || matches!(self.word()?, "case" | "default") || matches!(self.peek()?.tok, Tok::End)) }

    fn is_over(&self) -> Is<bool> { let t = self.peek()?; Ok(t.new_line || matches!(t.tok, Tok::End | Tok::Mark(";" | "}"))) }
    fn expression_statement(&mut self) -> Is<Kind> { let e = self.expr()?; self.end()?; Ok(Kind::Expr(e)) }
    pub fn in_parens(&mut self) -> Is<Expr> { self.must("(")?; let e = self.expr()?; self.must(")")?; Ok(e) }

    fn declared(&mut self, d: Decl) -> Is<Vec<(Pattern, Option<Expr>)>> {
        let mut all = Vec::new();
        loop {
            let p = self.pattern()?;
            if self.is(":")? { return self.wrong("types are not part of this language: leave out what stands after the ':'"); }
            let v = if self.eat("=")? { Some(called_as(self.one()?, &p)) } else { None };
            if v.is_none() && self.in_ok && (d == Decl::Const || !matches!(p, Pattern::Name(_))) { return self.unexpected("'='"); }
            if d == Decl::Var { names_in(&p, &mut self.facts.vars); }
            all.push((p, v));
            if !self.eat(",")? { return Ok(all); }
        }
    }

    /// for ( … ), up to the bracket that closes it.
    pub fn head(&mut self) -> Is<Head> {
        self.at += 1;
        self.eat_word("await")?;
        self.must("(")?;
        let t = self.peek()?;
        let of = |kind| Some(Stmt { line: t.line, at: t.from as u32, kind });
        let made = self.facts.made;
        let first = if self.is(";")? { None }
        else if matches!(self.word()?, "let" | "const" | "var") {
            let d = decl(self.word()?);
            self.at += 1;
            self.in_ok = false;
            let mut all = self.declared(d)?;
            self.in_ok = true;
            if all.len() == 1 && all[0].1.is_none() && matches!(self.word()?, "of" | "in") { return self.each(Some(d), all.remove(0).0); }
            of(Kind::Decl(d, all))
        } else {
            self.in_ok = false;
            let e = self.expr()?;
            self.in_ok = true;
            if matches!(self.word()?, "of" | "in") { let p = self.as_pattern(e)?; return self.each(None, p); }
            of(Kind::Expr(e))
        };
        self.must(";")?;
        let c = if self.is(";")? { None } else { Some(self.expr()?) };
        self.must(";")?;
        let step = if self.is(")")? { None } else { Some(self.expr()?) };
        self.must(")")?;
        Ok(Head::Three(first, c, step, Cell::new(self.facts.made > made)))
    }
    fn each(&mut self, d: Option<Decl>, p: Pattern) -> Is<Head> {
        let of = self.eat_word("of")? || { self.at += 1; false };
        let over = self.expr()?;
        self.must(")")?;
        Ok(Head::Each(of, d, p, over))
    }

    // ---- patterns

    fn pattern(&mut self) -> Is<Pattern> {
        self.deeper()?;
        let p = self.any_pattern()?;
        self.depth -= 1;
        Ok(p)
    }
    fn any_pattern(&mut self) -> Is<Pattern> {
        if self.eat("[")? {
            let (mut all, mut rest) = (Vec::new(), None);
            while !self.eat("]")? {
                if self.eat(",")? { all.push(None); continue; }
                if self.eat("...")? { rest = Some(Box::new(self.pattern()?)); self.eat(",")?; self.must("]")?; break; }
                let p = self.pattern()?;
                let or = self.otherwise(&p)?;
                all.push(Some((p, or)));
                if !self.eat(",")? { self.must("]")?; break; }
            }
            return Ok(Pattern::List(all, rest));
        }
        if self.eat("{")? {
            let (mut all, mut rest) = (Vec::new(), None);
            while !self.eat("}")? {
                if self.eat("...")? { rest = Some(self.name()?); self.eat(",")?; self.must("}")?; break; }
                let (key, short) = self.key()?;
                let p = if self.eat(":")? { self.pattern()? } else if let Some(n) = short { if is_reserved(&n) { self.at -= 1; return self.wrong(format!("'{n}' is a word of the language and no name: write {n}: and a name")); } Pattern::Name(n) } else { return self.unexpected("':'"); };
                let or = self.otherwise(&p)?;
                all.push((key, p, or));
                if !self.eat(",")? { self.must("}")?; break; }
            }
            return Ok(Pattern::Map(all, rest));
        }
        self.name().map(Pattern::Name)
    }
    fn otherwise(&mut self, p: &Pattern) -> Is<Option<Expr>> { if self.eat("=")? { Ok(Some(called_as(self.one()?, p))) } else { Ok(None) } }
    /// The key of an object, and the name when it can stand for its value too.
    fn key(&mut self) -> Is<(Expr, Option<Rc<str>>)> {
        let k = match &self.peek()?.tok {
            Tok::Name(n) => (Expr::Str(n.clone()), Some(n.clone())), Tok::Str(s) => (Expr::Str(s.clone()), None), Tok::Num(n) => (Expr::Str(crate::value::number(*n).into()), None),
            Tok::Mark("[") => { self.at += 1; let e = self.one()?; self.must("]")?; return Ok((e, None)); }
            _ => return self.unexpected("a name"),
        };
        self.at += 1;
        Ok(k)
    }

    /// [a, b] = … is read as a list first.
    fn as_pattern(&self, e: Expr) -> Is<Pattern> {
        let with = |e: Expr| -> Is<(Pattern, Option<Expr>)> { match e { Expr::Assign(None, t, v, _) => Ok((match *t { Target::Pattern(x) => x, Target::Expr(x) => self.as_pattern(x)? }, Some(*v))), e => Ok((self.as_pattern(e)?, None)) } };
        match e {
            Expr::Name(n) => Ok(Pattern::Name(n.text)),
            Expr::List(items) => {
                let (mut all, mut rest) = (Vec::new(), None);
                for i in items { match i { Item::One(Expr::Undefined) => all.push(None), Item::One(e) => all.push(Some(with(e)?)), Item::Spread(e) => rest = Some(Box::new(self.as_pattern(e)?)) } }
                Ok(Pattern::List(all, rest))
            }
            Expr::Map(props) => {
                let (mut all, mut rest) = (Vec::new(), None);
                for p in props { match p { Prop::Pair(k, v) => { let (p, d) = with(v)?; all.push((k, p, d)); } Prop::Spread(Expr::Name(n)) => rest = Some(n.text), Prop::Spread(_) => return self.wrong("a name was expected after ...") } }
                Ok(Pattern::Map(all, rest))
            }
            e @ Expr::Member(..) => Ok(Pattern::Place(Box::new(e))),
            _ => self.wrong("nothing can be put in there"),
        }
    }

    // ---- expressions

    pub fn expr(&mut self) -> Is<Expr> {
        let first = self.one()?;
        if !self.is(",")? { return Ok(first); }
        let mut all = vec![first];
        while self.eat(",")? { all.push(self.one()?); }
        Ok(Expr::Seq(all))
    }
    /// With `in` as it always is, also inside of the head of a for.
    fn freely<T>(&mut self, f: impl FnOnce(&mut Self) -> Is<T>) -> Is<T> { let was = std::mem::replace(&mut self.in_ok, true); let r = f(self)?; self.in_ok = was; Ok(r) }

    /// One expression, without a comma outside of brackets.
    fn one(&mut self) -> Is<Expr> {
        self.deeper()?;
        let r = self.assigned()?;
        self.depth -= 1;
        Ok(r)
    }

    fn assigned(&mut self) -> Is<Expr> {
        if let Some(f) = self.arrow()? { return Ok(f); }
        let line = self.line()?;
        let to = self.conditional()?;
        let Tok::Mark(m) = self.peek()?.tok else { return Ok(to) };
        let op = match m {
            "=" => None, "+=" => Some(Op::Add), "-=" => Some(Op::Sub), "*=" => Some(Op::Mul), "/=" => Some(Op::Div), "%=" => Some(Op::Rem), "**=" => Some(Op::Pow), "&&=" => Some(Op::And), "||=" => Some(Op::Or), "??=" => Some(Op::Else),
            "&=" => Some(Op::BitAnd), "|=" => Some(Op::BitOr), "^=" => Some(Op::BitXor), "<<=" => Some(Op::Shl), ">>=" => Some(Op::Shr), ">>>=" => Some(Op::UShr),
            _ => return Ok(to),
        };
        let target = match to {
            e @ (Expr::Name(..) | Expr::Member(..)) => Target::Expr(e),
            e @ (Expr::List(_) | Expr::Map(_)) if op.is_none() => Target::Pattern(self.as_pattern(e)?),
            _ => return self.wrong("nothing can be put in there"),
        };
        self.at += 1;
        let mut v = self.one()?;
        if let Target::Expr(Expr::Name(n)) = &target { v = called_as(v, &Pattern::Name(n.text.clone())); }
        Ok(Expr::Assign(op, Box::new(target), Box::new(v), line))
    }

    /// x => …, (a, b) => …, async () => …
    fn arrow(&mut self) -> Is<Option<Expr>> {
        let is_async = self.is_word("async")? && { let t = self.look(1)?; !t.new_line && match &t.tok { Tok::Mark("(") => true, Tok::Name(n) => &**n != "function", _ => false } };
        let n = is_async as usize;
        match &self.look(n)?.tok {
            Tok::Name(name) if !is_reserved(name) && self.mark(n + 1, "=>")? => {}
            Tok::Mark("(") => {
                if !matches!(self.look(n + 1)?.tok, Tok::Name(_) | Tok::Mark("[" | "{" | "..." | ")")) { return Ok(None); }
                // To the ) that belongs to it, and see whether => comes after.
                let (mut far, mut depth) = (n, 0);
                loop { match self.look(far)?.tok { Tok::Mark("(" | "[" | "{") => depth += 1, Tok::Mark(")" | "]" | "}") => { depth -= 1; if depth == 0 { break; } } Tok::End => return Ok(None), _ => {} } far += 1; }
                if !self.mark(far + 1, "=>")? { return Ok(None); }
            }
            _ => return Ok(None),
        }
        self.at += n;
        self.func(is_async, true, "".into(), self.at - n).map(|f| Some(Expr::Func(Rc::new(f))))
    }

    /// From its parameters on.
    fn func(&mut self, is_async: bool, arrow: bool, name: Rc<str>, from: usize) -> Is<Func> {
        let outer = std::mem::take(&mut self.facts);
        let (mut params, mut rest) = (Vec::new(), None);
        if self.eat("(")? {
            while !self.eat(")")? {
                if self.eat("...")? { rest = Some(self.pattern()?); self.must(")")?; break; }
                let p = self.pattern()?;
                if self.is(":")? || self.is("?")? { return self.wrong("types are not part of this language: leave out what stands after the name"); }
                let or = self.otherwise(&p)?;
                params.push((p, or));
                if !self.eat(",")? { self.must(")")?; break; }
            }
        } else { params.push((Pattern::Name(self.name()?), None)); }
        if arrow { self.must("=>")?; }
        let t = self.peek()?;
        let body = self.freely(|p| Ok(if !arrow || p.is("{")? { p.block()? } else { block_of(vec![Stmt { line: t.line, at: t.from as u32, kind: Kind::Return(Some(p.one()?)) }]) }))?;
        let mut f = std::mem::replace(&mut self.facts, outer);
        // The names of var that are parameters too are there already.
        f.vars.retain(|v| !params.iter().any(|(p, _)| matches!(p, Pattern::Name(n) if n == v)));
        if arrow { self.facts.this |= f.this; self.facts.args |= f.args; }
        self.facts.made += f.made + 1;
        let (from, to) = (self.all.get(from).map_or(0, |t| t.from), self.all.get(self.at - 1).map_or(0, |t| t.to));
        // One that is longer than this is never asked for its text.
        let text = self.src.get(from..to).filter(|t| t.len() < 20_000).unwrap_or("function() { … }").into();
        Ok(Func { name, params, rest, body: body.all, text, knows_itself: false, arrow, is_async, this: f.this && !arrow, args: f.args && !arrow, funcs: body.funcs, vars: f.vars })
    }

    fn function(&mut self, is_async: bool) -> Is<Func> {
        let from = self.at - is_async as usize;
        self.at += 1;
        if self.is("*")? { return self.wrong("functions that yield are not part of this language: put the things into a list"); }
        let name = if self.is("(")? { "".into() } else { self.name()? };
        if !self.is("(")? { return self.unexpected("'('"); }
        self.func(is_async, false, name, from)
    }

    fn conditional(&mut self) -> Is<Expr> {
        let c = self.binary(0)?;
        if !self.eat("?")? { return Ok(c); }
        let yes = self.freely(Self::one)?;
        self.must(":")?;
        Ok(Expr::If(Box::new(c), Box::new(yes), Box::new(self.one()?)))
    }

    fn operator(&self) -> Is<Option<(Op, u8)>> {
        Ok(Some(match &self.peek()?.tok {
            Tok::Mark(m) => match *m {
                "??" => (Op::Else, 1), "||" => (Op::Or, 2), "&&" => (Op::And, 3), "|" => (Op::BitOr, 4), "^" => (Op::BitXor, 5), "&" => (Op::BitAnd, 6),
                "==" => (Op::Eq, 7), "!=" => (Op::Ne, 7), "===" => (Op::Same, 7), "!==" => (Op::NotSame, 7),
                "<" => (Op::Lt, 8), "<=" => (Op::Le, 8), ">" => (Op::Gt, 8), ">=" => (Op::Ge, 8),
                "<<" => (Op::Shl, 9), ">>" => (Op::Shr, 9), ">>>" => (Op::UShr, 9), "+" => (Op::Add, 10), "-" => (Op::Sub, 10), "*" => (Op::Mul, 11), "/" => (Op::Div, 11), "%" => (Op::Rem, 11), "**" => (Op::Pow, 12),
                _ => return Ok(None),
            },
            Tok::Name(n) if &**n == "in" && self.in_ok => (Op::In, 8),
            Tok::Name(n) if &**n == "instanceof" => (Op::InstanceOf, 8),
            _ => return Ok(None),
        }))
    }

    fn binary(&mut self, least: u8) -> Is<Expr> {
        let mut left = self.unary()?;
        let mut n = 0;
        while let Some((op, level)) = self.operator()? {
            if level < least { break; }
            let line = self.line()?;
            self.at += 1;
            n += 1;
            if n > LONG { return self.wrong("too many of them in a row: put them into a list and use join or reduce"); }
            self.deeper()?;
            let right = self.binary(if op == Op::Pow { level } else { level + 1 })?;
            self.depth -= 1;
            left = Expr::Binary(op, Box::new(left), Box::new(right), line, std::cell::Cell::new(false));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Is<Expr> {
        self.values += 1;
        if self.values & 0x1FF == 0 && self.go_on.is_some_and(|f| !f()) { return self.wrong("stopped"); }
        let line = self.line()?;
        let op = match &self.peek()?.tok {
            Tok::Mark("!") => Un::Not, Tok::Mark("-") => Un::Neg, Tok::Mark("+") => Un::Plus, Tok::Mark("~") => Un::BitNot,
            Tok::Mark(m @ ("++" | "--")) => { let step = if *m == "++" { 1.0 } else { -1.0 }; self.at += 1; self.deeper()?; let to = self.unary()?; self.depth -= 1; return self.counted(step, false, to, line); }
            Tok::Name(n) => match &**n { "typeof" => Un::TypeOf, "void" => Un::Void, "delete" => Un::Delete, "await" => Un::Await, _ => return self.postfix() },
            _ => return self.postfix(),
        };
        self.at += 1;
        self.deeper()?;
        let of = self.unary()?;
        self.depth -= 1;
        Ok(match (op, of) { (Un::Neg, Expr::Num(n)) => Expr::Num(-n), (op, of) => Expr::Unary(op, Box::new(of), line) })
    }

    fn counted(&mut self, step: f64, old: bool, to: Expr, line: Line) -> Is<Expr> {
        if !matches!(to, Expr::Name(..) | Expr::Member(..)) { return self.wrong("only something with a name can be counted up or down"); }
        Ok(Expr::Count(step, old, Box::new(to), line))
    }

    fn postfix(&mut self) -> Is<Expr> {
        let line = self.line()?;
        let e = self.called()?;
        let t = self.peek()?;
        if t.new_line { return Ok(e); }
        let step = match t.tok { Tok::Mark("++") => 1.0, Tok::Mark("--") => -1.0, _ => return Ok(e) };
        self.at += 1;
        self.counted(step, true, e, line)
    }

    fn items(&mut self, close: &str) -> Is<Vec<Item>> {
        self.freely(|p| {
            let mut all = Much(Vec::new());
            while !p.eat(close)? {
                if close == "]" && p.eat(",")? { all.0.push(Item::One(Expr::Undefined)); continue; }
                all.0.push(if p.eat("...")? { Item::Spread(p.one()?) } else { Item::One(p.one()?) });
                if !p.eat(",")? { p.must(close)?; break; }
            }
            Ok(all.all())
        })
    }

    fn called(&mut self) -> Is<Expr> {
        let mut e = if self.is_word("new")? { self.new_one()? } else { self.primary()? };
        let (mut chain, mut n) = (false, 0);
        loop {
            let t = self.peek()?;
            let line = t.line;
            n += 1;
            if n > LONG { return self.wrong("too many of them in a row"); }
            match &t.tok {
                Tok::Mark(".") => { self.at += 1; let n = self.member_name()?; e = Expr::Member(Box::new(e), Box::new(Expr::Str(n)), false, line); }
                Tok::Mark("?.") => {
                    self.at += 1;
                    chain = true;
                    if self.eat("(")? { e = Expr::Call(Box::new(e), self.items(")")?, true, line); }
                    else if self.eat("[")? { let k = self.freely(Self::expr)?; self.must("]")?; e = Expr::Member(Box::new(e), Box::new(k), true, line); }
                    else { let n = self.member_name()?; e = Expr::Member(Box::new(e), Box::new(Expr::Str(n)), true, line); }
                }
                Tok::Mark("[") => { self.at += 1; let k = self.freely(Self::expr)?; self.must("]")?; e = Expr::Member(Box::new(e), Box::new(k), false, line); }
                Tok::Mark("(") => { self.at += 1; e = Expr::Call(Box::new(e), self.items(")")?, false, line); }
                Tok::Template(t) => { self.at += 1; let between = self.between(t)?; e = Expr::Tagged(Box::new(e), Box::new((t.texts.clone(), t.raw.clone())), between, line); }
                _ => return Ok(if chain { Expr::Chain(Box::new(e)) } else { e }),
            }
        }
    }

    fn member_name(&mut self) -> Is<Rc<str>> { if let Tok::Name(n) = &self.peek()?.tok { self.at += 1; Ok(n.clone()) } else { self.unexpected("a name") } }

    fn new_one(&mut self) -> Is<Expr> {
        let line = self.take()?.line;
        let mut of = self.primary()?;
        while self.eat(".")? { let n = self.member_name()?; of = Expr::Member(Box::new(of), Box::new(Expr::Str(n)), false, line); }
        let args = if self.eat("(")? { self.items(")")? } else { Vec::new() };
        Ok(Expr::New(Box::new(of), args, line))
    }

    /// What stands in each ${…} of a text.
    fn between(&mut self, t: &'a crate::lex::Template) -> Is<Vec<Expr>> {
        t.between.iter().map(|all| {
            let mut p = Parser { all, rest: self.rest, soon: None, src: self.src, at: 0, in_ok: true, depth: self.depth, facts: Facts::default(), go_on: self.go_on, values: self.values };
            p.deeper()?;
            let e = p.expr()?;
            if !matches!(p.peek()?.tok, Tok::End) { return p.unexpected("'}'"); }
            self.facts.this |= p.facts.this;
            self.facts.args |= p.facts.args;
            self.facts.made += p.facts.made;
            self.values = p.values;
            Ok(e)
        }).collect()
    }

    fn primary(&mut self) -> Is<Expr> {
        let t = self.peek()?;
        let e = match &t.tok {
            Tok::Num(n) => Expr::Num(*n),
            Tok::Str(s) => Expr::Str(s.clone()),
            Tok::Regex(p, f) => Expr::Regex(Box::new(Pat { source: p.clone(), flags: f.clone(), made: Default::default() })),
            Tok::Template(t) => { let all = self.between(t)?; Expr::Template(t.texts.clone(), all) }
            Tok::Mark("(") => { self.at += 1; let e = self.freely(Self::expr)?; self.must(")")?; return Ok(e); }
            Tok::Mark("[") => { self.at += 1; return self.items("]").map(Expr::List); }
            Tok::Mark("{") => return self.map(),
            Tok::Name(n) => match &**n {
                "true" | "false" => Expr::Bool(&**n == "true"),
                "null" => Expr::Null,
                "undefined" => Expr::Undefined,
                "this" => { self.facts.this = true; Expr::Name(Name::new(n.clone(), t.line)) }
                "function" => { let mut f = self.function(false)?; f.knows_itself = !f.name.is_empty(); return Ok(Expr::Func(Rc::new(f))); }
                "async" if matches!(&self.look(1)?.tok, Tok::Name(n) if &**n == "function") => { self.at += 1; let mut f = self.function(true)?; f.knows_itself = !f.name.is_empty(); return Ok(Expr::Func(Rc::new(f))); }
                "class" => return self.wrong("classes are not part of this language: use functions and objects"),
                "yield" | "super" => return self.wrong(format!("'{n}' is not part of this language: use functions and objects")),
                w if is_reserved(w) => return self.unexpected("a value"),
                _ => { self.facts.args |= &**n == "arguments"; Expr::Name(Name::new(n.clone(), t.line)) }
            },
            _ => return self.unexpected("a value"),
        };
        self.at += 1;
        Ok(e)
    }

    fn map(&mut self) -> Is<Expr> {
        self.must("{")?;
        self.freely(|p| {
            let mut all = Much(Vec::new());
            while !p.eat("}")? {
                if p.eat("...")? { all.0.push(Prop::Spread(p.one()?)); }
                else {
                    let from = p.at;
                    let named = |p: &Self| -> Is<bool> { Ok(matches!(p.look(1)?.tok, Tok::Name(_) | Tok::Str(_) | Tok::Mark("["))) };
                    let is_async = p.is_word("async")? && named(p)?;
                    if is_async { p.at += 1; }
                    if matches!(p.word()?, "get" | "set") && named(p)? { return p.wrong("get and set before a name are not part of this language: use a function"); }
                    if p.is("*")? { return p.wrong("functions that yield are not part of this language: put the things into a list"); }
                    let line = p.line()?;
                    let (k, short) = p.key()?;
                    let v = if p.eat(":")? { let v = p.one()?; if let Expr::Str(n) = &k { called_as(v, &Pattern::Name(n.clone())) } else { v } }
                    else if p.is("(")? { let name = if let Expr::Str(n) = &k { n.clone() } else { "".into() }; Expr::Func(Rc::new(p.func(is_async, false, name, from)?)) }
                    else if let Some(n) = short {
                        if is_reserved(&n) && &*n != "this" { p.at -= 1; return p.wrong(format!("'{n}' is a word of the language: write {n}: and a value")); }
                        p.facts.args |= &*n == "arguments";
                        // { a = 1 } is only a pattern.
                        if p.eat("=")? { Expr::Assign(None, Box::new(Target::Pattern(Pattern::Name(n))), Box::new(p.one()?), line) } else { match &*n { "undefined" => Expr::Undefined, _ => Expr::Name(Name::new(n, line)) } }
                    } else { return p.unexpected("':'"); };
                    all.0.push(Prop::Pair(k, v));
                }
                if !p.eat(",")? { p.must("}")?; break; }
            }
            Ok(Expr::Map(all.all()))
        })
    }
}

fn decl(w: &str) -> Decl { match w { "let" => Decl::Let, "const" => Decl::Const, _ => Decl::Var } }

pub fn block_of(all: Vec<Stmt>) -> Block { let funcs = all.iter().any(|s| matches!(s.kind, Kind::Func(_))); Block { own: funcs || all.iter().any(|s| matches!(s.kind, Kind::Decl(..))), funcs, all } }

/// A function without a name takes that of what it is put into.
fn called_as(mut e: Expr, p: &Pattern) -> Expr { if let (Expr::Func(f), Pattern::Name(n)) = (&mut e, p) && f.name.is_empty() && let Some(f) = Rc::get_mut(f) { f.name = n.clone(); } e }

pub fn names_in(p: &Pattern, to: &mut Vec<Rc<str>>) {
    match p {
        Pattern::Name(n) => if !to.contains(n) { to.push(n.clone()); },
        Pattern::Place(_) => {}
        Pattern::List(all, rest) => { for (p, _) in all.iter().flatten() { names_in(p, to); } if let Some(r) = rest { names_in(r, to); } }
        Pattern::Map(all, rest) => { for (_, p, _) in all { names_in(p, to); } to.extend(rest.clone()); }
    }
}

fn is_reserved(w: &str) -> bool {
    matches!(w, "break" | "case" | "catch" | "class" | "const" | "continue" | "default" | "delete" | "do" | "else" | "false" | "finally" | "for" | "function" | "if" | "in" | "instanceof" | "new" | "null" | "return" | "super" | "switch" | "this" | "throw" | "true" | "try" | "typeof" | "var" | "void" | "while")
}
