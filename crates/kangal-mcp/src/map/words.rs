// SPDX-License-Identifier: AGPL-3.0-or-later
//! From an aim in words ("will the bracket break") to the aims, commands and
//! studies that fit it.

use super::{aims, Aim};
use kangal_core::help;
use kangal_core::i18n::{tr, Lang};
use kangal_core::workbench::commands;

/// Words that say nothing of the aim.
const EMPTY: [&str; 60] = [
    "the",
    "and",
    "for",
    "with",
    "how",
    "can",
    "will",
    "want",
    "make",
    "this",
    "that",
    "from",
    "into",
    "what",
    "does",
    "have",
    "need",
    "please",
    "would",
    "should",
    "part",
    "its",
    "are",
    "you",
    "two",
    "three",
    "one",
    "some",
    "any",
    "anything",
    "something",
    "everything",
    "there",
    "they",
    "them",
    "these",
    "those",
    "each",
    "other",
    "another",
    "when",
    "where",
    "which",
    "who",
    "whether",
    "could",
    "must",
    "may",
    "has",
    "had",
    "was",
    "were",
    "been",
    "let",
    "like",
    "just",
    "also",
    "then",
    "than",
    "not",
];

fn split(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|w| w.len() > 1)
        .map(str::to_lowercase)
        .collect()
}

/// The words of a question that count. When none is left all of them do.
pub(super) fn asked(text: &str) -> Vec<String> {
    let all = split(text);
    let some: Vec<String> = all
        .iter()
        .filter(|w| w.chars().count() > 2 && !EMPTY.contains(&w.as_str()))
        .cloned()
        .collect();
    if some.is_empty() {
        all
    } else {
        some
    }
}

/// Words of many aims: beside others they count little.
const WEAK: [&str; 24] = [
    "check",
    "find",
    "see",
    "show",
    "test",
    "draw",
    "add",
    "use",
    "set",
    "put",
    "new",
    "create",
    "compute",
    "calculate",
    "design",
    "look",
    "change",
    "give",
    "run",
    "get",
    "open",
    "work",
    "start",
    "keep",
];

/// What the word is worth.
pub(super) fn weight(word: &str) -> usize {
    match WEAK.contains(&word) {
        true => 1,
        false => 4,
    }
}

/// "drawing" and "drawings", "optimise" and "optimisation", "nut" and "nuts"
/// are the same.
fn alike(a: &str, b: &str) -> bool {
    let many = |one: &str, more: &str| one.len() > 2 && more.strip_suffix('s') == Some(one);
    if many(a, b) || many(b, a) {
        return true;
    }
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (long, short) = (a.len().max(b.len()), a.len().min(b.len()));
    a == b || (short >= 4 && same + 1 >= short && same * 5 >= long * 3)
}

/// What the words of the question that stand in `text` are worth.
pub(super) fn count(asked: &[String], text: &str) -> usize {
    let there = split(text);
    let known = |w: &&String| there.iter().any(|t| alike(w, t));
    asked.iter().filter(known).map(|w| weight(w)).sum()
}

/// How well `a` fits the words.
fn aim_score(asked: &[String], a: &Aim) -> usize {
    3 * count(asked, &format!("{} {}", a.key.replace('_', " "), a.title))
        + 2 * count(asked, &a.words)
        + count(asked, &a.line)
}

/// The aims that fit, best first, at most four. A sentence may ask for two
/// things: a telling word that none of the best has brings the aim of its own.
pub(super) fn aims_for(text: &str) -> Vec<&'static Aim> {
    let asked = asked(text);
    let ranked = |words: &[String]| {
        let mut found: Vec<(usize, &'static Aim)> =
            aims().iter().map(|a| (aim_score(words, a), a)).collect();
        found.retain(|f| f.0 > 0);
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found
    };
    let found = ranked(&asked);
    let best = found.first().map_or(0, |f| f.0);
    let near = found.into_iter().filter(|f| f.0 * 3 >= best);
    let mut out: Vec<&Aim> = near.take(4).map(|f| f.1).collect();
    let mut own: Vec<&Aim> = Vec::new();
    for word in asked.iter().filter(|w| weight(w) > 1) {
        let word = std::slice::from_ref(word);
        let has = |a: &&Aim| aim_score(word, a) > 0;
        if out.iter().chain(&own).any(has) {
            continue;
        }
        own.extend(ranked(word).first().map(|f| f.1));
    }
    own.truncate(3);
    out.truncate(4 - own.len());
    out.extend(own);
    out
}

/// The words that stand in the name or summary of a command: of a sentence
/// the others say nothing about commands.
fn known(asked: Vec<String>) -> Vec<String> {
    let texts: Vec<[String; 2]> = commands().iter().map(|c| command_texts(c.id)).collect();
    known_in(asked, &texts)
}

/// The words that stand in one of `texts`.
pub(super) fn known_in(asked: Vec<String>, texts: &[[String; 2]]) -> Vec<String> {
    let has = |w: &String, t: &String| count(std::slice::from_ref(w), t) > 0;
    let is_known = |w: &String| texts.iter().flatten().any(|t| has(w, t));
    asked.into_iter().filter(is_known).collect()
}

/// The name of a command with its id, and its summary.
fn command_texts(id: &str) -> [String; 2] {
    let summary = help::entry(id).map_or("", |e| e.summary.en);
    let name = format!("{} {}", id.replace('_', " "), tr(Lang::En, id));
    [name, summary.to_owned()]
}

/// The commands that fit, best first, at most eight.
pub(super) fn commands_for(text: &str) -> Vec<&'static str> {
    let asked = known(asked(text));
    let mut found: Vec<(usize, &str)> = commands()
        .iter()
        .map(|c| {
            let [name, summary] = command_texts(c.id);
            (2 * count(&asked, &name) + count(&asked, &summary), c.id)
        })
        .collect();
    // Neither one word of the summary alone nor a weak one beside others.
    let all: usize = asked.iter().map(|w| weight(w)).sum();
    found.retain(|f| f.0 > all.min(4) && f.0 * 3 >= all);
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().take(8).map(|f| f.1).collect()
}
