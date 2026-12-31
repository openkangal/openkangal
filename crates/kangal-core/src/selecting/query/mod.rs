// SPDX-License-Identifier: AGPL-3.0-or-later
//! Search by condition: what the user writes in the Search box, read into a
//! condition ([`parse`]) and tried on every feature of a part or component
//! of a product ([`find`]) (docs/design/selection.md).
//!
//! `pocket` finds names holding the word; `name=Hole*`, `kind=EdgeFillet`,
//! `colour=red`, `in=PartBody`, `set="Bolt faces"`, `group=Ribs`,
//! `visible=no`, `failed=yes` and `Radius<5` compare; `and` (or nothing
//! between them), `or`, `not` and brackets join them.

mod matching;
mod parse;

pub use matching::{find, kind_name, KINDS};
pub use parse::parse;

/// How a value is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Is,
    IsNot,
    Less,
    AtMost,
    More,
    AtLeast,
}

impl Op {
    pub fn text(self) -> &'static str {
        match self {
            Op::Is => "=",
            Op::IsNot => "!=",
            Op::Less => "<",
            Op::AtMost => "<=",
            Op::More => ">",
            Op::AtLeast => ">=",
        }
    }
}

/// What is asked of an object.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    All(Vec<Cond>),
    Any(Vec<Cond>),
    Not(Box<Cond>),
    /// The name holds the text (a bare word).
    Holds(String),
    /// A property compared with a value: `key` in lower case.
    Is {
        key: Key,
        op: Op,
        value: String,
    },
}

/// The properties a condition may name.
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Name,
    Kind,
    Colour,
    /// The body or geometrical set it is in, at any depth.
    In,
    /// A selection set.
    Set,
    Group,
    /// Shown or in the no-show space.
    Visible,
    Active,
    /// Its last update failed.
    Failed,
    /// A parameter of the feature, by its path or the last part of it.
    Param(String),
}

/// Why a condition cannot be read: the i18n key of the reason, and the
/// place in the text (in characters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryError {
    pub key: &'static str,
    pub at: usize,
}

/// `value` as it must be written in a condition: in quotes when it holds
/// anything but letters, digits and a few signs.
pub fn quoted(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '*' | '?' | '#' | '\\'));
    if plain {
        value.to_owned()
    } else {
        format!("\"{}\"", value.replace('"', ""))
    }
}
