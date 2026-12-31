// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a parameter holds and what a formula gives (docs/design/values.md):
//! a number with its dimension, yes or no, a text, or one of a list of
//! choices. None of them turns into another by itself: yes is not 1.

use super::expr::{FormulaError, Quantity};
use super::unit_lit::Dim;
use super::ParamKind;
use crate::i18n::{tr, Lang};

/// The value of a parameter, in the unit its kind is held in.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// mm, radians, mm², mm³, kg, N, or a plain number.
    Number(f64),
    Truth(bool),
    Text(String),
    /// One of the choices of the parameter, by its word.
    Choice(String),
}

impl Held {
    /// The number that stands for it where only numbers go: yes is kept as
    /// 1 and no as 0; a text has none and is 0.
    pub fn number(&self) -> f64 {
        match self {
            Held::Number(v) => *v,
            Held::Truth(yes) => f64::from(u8::from(*yes)),
            Held::Text(_) | Held::Choice(_) => 0.0,
        }
    }

    /// The text of a text or a choice; empty for the others.
    pub fn words(&self) -> &str {
        match self {
            Held::Text(t) | Held::Choice(t) => t,
            Held::Number(_) | Held::Truth(_) => "",
        }
    }

    /// What `v` or `words` is for a parameter of `kind`.
    pub fn of(kind: ParamKind, v: f64, words: &str) -> Held {
        match kind {
            ParamKind::Truth => Held::Truth(v != 0.0),
            ParamKind::Text => Held::Text(words.to_owned()),
            ParamKind::Choice => Held::Choice(words.to_owned()),
            _ => Held::Number(v),
        }
    }
}

/// `yes`, `no`, `true`, `false`, `1` or `0`, any case; `None` for all else,
/// an empty text above all.
pub fn truth_of(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// The word a formula is written with for yes or no.
pub fn truth_word(yes: bool) -> &'static str {
    match yes {
        true => "yes",
        false => "no",
    }
}

/// What sort a value is, for a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Number(Dim),
    Truth,
    Text,
    Choice,
}

impl Sort {
    pub fn text(self, lang: Lang) -> String {
        let key = match self {
            Sort::Number(dim) => return dim.text(lang),
            Sort::Truth => "fx_sort_truth",
            Sort::Text => "fx_sort_text",
            Sort::Choice => "fx_sort_choice",
        };
        tr(lang, key).to_owned()
    }
}

/// A value while a formula is worked out.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Number(Quantity),
    Truth(bool),
    Text(String),
    /// A text written in the formula itself: it also stands for a choice.
    Written(String),
    /// A choice with the list it is out of.
    Choice {
        key: String,
        of: Vec<String>,
    },
}

impl Val {
    /// A parameter's value; `of`: its choices.
    pub fn new(held: Held, kind: ParamKind, of: &[String]) -> Val {
        match held {
            Held::Number(v) => Val::Number(Quantity {
                v: v * kind.coherent(),
                dim: Dim::of(kind),
                bare: false,
            }),
            Held::Truth(yes) => Val::Truth(yes),
            Held::Text(t) => Val::Text(t),
            Held::Choice(key) => Val::Choice {
                key,
                of: of.to_vec(),
            },
        }
    }

    pub fn sort(&self) -> Sort {
        match self {
            Val::Number(q) => Sort::Number(q.dim),
            Val::Truth(_) => Sort::Truth,
            Val::Text(_) | Val::Written(_) => Sort::Text,
            Val::Choice { .. } => Sort::Choice,
        }
    }

    /// The text of a text (not of a choice).
    pub(super) fn as_text(&self) -> Option<&str> {
        match self {
            Val::Text(t) | Val::Written(t) => Some(t),
            _ => None,
        }
    }

    /// The number `func` asks for.
    pub(super) fn number_for(self, func: &'static str) -> Result<Quantity, FormulaError> {
        match self {
            Val::Number(q) => Ok(q),
            other => Err(FormulaError::NotNumber {
                func,
                found: other.sort(),
            }),
        }
    }
}

/// Is `key` one of `of`? The refusal names them.
pub(super) fn offered(key: &str, of: &[String]) -> Result<(), FormulaError> {
    match of.iter().any(|o| o == key) {
        true => Ok(()),
        false => Err(FormulaError::NotOffered {
            key: key.to_owned(),
            of: of.to_vec(),
        }),
    }
}

/// The value a parameter of `kind` (with the choices `of`) takes from what
/// its formula gives.
pub fn assign_val(
    val: Val,
    kind: ParamKind,
    of: &[String],
    bare: super::expr::BareUnits,
) -> Result<Held, FormulaError> {
    let found = val.sort();
    let wrong = || FormulaError::Gives {
        expected: kind.sort(),
        found,
    };
    match (kind, val) {
        (ParamKind::Truth, Val::Truth(yes)) => Ok(Held::Truth(yes)),
        (ParamKind::Text, Val::Text(t) | Val::Written(t)) => Ok(Held::Text(t)),
        (ParamKind::Choice, Val::Written(key) | Val::Choice { key, .. }) => {
            offered(&key, of)?;
            Ok(Held::Choice(key))
        }
        (kind, Val::Number(q)) if kind.is_number() => {
            super::expr::assign(q, kind, bare).map(Held::Number)
        }
        _ => Err(wrong()),
    }
}

/// What the words of a table cell, or words typed into a row, give a
/// parameter that holds no number.
pub fn read_words(text: &str, kind: ParamKind, of: &[String]) -> Result<Held, FormulaError> {
    let text = text.trim();
    match kind {
        ParamKind::Truth if text.is_empty() => Err(FormulaError::Empty),
        ParamKind::Truth => truth_of(text)
            .map(Held::Truth)
            .ok_or_else(|| FormulaError::NotTruth(text.to_owned())),
        ParamKind::Choice => {
            offered(text, of)?;
            Ok(Held::Choice(text.to_owned()))
        }
        _ => Ok(Held::Text(text.to_owned())),
    }
}
