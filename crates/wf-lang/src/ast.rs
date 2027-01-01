use std::cell::Cell;
use std::rc::Rc;

/// Where something stands in the script: the line, counted from 1.
pub type Line = u32;

/// A name where it is used, and where it was found the last time: so many scopes up, and which one there. It is always checked, so what is
/// remembered may be wrong and is then only slower.
#[derive(Debug, Clone)]
pub struct Name { pub text: Rc<str>, pub line: Line, pub(crate) at: Cell<(u16, u16)> }
impl Name { pub(crate) fn new(text: Rc<str>, line: Line) -> Name { Name { text, line, at: Cell::new((0, u16::MAX)) } } }

#[derive(Debug, Clone)]
pub enum Pattern {
    Name(Rc<str>),
    List(Vec<Option<(Pattern, Option<Expr>)>>, Option<Box<Pattern>>),
    Map(Vec<(Expr, Pattern, Option<Expr>)>, Option<Rc<str>>),
    /// A place in something that is there already: [a.x, b[1]] = …
    Place(Box<Expr>),
}

#[derive(Debug, Clone, Default)]
pub struct Func {
    /// Its own, or that of what it was first put into. Empty when it has none.
    pub name: Rc<str>,
    pub params: Vec<(Pattern, Option<Expr>)>, pub rest: Option<Pattern>, pub body: Vec<Stmt>,
    /// The text it was written with.
    pub(crate) text: Rc<str>,
    /// Written as function name() { … } where a value stands: it can call itself by its name.
    pub(crate) knows_itself: bool,
    pub(crate) arrow: bool, pub(crate) is_async: bool,
    /// Whether this and arguments are used in it.
    pub(crate) this: bool, pub(crate) args: bool,
    /// Whether functions stand in the body as statements, and the names made with var anywhere in it.
    pub(crate) funcs: bool, pub(crate) vars: Vec<Rc<str>>,
}
impl Func {
    /// The text it was written with, for keeping it.
    pub fn source(&self) -> Option<&str> { if self.text.is_empty() { None } else { Some(&self.text) } }
}

/// A pattern, made ready the first time it is used.
#[derive(Clone)]
pub struct Pat { pub source: Rc<str>, pub flags: Rc<str>, pub(crate) made: std::cell::OnceCell<Rc<crate::regex::Regex>> }

impl std::fmt::Debug for Pat { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "/{}/{}", self.source, self.flags) } }

#[derive(Debug, Clone)]
pub enum Item { One(Expr), Spread(Expr) }
#[derive(Debug, Clone)]
pub enum Prop { Pair(Expr, Expr), Spread(Expr) }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op { Add, Sub, Mul, Div, Rem, Pow, Eq, Ne, Same, NotSame, Lt, Le, Gt, Ge, And, Or, Else, BitAnd, BitOr, BitXor, Shl, Shr, UShr, In, InstanceOf }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Un { Not, Neg, Plus, BitNot, TypeOf, Void, Delete, Await }

#[derive(Debug, Clone)]
pub enum Expr {
    Undefined, Null, Bool(bool), Num(f64), Str(Rc<str>),
    Template(Vec<Rc<str>>, Vec<Expr>),
    /// What stands before the text, the texts as they are meant and as they were written, and what stands between them: String.raw`C:\temp`.
    Tagged(Box<Expr>, Box<(Vec<Rc<str>>, Vec<Rc<str>>)>, Vec<Expr>, Line),
    Regex(Box<Pat>),
    Name(Name),
    List(Vec<Item>), Map(Vec<Prop>),
    Func(Rc<Func>),
    Unary(Un, Box<Expr>, Line),
    /// The step (+1 or −1), whether the old value is the answer, and what is changed.
    Count(f64, bool, Box<Expr>, Line),
    /// The last says that it met something else than numbers, and is not tried the short way again.
    Binary(Op, Box<Expr>, Box<Expr>, Line, Cell<bool>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(Option<Op>, Box<Target>, Box<Expr>, Line),
    /// The last says whether ?. stands before it.
    Member(Box<Expr>, Box<Expr>, bool, Line),
    Call(Box<Expr>, Vec<Item>, bool, Line),
    /// Everything from the first ?. on: when it stops there the whole is undefined.
    Chain(Box<Expr>),
    New(Box<Expr>, Vec<Item>, Line),
    Seq(Vec<Expr>),
}

#[derive(Debug, Clone)]
pub enum Target { Expr(Expr), Pattern(Pattern) }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decl { Let, Const, Var }

/// Its line, and how many bytes of the script stand before it.
#[derive(Debug, Clone)]
pub struct Stmt { pub line: Line, pub at: u32, pub kind: Kind }

/// Whether it makes names of its own, and whether functions are among them.
#[derive(Debug, Clone, Default)]
pub struct Block { pub all: Vec<Stmt>, pub(crate) own: bool, pub(crate) funcs: bool }

#[derive(Debug, Clone)]
pub enum Kind {
    Expr(Expr),
    Decl(Decl, Vec<(Pattern, Option<Expr>)>),
    Func(Rc<Func>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    For(Box<Head>, Box<Stmt>),
    While(Expr, Box<Stmt>), DoWhile(Box<Stmt>, Expr),
    Block(Block),
    Return(Option<Expr>), Break(Option<Rc<str>>), Continue(Option<Rc<str>>), Label(Rc<str>, Box<Stmt>),
    Throw(Expr),
    Try(Box<Try>),
    Switch(Expr, Vec<Case>),
    Empty,
}
/// What stands between the brackets of a for.
#[derive(Debug, Clone)]
pub enum Head {
    /// The last says whether something in it keeps the names of a round: then each round needs its own.
    Three(Option<Stmt>, Option<Expr>, Option<Expr>, Cell<bool>),
    /// True for `of`, false for `in`.
    Each(bool, Option<Decl>, Pattern, Expr),
}
#[derive(Debug, Clone)]
pub struct Try { pub body: Block, pub caught: Option<(Option<Pattern>, Block)>, pub last: Option<Block> }
/// None is default.
#[derive(Debug, Clone)]
pub struct Case { pub when: Option<Expr>, pub body: Vec<Stmt> }
