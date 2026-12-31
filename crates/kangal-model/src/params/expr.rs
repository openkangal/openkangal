// SPDX-License-Identifier: AGPL-3.0-or-later
//! The formula language (docs/design/parameters.md §3): a small parser and
//! evaluator with units and a dimension check. No dependency.
//!
//! ```text
//! expr    := term (("+" | "-") term)*
//! term    := unary (("*" | "/") unary)*
//! unary   := ("-" | "+") unary | power
//! power   := atom ("^" unary)?             right associative
//! atom    := number unit? | name "(" args ")" | name | "(" whole ")" | "text"
//! number  := digits ("." digits)? (("e" | "E") ("+" | "-")? digits)?
//! unit    := mm | in | deg | kg | kN | MPa | ...        (unit_lit.rs)
//! name    := letter (letter | digit | "_" | "." | "\")*  |  `any text`
//! ```
//!
//! Units are joined by `*` and `/` (`7850 kg/m³`, `5 N·mm`); a parameter of
//! the same name goes first. A mixed number and feet with inches are one
//! number: `3 1/2 in`, `1' 3 1/2"`, `1'-3 1/2"`; so are degrees with minutes
//! and seconds, `30° 15' 20"`. A decimal comma is read too (lex.rs).
//!
//! Comparisons, `and`, `or`, `not`, `if(..)` and texts: `logic.rs`.
//!
//! A name is a user parameter, a feature parameter by path
//! (`Pad.1\FirstLimit\Length`), the constant `pi` or a function. The stored
//! form of a formula (in the file) writes references by id: `{u:3}` for user
//! parameter 3, `{f:12:FirstLimit\Length}` for a feature parameter; the
//! display form writes names. Both are printed from the same tree, so a
//! rename never breaks a formula.

use super::condition::Cond;
use super::lex::{lex, Tok, Word};
use super::logic;
use super::numbers::one_of;
pub use super::unit_lit::{Dim, UnitLit};
use super::value::{truth_of, truth_word, Sort, Val};
use super::{ParamKind, ParamRef};
use crate::i18n::{tr, Lang};

/// The functions of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Abs,
    Min,
    Max,
    Round,
    Floor,
    Ceil,
    /// A value written as a text.
    Text,
    /// One that only a formula over the fields of a result knows (own/).
    OfField(FieldFunc),
}

/// The functions a formula over the fields of a result has besides those of
/// parameters. They are no words of the parameter language, so a parameter may
/// still carry such a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldFunc {
    Exp,
    Ln,
    Log10,
    Sign,
    Atan2,
    Mises,
    Tresca,
    Principal,
    Mean,
    Length,
    Dot,
    Cross,
}

impl FieldFunc {
    pub const ALL: [FieldFunc; 12] = [
        FieldFunc::Exp,
        FieldFunc::Ln,
        FieldFunc::Log10,
        FieldFunc::Sign,
        FieldFunc::Atan2,
        FieldFunc::Mises,
        FieldFunc::Tresca,
        FieldFunc::Principal,
        FieldFunc::Mean,
        FieldFunc::Length,
        FieldFunc::Dot,
        FieldFunc::Cross,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FieldFunc::Exp => "exp",
            FieldFunc::Ln => "ln",
            FieldFunc::Log10 => "log10",
            FieldFunc::Sign => "sign",
            FieldFunc::Atan2 => "atan2",
            FieldFunc::Mises => "mises",
            FieldFunc::Tresca => "tresca",
            FieldFunc::Principal => "principal",
            FieldFunc::Mean => "mean",
            FieldFunc::Length => "length",
            FieldFunc::Dot => "dot",
            FieldFunc::Cross => "cross",
        }
    }

    fn from_name(name: &str) -> Option<FieldFunc> {
        let lower = name.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.name() == lower)
    }

    fn count(self) -> usize {
        match self {
            FieldFunc::Atan2 | FieldFunc::Principal | FieldFunc::Dot | FieldFunc::Cross => 2,
            _ => 1,
        }
    }
}

impl Func {
    pub const ALL: [Func; 14] = [
        Func::Sin,
        Func::Cos,
        Func::Tan,
        Func::Asin,
        Func::Acos,
        Func::Atan,
        Func::Sqrt,
        Func::Abs,
        Func::Min,
        Func::Max,
        Func::Round,
        Func::Floor,
        Func::Ceil,
        Func::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Func::Sin => "sin",
            Func::Cos => "cos",
            Func::Tan => "tan",
            Func::Asin => "asin",
            Func::Acos => "acos",
            Func::Atan => "atan",
            Func::Sqrt => "sqrt",
            Func::Abs => "abs",
            Func::Min => "min",
            Func::Max => "max",
            Func::Round => "round",
            Func::Floor => "floor",
            Func::Ceil => "ceil",
            Func::Text => "text",
            Func::OfField(f) => f.name(),
        }
    }

    /// A function by name, any case.
    pub fn from_name(name: &str) -> Option<Func> {
        let lower = name.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.name() == lower)
    }

    /// How many arguments it takes: (at least, at most).
    fn arity(self) -> (usize, usize) {
        match self {
            Func::Min | Func::Max => (1, usize::MAX),
            Func::Text => (1, 2),
            Func::OfField(f) => (f.count(), f.count()),
            _ => (1, 1),
        }
    }
}

/// Is `name` reserved (a function or `pi`), so that no parameter may carry it?
pub fn is_reserved(name: &str) -> bool {
    Func::from_name(name).is_some() || name.eq_ignore_ascii_case("pi")
}

/// Can `name` be written in a formula as it is (else it goes in backquotes)?
pub fn is_plain_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\'))
        && !is_reserved(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

impl BinOp {
    pub(super) fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Pow => "^",
        }
    }

    fn precedence(self) -> u8 {
        match self {
            BinOp::Add | BinOp::Sub => 1,
            BinOp::Mul | BinOp::Div => 2,
            BinOp::Pow => 4,
        }
    }
}

/// A parsed formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// A number, with the unit written after it.
    Num(f64, Option<UnitLit>),
    Pi,
    /// A parameter.
    Ref(ParamRef),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
    /// `yes` or `no`.
    Truth(bool),
    /// A text in quotes.
    Text(String),
    /// A condition as a value: yes when it holds.
    Test(Box<Cond>),
    /// `if(condition, then, else)`.
    If(Box<Cond>, Box<Expr>, Box<Expr>),
}

impl Expr {
    /// Every parameter the formula reads, in order of appearance (repeats
    /// left out).
    pub fn refs(&self) -> Vec<ParamRef> {
        let mut out = Vec::new();
        self.collect_refs(&mut out);
        out
    }

    pub(super) fn collect_refs(&self, out: &mut Vec<ParamRef>) {
        match self {
            Expr::Ref(r) => {
                if !out.contains(r) {
                    out.push(r.clone());
                }
            }
            Expr::Neg(e) => e.collect_refs(out),
            Expr::Bin(_, a, b) => {
                a.collect_refs(out);
                b.collect_refs(out);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.collect_refs(out)),
            Expr::Test(c) => c.collect_refs(out),
            Expr::If(c, a, b) => {
                c.collect_refs(out);
                a.collect_refs(out);
                b.collect_refs(out);
            }
            Expr::Num(..) | Expr::Pi | Expr::Truth(_) | Expr::Text(_) => {}
        }
    }

    /// The formula with every reference replaced by `f`'s (a pasted copy
    /// reads its own copies, features.md §15).
    pub fn map_refs(&self, f: &dyn Fn(&ParamRef) -> ParamRef) -> Expr {
        self.with_refs(&|r| Expr::Ref(f(r)))
    }

    /// The formula with `f` of every reference in its place.
    pub fn with_refs(&self, f: &dyn Fn(&ParamRef) -> Expr) -> Expr {
        let sub = |e: &Expr| Box::new(e.with_refs(f));
        match self {
            Expr::Ref(r) => f(r),
            Expr::Neg(e) => Expr::Neg(sub(e)),
            Expr::Bin(op, a, b) => Expr::Bin(*op, sub(a), sub(b)),
            Expr::Call(func, args) => {
                Expr::Call(*func, args.iter().map(|a| a.with_refs(f)).collect())
            }
            Expr::Test(c) => Expr::Test(Box::new(c.with_refs(f))),
            Expr::If(c, a, b) => Expr::If(Box::new(c.with_refs(f)), sub(a), sub(b)),
            Expr::Num(..) | Expr::Pi | Expr::Truth(_) | Expr::Text(_) => self.clone(),
        }
    }

    /// The formula as text, references written by `name` (display names or
    /// the stored id form), with the fewest parentheses that keep its
    /// meaning.
    pub fn print(&self, name: &dyn Fn(&ParamRef) -> String) -> String {
        let mut out = String::new();
        self.print_into(&mut out, name, 0);
        out
    }

    pub(super) fn print_into(
        &self,
        out: &mut String,
        name: &dyn Fn(&ParamRef) -> String,
        outer: u8,
    ) {
        match self {
            Expr::Num(v, unit) => {
                let wrap = *v < 0.0 && outer > 3;
                if wrap {
                    out.push('(');
                }
                out.push_str(&number(*v));
                if let Some(u) = unit {
                    out.push_str(u.name());
                }
                if wrap {
                    out.push(')');
                }
            }
            Expr::Pi => out.push_str("pi"),
            Expr::Ref(r) => out.push_str(&name(r)),
            Expr::Neg(e) => {
                let wrap = outer > 3;
                if wrap {
                    out.push('(');
                }
                out.push('-');
                e.print_into(out, name, 3);
                if wrap {
                    out.push(')');
                }
            }
            Expr::Bin(op, a, b) => {
                let p = op.precedence();
                let wrap = p < outer;
                if wrap {
                    out.push('(');
                }
                // Left associative except for the power: the side that
                // groups the other way needs parentheses at equal rank.
                let (left, right) = if *op == BinOp::Pow {
                    (p + 1, p)
                } else {
                    (p, p + 1)
                };
                a.print_into(out, name, left);
                if *op == BinOp::Pow {
                    out.push('^');
                } else {
                    out.push(' ');
                    out.push_str(op.symbol());
                    out.push(' ');
                }
                b.print_into(out, name, right);
                if wrap {
                    out.push(')');
                }
            }
            Expr::Call(f, args) => {
                out.push_str(f.name());
                out.push('(');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    a.print_into(out, name, 0);
                }
                out.push(')');
            }
            Expr::Truth(yes) => out.push_str(truth_word(*yes)),
            Expr::Text(t) => {
                out.push('"');
                out.push_str(&t.replace('"', "\"\""));
                out.push('"');
            }
            Expr::Test(c) => {
                let text = c.print(name);
                match outer > 0 {
                    true => out.push_str(&format!("({text})")),
                    false => out.push_str(&text),
                }
            }
            Expr::If(c, a, b) => {
                out.push_str(&format!("if({}, ", c.print(name)));
                a.print_into(out, name, 0);
                out.push_str(", ");
                b.print_into(out, name, 0);
                out.push(')');
            }
        }
    }
}

/// A number as the shortest text that reads back as the same `f64`.
fn number(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && !(1e-5..1e16).contains(&a) {
        format!("{v:e}")
    } else {
        format!("{v}")
    }
}

/// The stored form of a reference: `{u:3}` or `{f:12:FirstLimit\Length}`.
pub fn stored_ref(r: &ParamRef) -> String {
    match r {
        ParamRef::User(id) => format!("{{u:{}}}", id.0),
        ParamRef::Feature { feature, path } => format!("{{f:{}:{path}}}", feature.0),
    }
}

/// What went wrong in a formula. Written out in the language of the moment
/// ([`FormulaError::text`]).
#[derive(Clone, Debug, PartialEq)]
pub enum FormulaError {
    /// Nothing was written.
    Empty,
    /// At character `at` (counted from 0): a character that has no place.
    UnexpectedChar { at: usize, c: char },
    /// The text ends where more was expected.
    UnexpectedEnd,
    /// At character `at`: `what` was expected (`)`, a value).
    Expected { at: usize, what: &'static str },
    /// A word after a number that is no unit.
    UnknownUnit(String),
    /// A name that is no parameter.
    UnknownName(String),
    /// A name followed by `(` that is no function.
    UnknownFunction(String),
    /// A function called with the wrong number of arguments.
    Arity { func: &'static str, count: usize },
    /// Two sides of `+`, `-`, `min`, `max` of different dimensions.
    Mismatch { op: &'static str, a: Dim, b: Dim },
    /// A function argument of the wrong dimension.
    Argument {
        func: &'static str,
        expected: Dim,
        found: Dim,
    },
    /// The formula gives `found`, the parameter holds `expected`.
    Result { expected: Dim, found: Dim },
    /// The same where one of them is no number.
    Gives { expected: Sort, found: Sort },
    /// Two sides of different kinds, or of a kind that has no such sign.
    Kinds { op: &'static str, a: Sort, b: Sort },
    /// `func` (a sign or a function) takes numbers.
    NotNumber { func: &'static str, found: Sort },
    /// A word that says neither yes nor no.
    NotTruth(String),
    /// A word that is none of the choices.
    NotOffered { key: String, of: Vec<String> },
    /// A value with a dimension raised to a power that is not whole, or a
    /// power with a dimension.
    Power,
    /// Outside a function's domain or a division by zero (`func` is `/`
    /// for a division).
    Domain(&'static str),
    /// An Integer parameter given a value that is not whole.
    NotInteger(f64),
    /// A parameter that cannot be negative (a count, a sketch dimension)
    /// given a negative value (in mm, radians or the number), with the kind
    /// of the parameter so the message says it in its unit and words.
    Negative(f64, ParamKind),
    /// A value the user parameter it goes to may not have.
    Limit(super::limits::LimitBreak),
    /// The formula reads a parameter that no longer exists (by id).
    Missing(String),
    /// The formula reads, at once or through others, a parameter that has no
    /// value: the first of them that failed.
    Upstream(String),
    /// The formula reads a cost that is not known: the text keys of what it
    /// lacks; none: it was not worked out yet.
    NotKnown { name: String, missing: Vec<String> },
    /// What gives the part its shape reads a cost, which is worked out from
    /// that shape.
    AfterShape(String),
    /// The values read each other in a circle: the shortest way round, each
    /// reading the next and the last one the first.
    Cycle(Vec<String>),
    /// A stored formula of a file that cannot be read.
    Stored(String),
    /// Brackets, signs or operations nested deeper than [`MAX_DEPTH`].
    TooDeep,
    /// A formula longer than [`MAX_LENGTH`] characters.
    TooLong,
    /// A design table's cell (row from 1, column name) that gives no value.
    Cell {
        row: usize,
        column: String,
        why: Box<FormulaError>,
    },
    /// A design table asked for a configuration it does not have.
    Row {
        table: String,
        row: i64,
        rows: usize,
    },
}

impl FormulaError {
    /// The error in words, in `lang`.
    pub fn text(&self, lang: Lang) -> String {
        let t = |key: &str| tr(lang, key).to_owned();
        let num = |v: f64| crate::command::number_text(v, 6);
        match self {
            FormulaError::Empty => t("fx_err_empty"),
            FormulaError::UnexpectedChar { at, c } => t("fx_err_char")
                .replacen("{}", &c.to_string(), 1)
                .replacen("{}", &(at + 1).to_string(), 1),
            FormulaError::UnexpectedEnd => t("fx_err_end"),
            FormulaError::Expected { at, what } => t("fx_err_expected")
                .replacen("{}", tr(lang, what), 1)
                .replacen("{}", &(at + 1).to_string(), 1),
            FormulaError::UnknownUnit(u) => t("fx_err_unit").replacen("{}", u, 1),
            FormulaError::UnknownName(n) => t("fx_err_name").replacen("{}", n, 1),
            FormulaError::UnknownFunction(n) => t("fx_err_function").replacen("{}", n, 1),
            FormulaError::Arity { func, count } => t("fx_err_arity")
                .replacen("{}", func, 1)
                .replacen("{}", &count.to_string(), 1),
            FormulaError::Mismatch { op, a, b } => t("fx_err_mismatch")
                .replacen("{}", op, 1)
                .replacen("{}", &a.text(lang), 1)
                .replacen("{}", &b.text(lang), 1),
            FormulaError::Argument {
                func,
                expected,
                found,
            } => t("fx_err_argument")
                .replacen("{}", func, 1)
                .replacen("{}", &expected.text(lang), 1)
                .replacen("{}", &found.text(lang), 1),
            FormulaError::Result { expected, found } => t("fx_err_result")
                .replacen("{}", &found.text(lang), 1)
                .replacen("{}", &expected.text(lang), 1),
            FormulaError::Gives { expected, found } => t("fx_err_result")
                .replacen("{}", &found.text(lang), 1)
                .replacen("{}", &expected.text(lang), 1),
            FormulaError::Kinds { op, a, b } => t("fx_err_mismatch")
                .replacen("{}", op, 1)
                .replacen("{}", &a.text(lang), 1)
                .replacen("{}", &b.text(lang), 1),
            FormulaError::NotNumber { func, found } => t("fx_err_not_number")
                .replacen("{}", func, 1)
                .replacen("{}", &found.text(lang), 1),
            FormulaError::NotTruth(text) => t("fx_err_not_truth").replacen("{}", text, 1),
            FormulaError::NotOffered { key, of } => t("fx_err_not_offered")
                .replacen("{}", key, 1)
                .replacen("{}", &of.join(", "), 1),
            FormulaError::Power => t("fx_err_power"),
            FormulaError::TooDeep => t("fx_err_too_deep").replacen("{}", &MAX_DEPTH.to_string(), 1),
            FormulaError::Cell { row, column, why } => t("fx_err_cell")
                .replacen("{}", &row.to_string(), 1)
                .replacen("{}", column, 1)
                .replacen("{}", &why.text(lang), 1),
            FormulaError::Row { table, row, rows } => t("fx_err_row")
                .replacen("{}", table, 1)
                .replacen("{}", &row.to_string(), 1)
                .replacen("{}", &rows.to_string(), 1),
            FormulaError::TooLong => {
                t("fx_err_too_long").replacen("{}", &MAX_LENGTH.to_string(), 1)
            }
            FormulaError::Domain(func) => t("fx_err_domain").replacen("{}", func, 1),
            FormulaError::NotInteger(v) => t("fx_err_integer").replacen("{}", &num(*v), 1),
            FormulaError::Limit(l) => l.text(lang),
            FormulaError::Negative(v, kind) => {
                t("fx_err_negative").replacen("{}", &negative_text(lang, *v, *kind), 1)
            }
            FormulaError::Missing(n) => t("fx_err_missing").replacen("{}", n, 1),
            FormulaError::Upstream(n) => t("fx_err_upstream").replacen("{}", n, 1),
            FormulaError::NotKnown { name, missing } => {
                let lacks: Vec<&str> = missing.iter().map(|m| tr(lang, m)).collect();
                let key = match lacks.is_empty() {
                    true => "fx_err_cost_waits",
                    false => "fx_err_cost_unknown",
                };
                t(key)
                    .replacen("{}", name, 1)
                    .replacen("{}", &lacks.join("; "), 1)
            }
            FormulaError::AfterShape(n) => t("fx_err_cost_shape").replacen("{}", n, 1),
            FormulaError::Cycle(names) => {
                let round: Vec<&str> = names
                    .iter()
                    .chain(names.first())
                    .map(|n| n.as_str())
                    .collect();
                t("fx_err_cycle").replacen("{}", &round.join(" -> "), 1)
            }
            FormulaError::Stored(text) => t("fx_err_stored").replacen("{}", text, 1),
        }
    }
}

/// "-15 deg, an angle dimension is never negative: ...": a negative value
/// in the unit of its parameter (degrees for an angle, never the radians
/// it is stored in) and why the parameter refuses it.
pub fn negative_text(lang: Lang, v: f64, kind: ParamKind) -> String {
    let num = |v: f64| crate::command::number_text(v, 6);
    let (value, why) = match kind {
        ParamKind::Angle => (format!("{} deg", num(v.to_degrees())), "fx_why_angle"),
        ParamKind::Length => (format!("{} mm", num(v)), "fx_why_length"),
        ParamKind::Integer => (num(v), "fx_why_count"),
        _ => (num(v), "fx_why_value"),
    };
    format!("{value}, {}", tr(lang, why))
}

// ---- parser ------------------------------------------------------------------------

/// How deep a formula may nest: brackets, signs and function calls inside
/// each other, and the height of the formula's tree (a chain `1+1+...+1`
/// is as deep as it is long). Everything that walks a formula (evaluation,
/// printing, renaming its parameters, dropping it) recurses once per
/// level, so a file with a formula nested a million deep would overflow
/// the stack; the parser refuses it first. Far above any real formula.
pub const MAX_DEPTH: usize = 128;

/// The longest formula, in characters.
pub const MAX_LENGTH: usize = 10_000;

/// A parsed piece and the height of its tree.
pub(super) type Node = (Expr, usize);

pub(super) struct Parser<'a> {
    pub(super) toks: Vec<Word>,
    pub(super) at: usize,
    end: usize,
    resolve: &'a dyn Fn(&str) -> Option<ParamRef>,
    /// How many of the parser's own recursions are open (brackets, signs,
    /// powers, function arguments).
    nesting: usize,
    /// A unit was just read: `*` or `/` may join another one to it.
    pub(super) after_unit: bool,
    /// The formula reads the fields of a result and has their functions.
    over_fields: bool,
}

impl Parser<'_> {
    pub(super) fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at).map(|t| &t.tok)
    }

    pub(super) fn pos(&self) -> usize {
        self.toks.get(self.at).map_or(self.end, |t| t.at)
    }

    pub(super) fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Sym(c)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// One level deeper in the parser's recursion.
    fn enter(&mut self) -> Result<(), FormulaError> {
        self.nesting += 1;
        if self.nesting > MAX_DEPTH {
            return Err(FormulaError::TooDeep);
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.nesting -= 1;
    }

    /// A node over children of heights `below`.
    pub(super) fn node(e: Expr, below: usize) -> Result<Node, FormulaError> {
        if below + 1 > MAX_DEPTH {
            return Err(FormulaError::TooDeep);
        }
        Ok((e, below + 1))
    }

    pub(super) fn expr(&mut self) -> Result<Node, FormulaError> {
        let (mut left, mut h) = self.term()?;
        loop {
            let op = if self.eat('+') {
                BinOp::Add
            } else if self.eat('-') {
                BinOp::Sub
            } else {
                return Ok((left, h));
            };
            self.after_unit = false;
            let (right, hr) = self.term()?;
            (left, h) = Self::node(Expr::Bin(op, Box::new(left), Box::new(right)), h.max(hr))?;
        }
    }

    fn term(&mut self) -> Result<Node, FormulaError> {
        let (mut left, mut h) = self.unary()?;
        loop {
            let op = if self.eat('*') {
                BinOp::Mul
            } else if self.eat('/') {
                BinOp::Div
            } else {
                return Ok((left, h));
            };
            let (right, hr) = self.unary()?;
            (left, h) = Self::node(Expr::Bin(op, Box::new(left), Box::new(right)), h.max(hr))?;
        }
    }

    /// `f` one level deeper in the parser's recursion.
    pub(super) fn deeper(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<Node, FormulaError>,
    ) -> Result<Node, FormulaError> {
        self.enter()?;
        let out = f(self);
        self.leave();
        out
    }

    fn unary(&mut self) -> Result<Node, FormulaError> {
        if self.eat('-') {
            // Below zero on a temperature scale: the sign is the number's.
            if let Some((v, u)) = self.degrees_below_zero() {
                return Ok((Expr::Num(-v, Some(u)), 1));
            }
            let (e, h) = self.deeper(Self::unary)?;
            return Self::node(Expr::Neg(Box::new(e)), h);
        }
        if self.eat('+') {
            return self.deeper(Self::unary);
        }
        self.power()
    }

    fn power(&mut self) -> Result<Node, FormulaError> {
        let (base, h) = self.atom()?;
        if self.eat('^') {
            let unit = self.after_unit;
            let (exp, he) = self.deeper(Self::unary)?;
            self.after_unit = unit;
            return Self::node(
                Expr::Bin(BinOp::Pow, Box::new(base), Box::new(exp)),
                h.max(he),
            );
        }
        Ok((base, h))
    }

    /// The function `name`, of those this formula may use.
    fn function(&self, name: &str) -> Result<Func, FormulaError> {
        let own = || FieldFunc::from_name(name).filter(|_| self.over_fields);
        Func::from_name(name)
            .or_else(|| own().map(Func::OfField))
            .ok_or_else(|| FormulaError::UnknownFunction(name.to_owned()))
    }

    fn atom(&mut self) -> Result<Node, FormulaError> {
        let pos = self.pos();
        let Some(tok) = self.peek().cloned() else {
            return Err(FormulaError::UnexpectedEnd);
        };
        let joins = std::mem::take(&mut self.after_unit);
        if let Tok::Num(v) = tok {
            let (v, unit) = self.number(v)?;
            self.after_unit = unit.is_some();
            return Ok((Expr::Num(v, unit), 1));
        }
        self.at += 1;
        match tok {
            Tok::Num(_) => Err(FormulaError::UnexpectedEnd),
            Tok::Stored(r) => Ok((Expr::Ref(r), 1)),
            Tok::Text(t) => Ok((Expr::Text(t), 1)),
            Tok::Name(name, quoted) => {
                if !quoted && self.eat('(') {
                    if name.eq_ignore_ascii_case("if") {
                        return self.choice();
                    }
                    let func = self.function(&name)?;
                    let mut args = Vec::new();
                    let mut h = 0;
                    if !self.eat(')') {
                        loop {
                            let (arg, ha) = self.deeper(Self::whole)?;
                            h = h.max(ha);
                            args.push(arg);
                            if self.eat(')') {
                                break;
                            }
                            if !self.eat(',') {
                                return Err(match self.peek() {
                                    None => FormulaError::UnexpectedEnd,
                                    Some(_) => FormulaError::Expected {
                                        at: self.pos(),
                                        what: "fx_close_paren",
                                    },
                                });
                            }
                        }
                    }
                    let (min, max) = func.arity();
                    if args.len() < min || args.len() > max {
                        return Err(FormulaError::Arity {
                            func: func.name(),
                            count: args.len(),
                        });
                    }
                    self.after_unit = false;
                    return Self::node(Expr::Call(func, args), h);
                }
                if !quoted && name.eq_ignore_ascii_case("pi") {
                    return Ok((Expr::Pi, 1));
                }
                if let Some(r) = (self.resolve)(&name) {
                    return Ok((Expr::Ref(r), 1));
                }
                // The next unit of `kg/m³`; a degree of a scale is there a
                // difference.
                if let Some(u) = (joins && !quoted)
                    .then(|| UnitLit::from_name(&name))
                    .flatten()
                {
                    self.after_unit = true;
                    return Ok((one_of(u), 1));
                }
                if let Some(yes) = truth_of(&name).filter(|_| !quoted) {
                    return Ok((Expr::Truth(yes), 1));
                }
                Err(FormulaError::UnknownName(name))
            }
            Tok::Sym('\u{b0}') if joins => {
                let u = self.degree_word();
                self.after_unit = true;
                Ok((one_of(u), 1))
            }
            Tok::Sym('(') => {
                self.after_unit = joins;
                let e = self.deeper(Self::whole)?;
                if !self.eat(')') {
                    return Err(match self.peek() {
                        None => FormulaError::UnexpectedEnd,
                        Some(_) => FormulaError::Expected {
                            at: self.pos(),
                            what: "fx_close_paren",
                        },
                    });
                }
                Ok(e)
            }
            Tok::Sym(c) => Err(FormulaError::UnexpectedChar { at: pos, c }),
        }
    }
}

/// Parses `text`; names are looked up with `resolve` (stored `{..}`
/// references need no lookup).
pub fn parse(text: &str, resolve: &dyn Fn(&str) -> Option<ParamRef>) -> Result<Expr, FormulaError> {
    parse_as(text, resolve, false)
}

/// Parses a formula over the fields of a result: it has [`FieldFunc`]
/// too.
pub(super) fn parse_over_fields(
    text: &str,
    resolve: &dyn Fn(&str) -> Option<ParamRef>,
) -> Result<Expr, FormulaError> {
    parse_as(text, resolve, true)
}

fn parse_as(
    text: &str,
    resolve: &dyn Fn(&str) -> Option<ParamRef>,
    over_fields: bool,
) -> Result<Expr, FormulaError> {
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    if text.is_empty() {
        return Err(FormulaError::Empty);
    }
    if text.chars().count() > MAX_LENGTH {
        return Err(FormulaError::TooLong);
    }
    let mut p = Parser {
        toks: lex(text)?,
        at: 0,
        end: text.chars().count(),
        resolve,
        nesting: 0,
        after_unit: false,
        over_fields,
    };
    let (e, _) = p.whole()?;
    if let Some(Word { at, tok, .. }) = p.toks.get(p.at) {
        return Err(match tok {
            Tok::Sym(c) => FormulaError::UnexpectedChar { at: *at, c: *c },
            _ => FormulaError::Expected {
                at: *at,
                what: "fx_operator",
            },
        });
    }
    Ok(e)
}

// ---- evaluation ----------------------------------------------------------------------

/// A value with its dimension. `bare`: a number written without a unit (or
/// made of such numbers only): it takes the dimension its use asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantity {
    /// In mm and radians.
    pub v: f64,
    pub dim: Dim,
    pub bare: bool,
}

impl Quantity {
    fn real(v: f64) -> Quantity {
        Quantity {
            v,
            dim: Dim::REAL,
            bare: false,
        }
    }
}

/// How a number without a unit is read when it must be a length or an
/// angle: in a formula it is mm and degrees (whatever the display units),
/// a value typed into a field is in the display units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BareUnits {
    /// mm per bare length unit.
    pub length: f64,
    /// Radians per bare angle unit.
    pub angle: f64,
    /// Another dimension a bare number may take, and its factor to the
    /// coherent system: a value row of a force or a density. `None`: a bare
    /// number is never one of these.
    pub other: Option<(Dim, f64)>,
}

impl BareUnits {
    pub const FORMULA: BareUnits = BareUnits {
        length: 1.0,
        angle: std::f64::consts::PI / 180.0,
        other: None,
    };

    /// The bare number `v` read as `dim`.
    fn adopt(self, v: f64, dim: Dim) -> f64 {
        if let Some((_, factor)) = self.other.filter(|o| o.0 == dim) {
            v * factor
        } else if dim == Dim::LENGTH {
            v * self.length
        } else if dim == Dim::ANGLE {
            v * self.angle
        } else {
            v
        }
    }

    /// `q` made to have `dim` if it is bare.
    /// `5 + 3 kN` says nothing of the 5: it stays a number, and the sum is
    /// refused.
    pub(crate) fn fit(self, q: Quantity, dim: Dim) -> Quantity {
        let known = dim.is_geometric() || self.other.is_some_and(|o| o.0 == dim);
        if q.bare && q.dim == Dim::REAL && known {
            Quantity {
                v: self.adopt(q.v, dim),
                dim,
                bare: false,
            }
        } else {
            q
        }
    }
}

/// Gives a parameter's value (mm, radians) and kind, or why it has none.
pub type ValueOf<'a> = &'a dyn Fn(&ParamRef) -> Result<(f64, ParamKind), FormulaError>;

/// Evaluates `e`; `value` gives a parameter's value (mm, radians) and kind,
/// or the error that stands for it (a missing or broken parameter).
pub fn eval(e: &Expr, value: ValueOf<'_>, bare: BareUnits) -> Result<Quantity, FormulaError> {
    eval_any(e, &|r| number_val(value(r)?), bare)?.number_for("=")
}

/// The number of a parameter that `value` gives. One that holds a text has no
/// number: who may read texts gives [`eval_any`] the values themselves.
pub(super) fn number_val((v, kind): (f64, ParamKind)) -> Result<Val, FormulaError> {
    match kind {
        ParamKind::Text | ParamKind::Choice => Err(FormulaError::NotNumber {
            func: "=",
            found: kind.sort(),
        }),
        kind => Ok(Val::new(super::value::Held::of(kind, v, ""), kind, &[])),
    }
}

/// Gives the value of a reference, whatever it holds, or why it has none.
pub type ValOf<'a> = &'a dyn Fn(&ParamRef) -> Result<Val, FormulaError>;

/// What `e` gives, a number or not.
pub fn eval_any(e: &Expr, value: ValOf<'_>, bare: BareUnits) -> Result<Val, FormulaError> {
    let v = eval_in(e, value, bare, 0)?;
    match &v {
        Val::Number(q) if !q.v.is_finite() => Err(FormulaError::Domain("=")),
        _ => Ok(v),
    }
}

/// Gives the value of a reference in any dimension, or why it has none.
pub type QuantityOf<'a> = &'a dyn Fn(&ParamRef) -> Result<Quantity, FormulaError>;

/// As [`eval`], for references that are no parameters: a mass, a price.
pub fn eval_quantities(
    e: &Expr,
    value: QuantityOf<'_>,
    bare: BareUnits,
) -> Result<Quantity, FormulaError> {
    eval_any(e, &|r| value(r).map(Val::Number), bare)?.number_for("=")
}

/// How deep the evaluator walks a formula before it gives up with
/// [`FormulaError::TooDeep`]. The parser keeps parsed formulas within
/// [`MAX_DEPTH`]; a tree made in code (renamed references, a graph's
/// expression) is not parsed, so the evaluator holds its own limit, with
/// room above the parser's (review R13).
pub const MAX_EVAL_DEPTH: usize = 2 * MAX_DEPTH;

pub(super) fn eval_in(
    e: &Expr,
    value: ValOf<'_>,
    bare: BareUnits,
    depth: usize,
) -> Result<Val, FormulaError> {
    if depth >= MAX_EVAL_DEPTH {
        return Err(FormulaError::TooDeep);
    }
    let sub = |e: &Expr| eval_in(e, value, bare, depth + 1);
    Ok(match e {
        Expr::Num(v, None) => Val::Number(Quantity {
            v: *v,
            dim: Dim::REAL,
            bare: true,
        }),
        Expr::Num(v, Some(u)) => Val::Number(Quantity {
            v: u.value(*v),
            dim: u.dim(),
            bare: false,
        }),
        Expr::Pi => Val::Number(Quantity::real(std::f64::consts::PI)),
        Expr::Ref(r) => value(r)?,
        Expr::Neg(e) => {
            let q = sub(e)?.number_for("-")?;
            Val::Number(Quantity { v: -q.v, ..q })
        }
        Expr::Bin(op, a, b) => logic::combine(*op, sub(a)?, sub(b)?, bare)?,
        Expr::Call(Func::Text, args) => {
            logic::written(args.iter().map(sub).collect::<Result<_, _>>()?)?
        }
        Expr::Call(f, args) => {
            let numbers = args.iter().map(|a| sub(a)?.number_for(f.name()));
            let numbers: Vec<Quantity> = numbers.collect::<Result<_, _>>()?;
            Val::Number(call(*f, &numbers, bare)?)
        }
        Expr::Truth(yes) => Val::Truth(*yes),
        Expr::Text(t) => Val::Written(t.clone()),
        Expr::Test(c) => Val::Truth(c.eval_in(value, bare, depth + 1)?),
        Expr::If(c, a, b) => logic::choose((&**c, &**a, &**b), value, bare, depth + 1)?,
    })
}

/// `a` and `b` brought to one dimension for `+`, `-`, `min`, `max`.
pub(super) fn unify(
    op: &'static str,
    a: Quantity,
    b: Quantity,
    bare: BareUnits,
) -> Result<(Quantity, Quantity), FormulaError> {
    let (a, b) = match (a.bare && a.dim == Dim::REAL, b.bare && b.dim == Dim::REAL) {
        (true, false) => (bare.fit(a, b.dim), b),
        (false, true) => (a, bare.fit(b, a.dim)),
        _ => (a, b),
    };
    if a.dim != b.dim {
        return Err(FormulaError::Mismatch {
            op,
            a: a.dim,
            b: b.dim,
        });
    }
    Ok((a, b))
}

pub(super) fn binary(
    op: BinOp,
    a: Quantity,
    b: Quantity,
    bare: BareUnits,
) -> Result<Quantity, FormulaError> {
    match op {
        BinOp::Add | BinOp::Sub => {
            let (a, b) = unify(op.symbol(), a, b, bare)?;
            let v = if op == BinOp::Add {
                a.v + b.v
            } else {
                a.v - b.v
            };
            Ok(Quantity {
                v,
                dim: a.dim,
                bare: a.bare && b.bare,
            })
        }
        BinOp::Mul => Ok(Quantity {
            v: a.v * b.v,
            dim: a.dim.mul(b.dim).ok_or(FormulaError::Power)?,
            bare: a.bare && b.bare,
        }),
        BinOp::Div => {
            if b.v == 0.0 {
                return Err(FormulaError::Domain("/"));
            }
            Ok(Quantity {
                v: a.v / b.v,
                dim: a.dim.div(b.dim).ok_or(FormulaError::Power)?,
                bare: a.bare && b.bare,
            })
        }
        BinOp::Pow => {
            if b.dim != Dim::REAL {
                return Err(FormulaError::Power);
            }
            let dim = if a.dim == Dim::REAL {
                Dim::REAL
            } else {
                let n = b.v.round();
                if (b.v - n).abs() > 1e-9 {
                    return Err(FormulaError::Power);
                }
                a.dim.pow(n as i64).ok_or(FormulaError::Power)?
            };
            let v = a.v.powf(b.v);
            if !v.is_finite() {
                return Err(FormulaError::Domain("^"));
            }
            Ok(Quantity {
                v,
                dim,
                bare: a.bare && b.bare,
            })
        }
    }
}

pub(super) fn call(f: Func, args: &[Quantity], bare: BareUnits) -> Result<Quantity, FormulaError> {
    let name = f.name();
    let first = args[0];
    let angle_arg = |q: Quantity| {
        let q = bare.fit(q, Dim::ANGLE);
        if q.dim == Dim::ANGLE {
            Ok(q.v)
        } else {
            Err(FormulaError::Argument {
                func: name,
                expected: Dim::ANGLE,
                found: q.dim,
            })
        }
    };
    let real_arg = |q: Quantity| {
        if q.dim == Dim::REAL {
            Ok(q.v)
        } else {
            Err(FormulaError::Argument {
                func: name,
                expected: Dim::REAL,
                found: q.dim,
            })
        }
    };
    let angle = |v: f64| Quantity {
        v,
        dim: Dim::ANGLE,
        bare: false,
    };
    Ok(match f {
        // The parser gives these to formulas over fields alone.
        Func::OfField(_) => return Err(FormulaError::UnknownFunction(name.to_owned())),
        Func::Sin => Quantity::real(angle_arg(first)?.sin()),
        Func::Cos => Quantity::real(angle_arg(first)?.cos()),
        Func::Tan => {
            let a = angle_arg(first)?;
            if a.cos().abs() < 1e-12 {
                return Err(FormulaError::Domain(name));
            }
            Quantity::real(a.tan())
        }
        Func::Asin | Func::Acos => {
            let x = real_arg(first)?;
            if !(-1.0..=1.0).contains(&x) {
                return Err(FormulaError::Domain(name));
            }
            angle(if f == Func::Asin { x.asin() } else { x.acos() })
        }
        Func::Atan => angle(real_arg(first)?.atan()),
        Func::Sqrt => {
            if first.v < 0.0 {
                return Err(FormulaError::Domain(name));
            }
            let Some(dim) = first.dim.sqrt() else {
                return Err(FormulaError::Argument {
                    func: name,
                    expected: Dim::REAL,
                    found: first.dim,
                });
            };
            Quantity {
                v: first.v.sqrt(),
                dim,
                bare: first.bare,
            }
        }
        Func::Abs => Quantity {
            v: first.v.abs(),
            ..first
        },
        Func::Min | Func::Max => {
            let mut best = first;
            for &q in &args[1..] {
                let (a, b) = unify(name, best, q, bare)?;
                let take = if f == Func::Min { b.v < a.v } else { b.v > a.v };
                best = Quantity {
                    v: if take { b.v } else { a.v },
                    dim: a.dim,
                    bare: a.bare && b.bare,
                };
            }
            best
        }
        Func::Round | Func::Floor | Func::Ceil => {
            // Angles are rounded in degrees, lengths in mm.
            let scale = if first.dim == Dim::ANGLE {
                180.0 / std::f64::consts::PI
            } else {
                1.0
            };
            let x = first.v * scale;
            let r = match f {
                Func::Round => x.round(),
                Func::Floor => (x + 1e-9).floor(),
                _ => (x - 1e-9).ceil(),
            };
            Quantity {
                v: r / scale,
                ..first
            }
        }
        // Gives a text, no number (logic.rs).
        Func::Text => return Err(FormulaError::UnknownFunction(name.to_owned())),
    })
}

/// The value a parameter of `kind` takes from `q`: a number without unit
/// (bare, or a result such as `k * 10` with `k` a Real) is read in `bare`
/// units; any other dimension must match; an Integer must be whole.
pub fn assign(q: Quantity, kind: ParamKind, bare: BareUnits) -> Result<f64, FormulaError> {
    let expected = Dim::of(kind);
    if !kind.is_number() {
        return Err(FormulaError::Gives {
            expected: kind.sort(),
            found: Sort::Number(q.dim),
        });
    }
    // A bare number for a mass is kg, for a force N.
    let coherent = kind.coherent();
    let bare = match expected.is_geometric() || bare.other.is_some() {
        true => bare,
        false => BareUnits {
            other: Some((expected, coherent)),
            ..bare
        },
    };
    let q = if q.dim == Dim::REAL {
        Quantity { bare: true, ..q }
    } else {
        q
    };
    let q = bare.fit(q, expected);
    if q.dim != expected {
        return Err(FormulaError::Result {
            expected,
            found: q.dim,
        });
    }
    if !q.v.is_finite() {
        return Err(FormulaError::Domain("="));
    }
    if kind == ParamKind::Integer {
        let n = q.v.round();
        if (q.v - n).abs() > 1e-9 * q.v.abs().max(1.0) {
            return Err(FormulaError::NotInteger(q.v));
        }
        return Ok(n);
    }
    Ok(q.v / coherent)
}

#[cfg(test)]
#[path = "expr_tests.rs"]
mod tests;
