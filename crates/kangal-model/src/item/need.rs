// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a design needs of an item: `thrust >= 1850 and mass <= limit and
//! bore = 5 mm and maker <> "X"`. The language is that of rules and of the
//! filter of design tables (`params::condition`), with texts in quotes. A
//! name that is no column is a value the design gives: an input of the
//! block.
//!
//! Of an item the answer is one of three: it fits, it misses by so much, or
//! it is not known, because the sheet does not say.

use super::{same, Angles, Catalogue, Cell, Column, Kind};
use crate::i18n::Lang;
use crate::params::condition::{self, CmpOp, Cond};
use crate::params::expr::{self, BareUnits, Dim, Expr, FormulaError, Quantity};
use crate::params::{ParamId, ParamRef};
use kangal_artisan::Value;
use std::cell::RefCell;

/// The numbers from which the references of a need stand for inputs and for
/// texts; those below are columns.
const INPUTS: u64 = 1 << 20;
const TEXTS: u64 = 1 << 21;

/// Is an item what is needed?
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Fits,
    /// It does not: the sum of what it lacks, each as a part of the greater
    /// of the two numbers.
    Misses(f64),
    /// Something the need asks for is not known of it.
    Unknown,
}

/// What a reference in a need stands for.
enum Named<'a> {
    Column(usize),
    Input(usize),
    Text(&'a str),
}

#[derive(Clone, Debug)]
pub struct Need {
    condition: Option<Cond>,
    /// The names that are no columns, in their order.
    pub inputs: Vec<String>,
    texts: Vec<String>,
}

/// A need in the form the conditions are parsed in: one `=` as two, texts
/// and names with spaces in backquotes. The texts are taken out.
fn plain(text: &str, columns: &[Column]) -> Result<(String, Vec<String>), String> {
    // Longest first, so that `Bore depth` is not read as `Bore`.
    let is_plain = |c: &&Column| expr::is_plain_name(&c.name);
    let mut wide: Vec<&str> = columns
        .iter()
        .filter(|c| !is_plain(c))
        .map(|c| c.name.as_str())
        .collect();
    wide.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut out = String::new();
    let mut texts = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let before = out.trim_end().chars().next_back();
        let after_sign = before.is_none_or(|b| matches!(b, '=' | '<' | '>'));
        // After a number it is the sign of an inch.
        if c == '"' && after_sign {
            let (inner, end) = rest[1..].split_once('"').ok_or("a quote is not closed")?;
            out += &format!("`\"{}`", texts.len());
            texts.push(inner.to_owned());
            rest = end;
            continue;
        }
        if c == '`' {
            let end = rest[1..].find('`').ok_or("a ` is not closed")? + 2;
            out += &rest[..end];
            rest = &rest[end..];
            continue;
        }
        let begins = !out.chars().next_back().is_some_and(char::is_alphanumeric);
        if let Some(name) = wide.iter().find(|n| begins && starts_with_name(rest, n)) {
            out += &format!("`{name}`");
            rest = &rest[name.len()..];
            continue;
        }
        let is_lone = c == '='
            && !matches!(out.chars().next_back(), Some('=' | '<' | '>' | '!'))
            && !rest[1..].starts_with('=');
        out.push_str(if is_lone { "==" } else { "" });
        if !is_lone {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    Ok((out, texts))
}

/// Does `text` begin with `name`, any case, as a word of its own?
fn starts_with_name(text: &str, name: &str) -> bool {
    let Some(own) = text.get(..name.len()) else {
        return false;
    };
    let next = text[name.len()..].chars().next();
    own.eq_ignore_ascii_case(name) && !next.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

impl Need {
    /// Reads `text`; an empty one is a need every item fits.
    pub fn parse(text: &str, catalogue: &Catalogue) -> Result<Need, String> {
        if text.trim().is_empty() {
            return Ok(Need {
                condition: None,
                inputs: Vec::new(),
                texts: Vec::new(),
            });
        }
        let (plain, texts) = plain(text, &catalogue.columns)?;
        let inputs: RefCell<Vec<String>> = RefCell::default();
        let resolve = |name: &str| {
            let id = if let Some(n) = name.strip_prefix('"') {
                TEXTS + n.parse::<u64>().ok()?
            } else if let Some(c) = catalogue.column(name) {
                c as u64
            } else {
                let mut all = inputs.borrow_mut();
                let known = all.iter().position(|n| same(n, name));
                INPUTS
                    + known.unwrap_or_else(|| {
                        all.push(name.trim().to_owned());
                        all.len() - 1
                    }) as u64
            };
            Some(ParamRef::User(ParamId(id)))
        };
        let condition = condition::parse(&plain, &resolve);
        // A name alone asks nothing: a catalogue has no yes and no.
        let condition = condition.and_then(|c| match c.takes_truth() {
            true => Err(FormulaError::Expected {
                at: plain.trim().chars().count(),
                what: "fx_comparison",
            }),
            false => Ok(c),
        });
        let condition = condition.map_err(|e| format!("the need: {}", e.text(Lang::En)))?;
        Ok(Need {
            condition: Some(condition),
            inputs: inputs.into_inner(),
            texts,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.condition.is_none()
    }

    fn named(&self, r: &ParamRef) -> Named<'_> {
        let ParamRef::User(ParamId(id)) = r else {
            return Named::Text("");
        };
        match *id {
            id if id >= TEXTS => {
                let own = self.texts.get((id - TEXTS) as usize);
                Named::Text(own.map_or("", String::as_str))
            }
            id if id >= INPUTS => Named::Input((id - INPUTS) as usize),
            id => Named::Column(id as usize),
        }
    }
}

/// A need with the values of its inputs, asked of the items of a catalogue.
pub struct Question<'a> {
    pub need: &'a Need,
    pub catalogue: &'a Catalogue,
    /// One for each of [`Need::inputs`].
    pub given: &'a [Value],
    pub angles: Angles,
}

/// One side of a comparison of texts; none: not known.
type Side = Option<String>;

impl Question<'_> {
    /// Does item `item` fit? An error is one of the need, not of the item.
    pub fn judge(&self, item: usize) -> Result<Verdict, String> {
        match &self.need.condition {
            Some(c) => self.of(c, item),
            None => Ok(Verdict::Fits),
        }
    }

    fn of(&self, c: &Cond, item: usize) -> Result<Verdict, String> {
        use Verdict::{Fits, Misses, Unknown};
        Ok(match c {
            Cond::Cmp(a, op, b) => self.compared(a, *op, b, item)?,
            // Refused when the need was read.
            Cond::Is(_) => Unknown,
            Cond::Not(a) => match self.of(a, item)? {
                Fits => Misses(1.0),
                Misses(_) => Fits,
                Unknown => Unknown,
            },
            Cond::And(a, b) => match (self.of(a, item)?, self.of(b, item)?) {
                (Misses(a), Misses(b)) => Misses(a + b),
                (Misses(m), _) | (_, Misses(m)) => Misses(m),
                (Unknown, _) | (_, Unknown) => Unknown,
                (Fits, Fits) => Fits,
            },
            Cond::Or(a, b) => match (self.of(a, item)?, self.of(b, item)?) {
                (Fits, _) | (_, Fits) => Fits,
                (Unknown, _) | (_, Unknown) => Unknown,
                (Misses(a), Misses(b)) => Misses(a.min(b)),
            },
        })
    }

    fn compared(&self, a: &Expr, op: CmpOp, b: &Expr, item: usize) -> Result<Verdict, String> {
        if self.is_text(a) || self.is_text(b) {
            return self.texts_compared(a, op, b, item);
        }
        let unit = self.unit(a).or_else(|| self.unit(b));
        let bare = BareUnits {
            other: unit,
            ..BareUnits::FORMULA
        };
        let value = |r: &ParamRef| self.quantity(r, item, unit.map(|u| u.0));
        let side = |e: &Expr| match expr::eval_quantities(e, &value, bare) {
            Ok(q) => Ok(Some(q)),
            // What `quantity` says of an empty cell.
            Err(FormulaError::Empty) => Ok(None),
            Err(e) => Err(format!("the need: {}", e.text(Lang::En))),
        };
        let (Some(a), Some(b)) = (side(a)?, side(b)?) else {
            return Ok(Verdict::Unknown);
        };
        let (a, b) = (bare.fit(a, b.dim), bare.fit(b, a.dim));
        if a.dim != b.dim {
            return Err(format!(
                "the need compares {} with {}",
                a.dim.text(Lang::En),
                b.dim.text(Lang::En)
            ));
        }
        if op.holds(a.v, b.v) {
            return Ok(Verdict::Fits);
        }
        let most = a.v.abs().max(b.v.abs()).max(1e-300);
        Ok(Verdict::Misses((a.v - b.v).abs() / most))
    }

    /// The unit of the first column in `e` that has one of another kind than
    /// lengths and angles: numbers without a unit are in it.
    fn unit(&self, e: &Expr) -> Option<(Dim, f64)> {
        e.refs().iter().find_map(|r| match self.need.named(r) {
            Named::Column(c) => {
                let u = self.catalogue.columns.get(c)?.unit_lit()?;
                Some((u.dim(), u.factor()))
            }
            _ => None,
        })
    }

    /// The value of a reference; `beside`: of what the other column is.
    fn quantity(
        &self,
        r: &ParamRef,
        item: usize,
        beside: Option<Dim>,
    ) -> Result<Quantity, FormulaError> {
        let plain = |v: f64, bare: bool| Quantity {
            v,
            dim: Dim::REAL,
            bare,
        };
        match self.need.named(r) {
            Named::Text(t) => Err(FormulaError::UnknownName(t.to_owned())),
            Named::Input(i) => {
                let v = self.given.get(i).and_then(Value::as_number);
                let v = v.ok_or_else(|| FormulaError::UnknownName(self.input(i).to_owned()))?;
                // An angle written without a unit is in degrees.
                let in_radians = self.angles == Angles::Radians;
                Ok(match in_radians && beside == Some(Dim::ANGLE) {
                    true => plain(v.to_degrees(), true),
                    false => plain(v, true),
                })
            }
            Named::Column(c) => {
                let v = self.catalogue.number(item, c).ok_or(FormulaError::Empty)?;
                let unit = self.catalogue.columns[c].unit_lit();
                Ok(unit.map_or(plain(v, false), |u| Quantity {
                    v: u.value(v),
                    dim: u.dim(),
                    bare: false,
                }))
            }
        }
    }

    fn input(&self, i: usize) -> &str {
        self.need.inputs.get(i).map_or("?", String::as_str)
    }

    fn is_text(&self, e: &Expr) -> bool {
        let Expr::Ref(r) = e else { return false };
        match self.need.named(r) {
            Named::Text(_) => true,
            Named::Column(c) => {
                (self.catalogue.columns.get(c)).is_some_and(|c| c.kind == Kind::Text)
            }
            Named::Input(_) => false,
        }
    }

    fn text_side(&self, e: &Expr, item: usize) -> Result<Side, String> {
        let Expr::Ref(r) = e else {
            return Ok(Some(e.print(&|r| self.name(r))));
        };
        Ok(match self.need.named(r) {
            Named::Text(t) => Some(t.to_owned()),
            Named::Input(i) => self.given.get(i).map(Value::to_string),
            Named::Column(c) => self.catalogue.cell(item, c).map(Cell::to_string),
        })
    }

    fn texts_compared(
        &self,
        a: &Expr,
        op: CmpOp,
        b: &Expr,
        item: usize,
    ) -> Result<Verdict, String> {
        let (Some(a), Some(b)) = (self.text_side(a, item)?, self.text_side(b, item)?) else {
            return Ok(Verdict::Unknown);
        };
        let holds = match op {
            CmpOp::Eq => same(&a, &b),
            CmpOp::Ne => !same(&a, &b),
            _ => return Err("the need: texts are the same (=) or not (<>)".into()),
        };
        Ok(if holds {
            Verdict::Fits
        } else {
            Verdict::Misses(1.0)
        })
    }

    fn name(&self, r: &ParamRef) -> String {
        match self.need.named(r) {
            Named::Text(t) => format!("\"{t}\""),
            Named::Input(i) => self.input(i).to_owned(),
            Named::Column(c) => (self.catalogue.columns.get(c))
                .map_or("?", |c| c.name.as_str())
                .into(),
        }
    }

    /// The comparisons `item` does not keep or whose answer is not known, in
    /// words: `mass <= 160, but mass is 172 g`.
    pub fn against(&self, item: usize) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(c) = &self.need.condition {
            self.say(c, item, &mut out);
        }
        out
    }

    fn say(&self, c: &Cond, item: usize, out: &mut Vec<String>) {
        if self.of(c, item) == Ok(Verdict::Fits) {
            return;
        }
        if let Cond::And(a, b) = c {
            self.say(a, item, out);
            self.say(b, item, out);
            return;
        }
        let known = c.refs().into_iter().filter_map(|r| {
            let own = match self.need.named(&r) {
                Named::Column(c) => {
                    let column = self.catalogue.columns.get(c)?;
                    let cell = self.catalogue.cell(item, c);
                    cell.map_or("not known".into(), |v| column.written(v))
                }
                Named::Input(i) => self.given.get(i)?.to_string(),
                Named::Text(_) => return None,
            };
            Some(format!("{} is {own}", self.name(&r)))
        });
        let known: Vec<String> = known.collect();
        out.push(format!(
            "{}, but {}",
            c.print(&|r| self.name(r)),
            known.join(" and ")
        ));
    }
}
