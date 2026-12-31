// SPDX-License-Identifier: AGPL-3.0-or-later
//! The short name of a standard part, for a row of a list and the name of
//! an instance (docs/design/product-tree.md section 3): size, length and
//! standard, `M3x10 ISO 4762`, where the designation has the kind and the
//! class too.

use crate::catalogue::{complete, family};
use crate::family::Choice;

/// `None` for a kind this build does not know.
pub fn short_name(choice: &Choice) -> Option<String> {
    let kind = family(&choice.family)?;
    let about = kind.about();
    // What cannot be made any more is still called what it was chosen as.
    let full = complete(choice).map_or_else(|_| choice.clone(), |(_, full)| full);
    let mut words = Vec::new();
    match full.length {
        Some(length) if full.size.is_empty() => words.push(format!("{length} mm")),
        Some(length) => words.push(format!("{}x{length}", full.size)),
        None if full.size.is_empty() => {}
        None => words.push(full.size),
    }
    let kind_of = match about.standard {
        "" => about.name,
        standard => standard,
    };
    words.push(kind_of.to_owned());
    // Only a class that is not the usual one: it must not be mistaken.
    let usual = kind.classes().first();
    words.extend(full.class.filter(|c| Some(&c.as_str()) != usual));
    Some(words.join(" "))
}

/// Is `part_number` the designation of the part, and not a number of the
/// user's own? Every designation starts with the name of its kind.
pub fn is_designation(part_number: &str, choice: &Choice) -> bool {
    let kind = family(&choice.family);
    kind.is_some_and(|k| part_number.starts_with(k.about().name))
}
