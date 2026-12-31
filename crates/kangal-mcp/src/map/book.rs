// SPDX-License-Identifier: AGPL-3.0-or-later
//! The recipes of the guide for agents: calls that run as they stand. The
//! map names them, a test runs them.

use super::slug;
use crate::guide;
use std::sync::OnceLock;

#[derive(Debug)]
pub struct Recipe {
    /// Its title as part of an address: `sketch-and-pad`.
    pub key: String,
    pub title: String,
    /// What is said of it, with the calls in fenced blocks.
    pub text: String,
    /// The calls: a tool and its arguments on a line.
    pub calls: Vec<String>,
}

/// Every recipe in its order; one may open the files of those before it.
pub fn recipes() -> &'static [Recipe] {
    static RECIPES: OnceLock<Vec<Recipe>> = OnceLock::new();
    RECIPES.get_or_init(|| {
        let page = guide::chapter("agents").unwrap_or_default();
        let parts = page.split("\n### ").skip(1);
        parts.filter_map(read).collect()
    })
}

fn read(part: &str) -> Option<Recipe> {
    // The last one ends where the next chapter of the page begins.
    let part = part.split("\n## ").next()?;
    let (head, text) = part.split_once('\n')?;
    let title = head.trim_start_matches(|c: char| c.is_ascii_digit() || ". ".contains(c));
    let blocks = text.split("```jsonl").skip(1);
    let calls = blocks.filter_map(|b| b.split("```").next());
    let calls: Vec<String> = calls
        .flat_map(str::lines)
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect();
    (!calls.is_empty()).then(|| Recipe {
        key: slug(title),
        title: title.trim().to_owned(),
        text: text.trim().to_owned(),
        calls,
    })
}

pub fn recipe(key: &str) -> Option<&'static Recipe> {
    recipes().iter().find(|r| r.key == key)
}
