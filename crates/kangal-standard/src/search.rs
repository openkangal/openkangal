// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding a part by what a user types: "M8x30 hex", "socket m6 20 12.9",
//! "6204".

use crate::catalogue;
use crate::family::{Choice, Family};

/// The parts that match every word of `text`, in the order of the
/// catalogue; none for an empty text.
pub fn find(text: &str) -> Vec<Choice> {
    let words: Vec<String> = text
        .split([' ', ',', ';'])
        .filter(|w| !w.is_empty() && *w != "x")
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let all = catalogue::all().iter();
    all.filter_map(|f| matched(*f, &words)).collect()
}

fn matched(family: &dyn Family, words: &[String]) -> Option<Choice> {
    let mut choice = Choice::new(family.about().id, "");
    let rest: Vec<&String> = words
        .iter()
        .filter(|w| !take_size(family, &mut choice, w))
        .collect();
    let taken = rest.into_iter().all(|w| {
        take_length(family, &mut choice, w)
            || take_class(family, &mut choice, w)
            || named(family, w)
    });
    taken.then_some(choice)
}

/// Does `word` name a size, perhaps with a length ("m8x30")?
fn take_size(family: &dyn Family, choice: &mut Choice, word: &str) -> bool {
    if !choice.size.is_empty() {
        return false;
    }
    let sizes = family.sizes();
    if let Some(size) = sizes.iter().find(|s| s.to_lowercase() == word) {
        choice.size = (*size).to_owned();
        return true;
    }
    let with_length = sizes.iter().find_map(|size| {
        let rest = word.strip_prefix(&size.to_lowercase())?.strip_prefix('x')?;
        let length = rest.parse().ok()?;
        fits(family, size, length).then_some((*size, length))
    });
    if let Some((size, length)) = with_length {
        choice.size = size.to_owned();
        choice.length = Some(length);
    }
    with_length.is_some()
}

fn fits(family: &dyn Family, size: &str, length: f64) -> bool {
    if size.is_empty() && !family.sizes().is_empty() {
        return false;
    }
    let lengths = family.lengths(&Choice::new(family.about().id, size));
    lengths.is_some_and(|l| (l.least..=l.most).contains(&length))
}

fn take_length(family: &dyn Family, choice: &mut Choice, word: &str) -> bool {
    let Ok(length) = word.trim_end_matches("mm").parse() else {
        return false;
    };
    let free = choice.length.is_none() && fits(family, &choice.size, length);
    if free {
        choice.length = Some(length);
    }
    free
}

fn take_class(family: &dyn Family, choice: &mut Choice, word: &str) -> bool {
    let found = family.classes().iter().find(|c| c.to_lowercase() == word);
    if let Some(class) = found {
        choice.class = Some((*class).to_owned());
    }
    found.is_some()
}

/// Is `word` the start of a word of the family's names? "stand-off" is one
/// word and two.
fn named(family: &dyn Family, word: &str) -> bool {
    let about = family.about();
    let own = [about.name, about.standard, about.group.name()];
    own.iter()
        .chain(about.words)
        .flat_map(|w| w.split([' ', '-']).chain(w.split(' ')))
        .any(|w| w.to_lowercase().starts_with(word))
}
