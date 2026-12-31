// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of the parts of a product (docs/design/component-state.md
//! "Numbers"): the same for every instance of one reference, held for good
//! once given, and read by the product, its lists and its drawings alike.

use crate::component_state;
use crate::product::{Component, ComponentId, Product, Source};

/// How Generate Numbering numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbering {
    /// `A`, `B`, ... instead of `1`, `2`, ...
    pub letters: bool,
    /// A reference already numbered keeps its number, and the new ones
    /// follow the highest ever given.
    pub keep: bool,
    /// The first number given, from 1.
    pub first: u64,
    /// From one number to the next, from 1.
    pub step: u64,
    /// Written before every number.
    pub prefix: String,
}

impl Default for Numbering {
    fn default() -> Numbering {
        Numbering {
            letters: false,
            keep: true,
            first: 1,
            step: 1,
            prefix: String::new(),
        }
    }
}

impl Numbering {
    /// The number after the highest one, `last`: the next step from the first.
    fn after(&self, last: Option<u64>) -> u64 {
        let (first, step) = (self.first.max(1), self.step.max(1));
        match last {
            Some(n) if n >= first => first + ((n - first) / step + 1) * step,
            _ => first,
        }
    }
}

/// What tells the parts of one row of a list from those of another: the
/// document, or the name of a component of the product's own.
pub fn reference_key(c: &Component) -> String {
    match &c.source {
        Source::Document(id) => c
            .shown_id()
            .map_or_else(|| id.clone(), |id| id.into_owned()),
        Source::Component { name, .. } => format!("#{name}"),
    }
}

impl Product {
    /// What a number of `c` below `parent` is held under
    /// (`Product::numbers`).
    fn number_key(parent: Option<ComponentId>, reference: &str) -> String {
        match parent {
            Some(p) => format!("{p}/{reference}"),
            None => reference.to_owned(),
        }
    }

    /// The number the reference `key` ([`reference_key`]) has in the lists of
    /// `parent`.
    pub fn number_of(&self, parent: Option<ComponentId>, key: &str) -> Option<&str> {
        let held = self.numbers.get(&Self::number_key(parent, key));
        held.map(String::as_str).or_else(|| {
            // One numbered before numbers were held.
            let list = component_state::listed(self.children(parent)?);
            let same = list.into_iter().filter(|c| reference_key(c) == key);
            same.filter_map(|c| c.number.as_deref()).next()
        })
    }

    /// The number held for `c` below `parent`.
    pub(crate) fn held_number(&self, parent: Option<ComponentId>, c: &Component) -> Option<&str> {
        let key = Self::number_key(parent, &reference_key(c));
        self.numbers.get(&key).map(String::as_str)
    }

    /// Generate Numbering: numbers the components listed below `parent` as
    /// `how` says, the same number for every instance of one reference, in
    /// tree order. A number once given goes to no other reference, though its
    /// part is gone, unless the numbers are replaced. Returns how many
    /// components got a new number.
    pub fn generate_numbers(&mut self, parent: Option<ComponentId>, how: &Numbering) -> usize {
        let Some(list) = self.children(parent) else {
            return 0;
        };
        let refs: Vec<(ComponentId, String, Option<String>)> = component_state::listed(list)
            .into_iter()
            .map(|c| (c.id, reference_key(c), c.number.clone()))
            .collect();
        let scope = Self::number_key(parent, "");
        let mine = |key: &String| match parent {
            Some(_) => key.starts_with(&scope),
            // Those of a sub-product have its id before a slash.
            None => !key
                .split_once('/')
                .is_some_and(|(id, _)| id.parse::<ComponentId>().is_ok()),
        };
        if how.keep {
            for (_, r, n) in &refs {
                if let Some(n) = n {
                    let key = Self::number_key(parent, r);
                    self.numbers.entry(key).or_insert_with(|| n.clone());
                }
            }
        } else {
            self.numbers.retain(|key, _| !mine(key));
        }
        let value = |n: &String| {
            let own = n.strip_prefix(how.prefix.as_str()).unwrap_or(n);
            number_value(own)
        };
        let held = self.numbers.iter().filter(|(key, _)| mine(key));
        let mut highest = held.filter_map(|(_, n)| value(n)).max();
        let mut changed = 0;
        for (id, r, old) in refs {
            let key = Self::number_key(parent, &r);
            let n = self.numbers.entry(key).or_insert_with(|| {
                let next = how.after(highest);
                highest = Some(next);
                format!("{}{}", how.prefix, number_text(next, how.letters))
            });
            let n = n.clone();
            if old.as_deref() != Some(n.as_str()) {
                if let Some(c) = self.component_mut(id) {
                    c.number = Some(n);
                    changed += 1;
                }
            }
        }
        changed
    }
}

/// The text of number `n` (from 1): `n`, or letters `A` ... `Z`, `AA` ...
pub fn number_text(n: u64, letters: bool) -> String {
    if !letters {
        return n.to_string();
    }
    let mut n = n.max(1);
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The value of a number's text (`12`, `AB`), if it is one.
pub fn number_value(text: &str) -> Option<u64> {
    if let Ok(n) = text.parse::<u64>() {
        return Some(n);
    }
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_uppercase()) || text.len() > 12 {
        return None;
    }
    Some(
        text.bytes()
            .fold(0u64, |v, b| v * 26 + u64::from(b - b'A') + 1),
    )
}
