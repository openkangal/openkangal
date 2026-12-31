// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boolean conditions of rules, checks and table filters
//! (docs/design/design-table.md §6): comparisons (`< <= > >= == <>`) of two
//! formulas and values that are yes or no themselves, joined with `and`, `or`,
//! `not` and parentheses. The sides are formulas of `expr.rs`.

use super::expr::{self, BareUnits, Expr, FormulaError, ValOf, ValueOf, MAX_EVAL_DEPTH};
use super::ParamRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl CmpOp {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
            CmpOp::Eq => "==",
            CmpOp::Ne => "<>",
        }
    }

    /// Does it hold between two numbers? Values computed two ways are equal
    /// within round-off.
    pub(crate) fn holds(self, a: f64, b: f64) -> bool {
        let same = (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        match self {
            CmpOp::Lt => !same && a < b,
            CmpOp::Le => same || a < b,
            CmpOp::Gt => !same && a > b,
            CmpOp::Ge => same || a > b,
            CmpOp::Eq => same,
            CmpOp::Ne => !same,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    Cmp(Expr, CmpOp, Expr),
    /// A value that is yes or no itself.
    Is(Expr),
    Not(Box<Cond>),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
}

impl Cond {
    pub fn refs(&self) -> Vec<ParamRef> {
        let mut out = Vec::new();
        self.collect_refs(&mut out);
        out
    }

    pub(crate) fn collect_refs(&self, out: &mut Vec<ParamRef>) {
        match self {
            Cond::Cmp(a, _, b) => {
                for r in a.refs().into_iter().chain(b.refs()) {
                    if !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
            Cond::Is(e) => e.collect_refs(out),
            Cond::Not(a) => a.collect_refs(out),
            Cond::And(a, b) | Cond::Or(a, b) => {
                a.collect_refs(out);
                b.collect_refs(out);
            }
        }
    }

    /// The condition as text, parameters written by `name`.
    pub fn print(&self, name: &dyn Fn(&ParamRef) -> String) -> String {
        let wrapped = |c: &Cond, when: bool| {
            let s = c.print(name);
            if when {
                format!("({s})")
            } else {
                s
            }
        };
        match self {
            Cond::Cmp(a, op, b) => {
                // A condition compared with yes or no stands in brackets.
                let side = |e: &Expr| {
                    let mut out = String::new();
                    e.print_into(&mut out, name, 1);
                    out
                };
                format!("{} {} {}", side(a), op.symbol(), side(b))
            }
            Cond::Is(e) => e.print(name),
            Cond::Not(a) => format!(
                "not {}",
                wrapped(a, matches!(**a, Cond::And(..) | Cond::Or(..)))
            ),
            Cond::And(a, b) => format!(
                "{} and {}",
                wrapped(a, matches!(**a, Cond::Or(..))),
                wrapped(b, matches!(**b, Cond::And(..) | Cond::Or(..)))
            ),
            Cond::Or(a, b) => format!(
                "{} or {}",
                a.print(name),
                wrapped(b, matches!(**b, Cond::Or(..)))
            ),
        }
    }

    /// The condition with `f` of every reference in its place.
    pub fn with_refs(&self, f: &dyn Fn(&ParamRef) -> Expr) -> Cond {
        let sub = |c: &Cond| Box::new(c.with_refs(f));
        match self {
            Cond::Cmp(a, op, b) => Cond::Cmp(a.with_refs(f), *op, b.with_refs(f)),
            Cond::Is(e) => Cond::Is(e.with_refs(f)),
            Cond::Not(a) => Cond::Not(sub(a)),
            Cond::And(a, b) => Cond::And(sub(a), sub(b)),
            Cond::Or(a, b) => Cond::Or(sub(a), sub(b)),
        }
    }

    /// Is a part of it no comparison but a value that is yes or no?
    pub fn takes_truth(&self) -> bool {
        match self {
            Cond::Cmp(..) => false,
            Cond::Is(_) => true,
            Cond::Not(a) => a.takes_truth(),
            Cond::And(a, b) | Cond::Or(a, b) => a.takes_truth() || b.takes_truth(),
        }
    }

    /// Whether the condition holds now, of numbers and of yes and no.
    pub fn eval(&self, value: ValueOf<'_>) -> Result<bool, FormulaError> {
        self.eval_any(&|r| expr::number_val(value(r)?))
    }

    /// Whether it holds now, whatever the references hold.
    pub fn eval_any(&self, value: ValOf<'_>) -> Result<bool, FormulaError> {
        self.eval_in(value, BareUnits::FORMULA, 0)
    }

    pub(super) fn eval_in(
        &self,
        value: ValOf<'_>,
        bare: BareUnits,
        depth: usize,
    ) -> Result<bool, FormulaError> {
        if depth >= MAX_EVAL_DEPTH {
            return Err(FormulaError::TooDeep);
        }
        let sub = |c: &Cond| c.eval_in(value, bare, depth + 1);
        let side = |e: &Expr| expr::eval_in(e, value, bare, depth + 1);
        Ok(match self {
            Cond::Not(a) => !sub(a)?,
            Cond::And(a, b) => sub(a)? & sub(b)?,
            Cond::Or(a, b) => sub(a)? | sub(b)?,
            Cond::Is(e) => super::logic::is_truth(side(e)?)?,
            Cond::Cmp(a, op, b) => super::logic::compare(side(a)?, *op, side(b)?, bare)?,
        })
    }
}

/// The characters of `text` that are outside backquotes, stored references
/// (`{u:3}`), texts in quotes and parentheses, with their byte position and paren depth 0.
pub(crate) fn top_level(text: &str) -> Vec<(usize, char)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut skip_to: Option<char> = None;
    for (i, c) in text.char_indices() {
        if let Some(end) = skip_to {
            if c == end {
                skip_to = None;
            }
            continue;
        }
        match c {
            '`' => skip_to = Some('`'),
            // After a number it is the sign of an inch.
            '"' if !follows_number(&text[..i]) => skip_to = Some('"'),
            '{' if is_stored_ref(&text[i..]) => skip_to = Some('}'),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push((i, c)),
            _ => {}
        }
    }
    out
}

/// Does `before` end in a number?
fn follows_number(before: &str) -> bool {
    let last = before.trim_end().chars().next_back();
    last.is_some_and(|c| c.is_ascii_digit() || c == '.')
}

/// Does `text` start with a stored reference?
pub(crate) fn is_stored_ref(text: &str) -> bool {
    text.starts_with("{u:") || text.starts_with("{f:")
}

/// The first top-level comparison: position, length, operator.
pub fn comparison(text: &str) -> Option<(usize, usize, CmpOp)> {
    top_level(text).into_iter().find_map(|(i, c)| {
        let two = text[i..].get(..2);
        match (c, two) {
            ('<', Some("<=")) => Some((i, 2, CmpOp::Le)),
            ('<', Some("<>")) => Some((i, 2, CmpOp::Ne)),
            ('>', Some(">=")) => Some((i, 2, CmpOp::Ge)),
            ('=', Some("==")) => Some((i, 2, CmpOp::Eq)),
            ('!', Some("!=")) => Some((i, 2, CmpOp::Ne)),
            ('<', _) => Some((i, 1, CmpOp::Lt)),
            ('>', _) => Some((i, 1, CmpOp::Gt)),
            _ => None,
        }
    })
}

/// Parses a condition; names are looked up with `resolve`. The grammar is that
/// of formulas (`logic.rs`).
pub fn parse(text: &str, resolve: &dyn Fn(&str) -> Option<ParamRef>) -> Result<Cond, FormulaError> {
    let e = expr::parse(text, resolve)?;
    super::logic::condition_of(e, text.trim().chars().count())
}
