// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names in their Rust and readable forms, numbers as Rust text.

use crate::edit::Result;

pub(super) fn is_snake(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub(super) const KEYWORDS: &[&str] = &[
    "as", "box", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "async", "await", "try", "gen",
];

pub(super) fn field_name(f: &str) -> Result<String> {
    if !is_snake(f) || KEYWORDS.contains(&f) || f == "note" || f == "state" {
        return Err(format!(
            "`{f}` cannot be a field: use a snake_case name that is no Rust keyword, `note` or `state`"
        ));
    }
    Ok(f.to_owned())
}

/// `snake_case` as `CamelCase`.
pub(super) fn camel(s: &str) -> String {
    s.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// `snake_case` as words with a capital: `Neutral element`.
pub(super) fn label(s: &str) -> String {
    let words = s.replace('_', " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}

/// The largest number written after `prefix` anywhere in `text`.
pub(super) fn max_after(text: &str, prefix: &str) -> Option<u64> {
    text.match_indices(prefix)
        .filter_map(|(at, _)| {
            let rest = &text[at + prefix.len()..];
            let len = rest.chars().take_while(char::is_ascii_digit).count();
            rest[..len].parse().ok()
        })
        .max()
}

pub(super) fn rust_f64(v: f64) -> String {
    let t = format!("{v:?}");
    if t.contains('.') || t.contains('e') {
        t
    } else {
        format!("{t}.0")
    }
}

pub(super) fn const_name(field: &str) -> String {
    field.to_uppercase()
}
