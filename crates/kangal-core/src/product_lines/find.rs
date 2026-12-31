// SPDX-License-Identifier: AGPL-3.0-or-later
//! The filter of a tree: what is typed leaves the rows that have every word
//! of it, with the branches they are on (docs/design/product-tree.md
//! section 5). For the trees of all documents.

use crate::instance_name::squeezed;

/// Which rows the filter leaves; every one before anything is typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    shown: Vec<bool>,
    open: Vec<bool>,
    found: Vec<bool>,
}

impl Found {
    pub fn filters(&self) -> bool {
        !self.shown.is_empty()
    }

    pub fn shows(&self, row: usize) -> bool {
        self.shown.get(row).copied().unwrap_or(!self.filters())
    }

    /// Is the branch open whatever its box says: something was found below?
    pub fn opens(&self, row: usize) -> bool {
        self.open.get(row).copied().unwrap_or(false)
    }

    /// Has the row itself what was typed?
    pub fn has(&self, row: usize) -> bool {
        self.found.get(row).copied().unwrap_or(false)
    }

    pub fn first(&self) -> Option<usize> {
        self.found.iter().position(|f| *f)
    }
}

/// `rows` as their depths and texts, `None` for one that is not looked at
/// itself.
pub fn find<'a>(rows: impl Iterator<Item = (usize, Option<&'a str>)>, typed: &str) -> Found {
    let words: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    let mut out = Found::default();
    if words.is_empty() {
        return out;
    }
    // The rows above the one looked at, and the depth of a found one above.
    let mut above: Vec<(usize, usize)> = Vec::new();
    let mut below: Option<usize> = None;
    for (i, (depth, text)) in rows.enumerate() {
        above.retain(|a| a.1 < depth);
        below = below.filter(|b| *b < depth);
        let hit = text.is_some_and(|t| has_words(t, &words));
        out.found.push(hit);
        out.open.push(false);
        out.shown.push(hit || below.is_some());
        if hit {
            for (a, _) in &above {
                out.shown[*a] = true;
                out.open[*a] = true;
            }
            below = below.or(Some(depth));
        }
        above.push((i, depth));
    }
    out
}

/// `M3x10` finds `M3 x 10` too.
fn has_words(text: &str, words: &[String]) -> bool {
    let (plain, close) = (text.to_lowercase(), squeezed(text));
    words
        .iter()
        .all(|w| plain.contains(w.as_str()) || close.contains(w.as_str()))
}
