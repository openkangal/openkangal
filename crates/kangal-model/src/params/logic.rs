// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the formula language that is no arithmetic (docs/design/
//! values.md): comparisons joined with `and`, `or`, `not`, the choice
//! `if(condition, then, else)`, texts and `text(value, digits)`.
//!
//! ```text
//! whole   := both ("or" both)*
//! both    := negated ("and" negated)*
//! negated := "not" negated | compared
//! compared:= expr (("<" | "<=" | ">" | ">=" | "==" | "<>") expr)?
//! ```
//!
//! Both answers of an `if` must be of one kind and both count as read, so
//! whether a formula is allowed never depends on the values of the day; only
//! the one that is taken is worked out, so `if(n > 0, 1 / n, 0)` never
//! divides by zero.

use super::condition::{CmpOp, Cond};
use super::expr::{
    binary, call, eval_in, unify, BareUnits, BinOp, Expr, FormulaError, Func, Node, Parser,
    Quantity, ValOf, MAX_EVAL_DEPTH,
};
use super::lex::Tok;
use super::unit_lit::Dim;
use super::value::{truth_word, Val};

/// The words that join conditions: no unit and no name.
pub(super) fn is_logic_word(name: &str) -> bool {
    ["and", "or", "not"]
        .iter()
        .any(|w| name.eq_ignore_ascii_case(w))
}

/// Can what `e` gives be yes or no? Arithmetic never is.
fn may_be_truth(e: &Expr) -> bool {
    matches!(e, Expr::Ref(_) | Expr::If(..) | Expr::Truth(_))
}

/// `e` as a condition; `at`: where a comparison was expected when it is
/// none.
pub(super) fn condition_of(e: Expr, at: usize) -> Result<Cond, FormulaError> {
    match e {
        Expr::Test(c) => Ok(*c),
        e if may_be_truth(&e) => Ok(Cond::Is(e)),
        _ => Err(FormulaError::Expected {
            at,
            what: "fx_comparison",
        }),
    }
}

impl Parser<'_> {
    fn takes_word(&mut self, word: &str) -> bool {
        let found =
            matches!(self.peek(), Some(Tok::Name(n, false)) if n.eq_ignore_ascii_case(word));
        if found {
            self.at += 1;
            self.after_unit = false;
        }
        found
    }

    /// A formula of any kind.
    pub(super) fn whole(&mut self) -> Result<Node, FormulaError> {
        self.joined("or", Self::both, Cond::Or)
    }

    fn both(&mut self) -> Result<Node, FormulaError> {
        self.joined("and", Self::negated, Cond::And)
    }

    fn joined(
        &mut self,
        word: &str,
        part: fn(&mut Self) -> Result<Node, FormulaError>,
        join: fn(Box<Cond>, Box<Cond>) -> Cond,
    ) -> Result<Node, FormulaError> {
        let (mut left, mut h) = part(self)?;
        loop {
            let at = self.pos();
            if !self.takes_word(word) {
                return Ok((left, h));
            }
            let (right, hr) = part(self)?;
            let sides = (condition_of(left, at)?, condition_of(right, self.pos())?);
            let c = join(Box::new(sides.0), Box::new(sides.1));
            (left, h) = Self::node(Expr::Test(Box::new(c)), h.max(hr))?;
        }
    }

    fn negated(&mut self) -> Result<Node, FormulaError> {
        if !self.takes_word("not") {
            return self.compared();
        }
        let (e, h) = self.deeper(Self::negated)?;
        let c = Cond::Not(Box::new(condition_of(e, self.pos())?));
        Self::node(Expr::Test(Box::new(c)), h)
    }

    fn compared(&mut self) -> Result<Node, FormulaError> {
        let (left, h) = self.expr()?;
        let op = match self.peek() {
            Some(Tok::Sym('<')) => CmpOp::Lt,
            Some(Tok::Sym('\u{2264}')) => CmpOp::Le,
            Some(Tok::Sym('>')) => CmpOp::Gt,
            Some(Tok::Sym('\u{2265}')) => CmpOp::Ge,
            Some(Tok::Sym('=')) => CmpOp::Eq,
            Some(Tok::Sym('\u{2260}')) => CmpOp::Ne,
            _ => return Ok((left, h)),
        };
        self.at += 1;
        self.after_unit = false;
        let (right, hr) = self.expr()?;
        let c = Cond::Cmp(left, op, right);
        Self::node(Expr::Test(Box::new(c)), h.max(hr))
    }

    /// `(condition, then, else)` after the word `if`, its bracket taken.
    pub(super) fn choice(&mut self) -> Result<Node, FormulaError> {
        let mut args: Vec<Expr> = Vec::new();
        let mut h = 0;
        let mut ends = Vec::new();
        loop {
            let (e, he) = self.deeper(Self::whole)?;
            args.push(e);
            h = h.max(he);
            ends.push(self.pos());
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
        let count = args.len();
        let Ok([c, a, b]) = <[Expr; 3]>::try_from(args) else {
            return Err(FormulaError::Arity { func: "if", count });
        };
        self.after_unit = false;
        let c = condition_of(c, ends[0])?;
        // One more for the condition inside.
        Self::node(Expr::If(Box::new(c), Box::new(a), Box::new(b)), h + 1)
    }
}

/// `a op b` where one of them is no number: only texts are joined.
pub(super) fn combine(op: BinOp, a: Val, b: Val, bare: BareUnits) -> Result<Val, FormulaError> {
    match (a, b) {
        (Val::Number(a), Val::Number(b)) => binary(op, a, b, bare).map(Val::Number),
        (a, b) => match (op, a.as_text(), b.as_text()) {
            (BinOp::Add, Some(x), Some(y)) => Ok(Val::Text(format!("{x}{y}"))),
            _ => Err(FormulaError::Kinds {
                op: op.symbol(),
                a: a.sort(),
                b: b.sort(),
            }),
        },
    }
}

/// Whether `a op b` holds.
pub(super) fn compare(a: Val, op: CmpOp, b: Val, bare: BareUnits) -> Result<bool, FormulaError> {
    let kinds = FormulaError::Kinds {
        op: op.symbol(),
        a: a.sort(),
        b: b.sort(),
    };
    let same = match (a, b) {
        (Val::Number(a), Val::Number(b)) => {
            let (a, b) = unify(op.symbol(), a, b, bare)?;
            return Ok(op.holds(a.v, b.v));
        }
        (Val::Truth(a), Val::Truth(b)) => a == b,
        (Val::Choice { key, of }, Val::Written(t)) | (Val::Written(t), Val::Choice { key, of }) => {
            // A word that is misspelt would never hold and never tell.
            super::value::offered(&t, &of)?;
            key == t
        }
        (Val::Choice { key: a, .. }, Val::Choice { key: b, .. }) => a == b,
        (a, b) => match (a.as_text(), b.as_text()) {
            (Some(a), Some(b)) => a == b,
            _ => return Err(kinds),
        },
    };
    match op {
        CmpOp::Eq => Ok(same),
        CmpOp::Ne => Ok(!same),
        _ => Err(kinds),
    }
}

/// `text(value)` and `text(value, digits)`: lengths in mm, angles in
/// degrees, any other number in the unit parameters hold it in, without the
/// unit.
pub(super) fn written(args: Vec<Val>) -> Result<Val, FormulaError> {
    let mut args = args.into_iter();
    let value = args.next().ok_or(FormulaError::Empty)?;
    let digits = match args.next() {
        None => None,
        Some(d) => {
            let d = d.number_for("text")?;
            let whole = d.dim == Dim::REAL && d.v.fract() == 0.0 && (0.0..=12.0).contains(&d.v);
            Some(
                whole
                    .then_some(d.v as usize)
                    .ok_or(FormulaError::Domain("text"))?,
            )
        }
    };
    Ok(Val::Text(match value {
        Val::Text(t) | Val::Written(t) => t,
        Val::Choice { key, .. } => key,
        Val::Truth(yes) => truth_word(yes).to_owned(),
        Val::Number(q) => {
            let v = match q.dim {
                Dim::ANGLE => q.v.to_degrees(),
                // N and not kg·mm/s².
                Dim::FORCE => q.v / 1000.0,
                _ => q.v,
            };
            match digits {
                Some(n) => format!("{v:.n$}"),
                None => crate::command::number_text(v, 6),
            }
        }
    }))
}

/// `if(c, a, b)`.
pub(super) fn choose(
    (c, a, b): (&Cond, &Expr, &Expr),
    value: ValOf<'_>,
    bare: BareUnits,
    depth: usize,
) -> Result<Val, FormulaError> {
    let (a_kind, b_kind) = (probe(a, value, bare, depth)?, probe(b, value, bare, depth)?);
    let kind = one_kind(a_kind, b_kind, bare)?;
    let taken = match c.eval_in(value, bare, depth)? {
        true => a,
        false => b,
    };
    let taken = eval_in(taken, value, bare, depth)?;
    // `if(b < 50, 8, 10mm)`: the 8 is a length like the 10.
    Ok(match (taken, kind) {
        (Val::Number(q), Val::Number(k)) if q.dim != k.dim => Val::Number(bare.fit(q, k.dim)),
        (taken, _) => taken,
    })
}

/// The kind both `a` and `b` are of.
fn one_kind(a: Val, b: Val, bare: BareUnits) -> Result<Val, FormulaError> {
    let kinds = FormulaError::Kinds {
        op: "if",
        a: a.sort(),
        b: b.sort(),
    };
    match (a, b) {
        (Val::Number(a), Val::Number(b)) => {
            let (a, b) = unify("if", a, b, bare)?;
            Ok(Val::Number(Quantity {
                bare: a.bare && b.bare,
                ..a
            }))
        }
        (Val::Truth(_), Val::Truth(_)) => Ok(Val::Truth(true)),
        // One written choice among choices is one of them.
        (c @ Val::Choice { .. }, Val::Choice { .. } | Val::Written(_))
        | (Val::Written(_), c @ Val::Choice { .. }) => Ok(c),
        (a, b) if a.as_text().is_some() && b.as_text().is_some() => Ok(match (a, b) {
            (Val::Written(t), Val::Written(_)) => Val::Written(t),
            _ => Val::Text(String::new()),
        }),
        _ => Err(kinds),
    }
}

/// What `e` gives by its kind alone: every number stands at 1, so nothing is
/// divided by zero, and a formula of wrong kinds is found in a branch that is
/// not taken now.
fn probe(e: &Expr, value: ValOf<'_>, bare: BareUnits, depth: usize) -> Result<Val, FormulaError> {
    if depth >= MAX_EVAL_DEPTH {
        return Err(FormulaError::TooDeep);
    }
    let sub = |e: &Expr| probe(e, value, bare, depth + 1);
    let one = |v: Val| match v {
        Val::Number(q) => Val::Number(Quantity { v: 1.0, ..q }),
        other => other,
    };
    Ok(one(match e {
        Expr::Num(..) | Expr::Pi | Expr::Truth(_) | Expr::Text(_) => {
            eval_in(e, value, bare, depth)?
        }
        Expr::Ref(r) => value(r)?,
        Expr::Neg(e) => Val::Number(sub(e)?.number_for("-")?),
        Expr::Bin(BinOp::Pow, a, b) => {
            let (a, exponent) = (sub(a)?.number_for("^")?, sub(b)?.number_for("^")?);
            // The unit of the result follows from the exponent itself.
            let exponent = match a.dim == Dim::REAL {
                true => exponent,
                false => eval_in(b, value, bare, depth + 1)?.number_for("^")?,
            };
            Val::Number(binary(BinOp::Pow, a, exponent, bare)?)
        }
        Expr::Bin(op, a, b) => combine(*op, sub(a)?, sub(b)?, bare)?,
        Expr::Call(Func::Text, args) => {
            args.iter().try_for_each(|a| sub(a).map(|_| ()))?;
            Val::Text(String::new())
        }
        Expr::Call(f, args) => {
            let numbers = args.iter().map(|a| sub(a)?.number_for(f.name()));
            Val::Number(call(*f, &numbers.collect::<Result<Vec<_>, _>>()?, bare)?)
        }
        Expr::Test(c) => {
            probe_condition(c, value, bare, depth + 1)?;
            Val::Truth(true)
        }
        Expr::If(c, a, b) => {
            probe_condition(c, value, bare, depth + 1)?;
            one_kind(sub(a)?, sub(b)?, bare)?
        }
    }))
}

fn probe_condition(
    c: &Cond,
    value: ValOf<'_>,
    bare: BareUnits,
    depth: usize,
) -> Result<(), FormulaError> {
    if depth >= MAX_EVAL_DEPTH {
        return Err(FormulaError::TooDeep);
    }
    let sub = |c: &Cond| probe_condition(c, value, bare, depth + 1);
    match c {
        Cond::Not(a) => sub(a),
        Cond::And(a, b) | Cond::Or(a, b) => sub(a).and_then(|()| sub(b)),
        Cond::Is(e) => is_truth(probe(e, value, bare, depth + 1)?).map(|_| ()),
        Cond::Cmp(a, op, b) => {
            let a = probe(a, value, bare, depth + 1)?;
            compare(a, *op, probe(b, value, bare, depth + 1)?, bare).map(|_| ())
        }
    }
}

/// What a condition that is no comparison says.
pub(super) fn is_truth(v: Val) -> Result<bool, FormulaError> {
    match v {
        Val::Truth(yes) => Ok(yes),
        other => Err(FormulaError::Gives {
            expected: super::value::Sort::Truth,
            found: other.sort(),
        }),
    }
}
