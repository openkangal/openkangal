// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{Sort, Usual};
use crate::BlockError;
use kangal_artisan::value::{convert, Value, ValueType};
use kangal_artisan::Node;

/// The settings of a block, or the usual ones.
pub struct Given<'a> {
    pub(super) node: &'a Node,
    pub(super) sort: &'static Sort,
    /// For a reason.
    pub(super) name: &'a str,
}

/// Rows in a table; more is no table a person typed.
const MOST_ROWS: usize = 100_000;

impl Given<'_> {
    pub(super) fn wrong<T>(&self, why: impl std::fmt::Display) -> Result<T, BlockError> {
        BlockError::drawn(format!("{}: {why}", self.name))
    }

    pub fn number(&self, id: &str) -> Result<f64, BlockError> {
        let usual = self.sort.options.iter().find(|o| o.0 == id).map(|o| o.1);
        let value = match (self.node.options.get(id), usual) {
            (Some(v), _) => match convert(v, ValueType::Number) {
                Ok(Value::Number(v)) => Some(v),
                _ => None,
            },
            (None, Some(Usual::Number(v))) => Some(v),
            _ => None,
        };
        match value.filter(|v| v.is_finite()) {
            Some(v) => Ok(v),
            None => self.wrong(format_args!("{id} is no number")),
        }
    }

    pub fn above_0(&self, id: &str) -> Result<f64, BlockError> {
        let v = self.number(id)?;
        match v > 0.0 {
            true => Ok(v),
            false => self.wrong(format_args!("{id} is above 0")),
        }
    }

    pub fn not_below_0(&self, id: &str) -> Result<f64, BlockError> {
        let v = self.number(id)?;
        match v >= 0.0 {
            true => Ok(v),
            false => self.wrong(format_args!("{id} is not below 0")),
        }
    }

    pub fn text(&self, id: &str) -> String {
        let usual = self.sort.options.iter().find(|o| o.0 == id).map(|o| o.1);
        match (self.node.options.get(id), usual) {
            (Some(v), _) => v.to_string(),
            (None, Some(Usual::Text(t))) => t.to_owned(),
            _ => String::new(),
        }
    }

    /// Numbers with spaces or commas between them.
    pub fn list(&self, id: &str) -> Result<Vec<f64>, BlockError> {
        match numbers(&self.text(id)) {
            Some(all) if !all.is_empty() => Ok(all),
            _ => self.wrong(format_args!(
                "{id} are numbers with spaces between them: 1 0.4 1"
            )),
        }
    }

    /// Pairs of numbers with a semicolon between two rows.
    pub fn rows(&self, id: &str) -> Result<Vec<[f64; 2]>, BlockError> {
        let text = self.text(id);
        let rows = text.split([';', '\n']).filter(|r| !r.trim().is_empty());
        let row = |r: &str| match numbers(r)?[..] {
            [a, b] => Some([a, b]),
            _ => None,
        };
        let rows: Option<Vec<[f64; 2]>> = rows.take(MOST_ROWS + 1).map(row).collect();
        match rows {
            Some(rows) if !rows.is_empty() && rows.len() <= MOST_ROWS => Ok(rows),
            _ => self.wrong(format_args!("{id} is a table of pairs: 0 0; 1 5; 2 5")),
        }
    }

    /// One of `all`.
    pub fn one_of<T: Copy>(&self, id: &str, all: &[(&str, T)]) -> Result<T, BlockError> {
        let text = self.text(id).trim().to_lowercase();
        match all.iter().find(|(name, _)| *name == text) {
            Some((_, v)) => Ok(*v),
            None => {
                let names: Vec<&str> = all.iter().map(|a| a.0).collect();
                self.wrong(format_args!("{id} is one of {}", names.join(", ")))
            }
        }
    }
}

fn numbers(text: &str) -> Option<Vec<f64>> {
    let all = text.split(|c: char| c.is_whitespace() || c == ',');
    let all = all.filter(|w| !w.is_empty());
    let one = |w: &str| w.parse().ok().filter(|v: &f64| v.is_finite());
    all.map(one).collect()
}
