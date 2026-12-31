// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding items (docs/design/vault.md, "Search"): by words, state, author
//! and date. Every word must be found somewhere: in the name, the part number
//! or the kind of the item, or in one of the properties its newest iteration
//! was saved with (nomenclature, description, source, the user's own).

use crate::model::{Error, Item, State};
use crate::store::VaultStore;
use crate::vault::{object_key, Vault};
use serde_json::Value;

/// What to look for; everything given must fit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Words, case ignored; empty: every item.
    pub text: String,
    /// The state of the newest revision.
    pub state: Option<State>,
    /// Part of the name of the one who made the newest iteration.
    pub author: String,
    /// The newest iteration is of this day or later (`2026-03-01`; a year or
    /// a month alone do too); empty: any.
    pub from: String,
    /// The newest iteration is of this day or earlier; empty: any.
    pub to: String,
}

impl Query {
    /// The items of these words, whatever else.
    pub fn words(text: &str) -> Self {
        Query {
            text: text.to_owned(),
            ..Default::default()
        }
    }

    /// Does `date` (RFC 3339) lie in the days asked for? The dates are
    /// written so that their order as text is their order in time; a month
    /// as the end takes the whole month in.
    fn takes_date(&self, date: &str) -> bool {
        let (from, to) = (self.from.trim(), self.to.trim());
        let start = date.get(..to.len()).unwrap_or(date);
        date >= from && (to.is_empty() || start <= to)
    }

    fn takes(&self, item: &Item) -> bool {
        let Some(rev) = item.latest() else {
            return false;
        };
        if self.state.is_some_and(|s| s != rev.state) {
            return false;
        }
        let Some(it) = rev.iterations.last() else {
            return false;
        };
        let author = self.author.trim().to_lowercase();
        it.author.to_lowercase().contains(&author) && self.takes_date(&it.date)
    }
}

/// Adds the text of the properties in a document's `document` member.
fn property_words(document: &Value, out: &mut String) {
    let mut add = |v: &str| {
        out.push(' ');
        out.push_str(&v.to_lowercase());
    };
    for key in ["part_number", "description", "nomenclature", "definition"] {
        if let Some(v) = document.get(key).and_then(Value::as_str) {
            add(v);
        }
    }
    let Some(own) = document.get("properties").and_then(Value::as_object) else {
        return;
    };
    for (name, value) in own {
        if let Some(v) = value.as_str() {
            add(name);
            add(v);
        }
        // The user's own properties are a map in the map.
        for (name, value) in value.as_object().into_iter().flatten() {
            add(name);
            if let Some(v) = value.as_str() {
                add(v);
            }
        }
    }
}

impl<S: VaultStore> Vault<S> {
    /// The items `query` asks for, by name.
    pub fn search(&mut self, query: &Query) -> Result<Vec<Item>, Error> {
        let words: Vec<String> = query
            .text
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut out = Vec::new();
        for item in self.items()? {
            if query.takes(&item) && self.has_words(&item, &words)? {
                out.push(item);
            }
        }
        Ok(out)
    }

    fn has_words(&mut self, item: &Item, words: &[String]) -> Result<bool, Error> {
        let mut text = format!("{} {}", item.name, item.kind).to_lowercase();
        if let Some(p) = &item.part_number {
            text.push(' ');
            text.push_str(&p.to_lowercase());
        }
        if words.iter().all(|w| text.contains(w.as_str())) {
            return Ok(true);
        }
        // The properties are in the document itself, read only when the item
        // file does not answer.
        let newest = item.latest().and_then(|r| r.iterations.last());
        let Some(key) = newest.and_then(|i| object_key(&i.hash).ok()) else {
            return Ok(false);
        };
        let object = self.store.get(&key).map_err(Error::Store)?;
        let file: Option<Value> = object.and_then(|t| serde_json::from_str(&t).ok());
        if let Some(document) = file.as_ref().and_then(|f| f.get("document")) {
            property_words(document, &mut text);
        }
        Ok(words.iter().all(|w| text.contains(w.as_str())))
    }
}
