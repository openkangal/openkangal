// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of the formula language (docs/design/parameters.md §3): a text
//! cut into numbers, names, stored references and signs.
//!
//! A comma between two digits is a decimal comma, as many keyboards write
//! it, unless it separates the arguments of a function: `1,5 + 2`, but
//! `max(1, 5)` and `max(1,5)`. Arguments may be separated by `;` instead;
//! then their commas are decimal too: `max(1,5; 2)`.

use super::expr::FormulaError;
use super::ParamRef;
use crate::doc::FeatureId;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tok {
    Num(f64),
    /// A name; `true` when it was written in backquotes.
    Name(String, bool),
    /// A reference in the stored form.
    Stored(ParamRef),
    /// A text in quotes.
    Text(String),
    /// A sign; the comparisons of two signs as one: `\u{2264}`, `\u{2265}`,
    /// `\u{2260}`, and `=` for `==`.
    Sym(char),
}

/// A token, where it starts and where it ends (in characters).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub at: usize,
    pub end: usize,
    pub tok: Tok,
}

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')
}

/// `text` with every decimal comma as a point and every `;` that separates
/// arguments as a comma. As long as `text`, so places in it stay.
fn separators(text: &str) -> Vec<char> {
    let mut out: Vec<char> = text.chars().collect();
    // The open brackets: where each begins, and whether it holds the
    // arguments of a function.
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut commas: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < out.len() {
        match out[i] {
            quote @ ('`' | '{') => {
                let close = if quote == '{' { '}' } else { quote };
                while i + 1 < out.len() && out[i + 1] != close {
                    i += 1;
                }
                i += 1;
            }
            '"' | '\u{201c}' if !after_number(&out[..i]) => {
                while i + 1 < out.len() && !matches!(out[i + 1], '"' | '\u{201d}') {
                    i += 1;
                }
                i += 1;
            }
            '(' => {
                let before = out[..i].iter().rev().find(|c| !c.is_whitespace());
                open.push((i, before.is_some_and(|c| is_name_char(*c))));
            }
            ')' => {
                open.pop();
            }
            ';' => {
                if let Some((start, true)) = open.last().copied() {
                    out[i] = ',';
                    // The commas of this call so far were decimal ones.
                    for &(at, call) in &commas {
                        if call == start && decimal(&out, at) {
                            out[at] = '.';
                        }
                    }
                    commas.retain(|c| c.1 != start);
                    if let Some(last) = open.last_mut() {
                        last.1 = false;
                    }
                }
            }
            ',' => match open.last() {
                Some(&(start, true)) => commas.push((i, start)),
                _ if decimal(&out, i) => out[i] = '.',
                _ => {}
            },
            _ => {}
        }
        i += 1;
    }
    out
}

/// Does `before` end in a number, so that `"` is the sign of an inch and
/// begins no text?
pub(super) fn after_number(before: &[char]) -> bool {
    let last = before.iter().rev().find(|c| !c.is_whitespace());
    last.is_some_and(|c| c.is_ascii_digit() || *c == '.')
}

/// The text that begins with the quote at `i`, and where it ends; a quote
/// inside is written twice.
fn quoted(chars: &[char], i: usize) -> Result<(String, usize), FormulaError> {
    let mut out = String::new();
    let mut at = i + 1;
    loop {
        match chars.get(at) {
            None => return Err(FormulaError::UnexpectedEnd),
            Some('"') if chars.get(at + 1) == Some(&'"') => {
                out.push('"');
                at += 2;
            }
            Some('"' | '\u{201d}') => return Ok((out, at + 1)),
            Some(c) => {
                out.push(*c);
                at += 1;
            }
        }
    }
}

/// The comparison at `i` as one sign, and how many characters it has.
fn comparison(chars: &[char], i: usize) -> Option<(char, usize)> {
    Some(match (chars[i], chars.get(i + 1)) {
        ('<', Some('=')) => ('\u{2264}', 2),
        ('<', Some('>')) | ('!', Some('=')) => ('\u{2260}', 2),
        ('>', Some('=')) => ('\u{2265}', 2),
        ('=', Some('=')) => ('=', 2),
        (c @ ('=' | '<' | '>' | '\u{2264}' | '\u{2265}' | '\u{2260}'), _) => (c, 1),
        _ => return None,
    })
}

/// Has the comma at `at` a digit right after it, and none but a digit (or
/// nothing of a number) right before it?
fn decimal(chars: &[char], at: usize) -> bool {
    chars.get(at + 1).is_some_and(char::is_ascii_digit)
}

pub(super) fn lex(text: &str) -> Result<Vec<Word>, FormulaError> {
    let chars = separators(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let at = i;
        let tok = if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            i = number_end(&chars, i);
            let s: String = chars[at..i].iter().collect();
            let v: f64 = s
                .parse()
                .map_err(|_| FormulaError::UnexpectedChar { at, c })?;
            Tok::Num(v)
        } else if is_name_start(c) {
            while i < chars.len() && is_name_char(chars[i]) {
                i += 1;
            }
            // A name never ends in a dot or a backslash.
            while i > at + 1 && matches!(chars[i - 1], '.' | '\\') {
                i -= 1;
            }
            Tok::Name(chars[at..i].iter().collect(), false)
        } else if c == '`' {
            let (name, end) = up_to(&chars, i, '`')?;
            i = end;
            Tok::Name(name, true)
        } else if c == '{' {
            let (inner, end) = up_to(&chars, i, '}')?;
            i = end;
            Tok::Stored(parse_stored(&inner).ok_or(FormulaError::Stored(inner))?)
        } else if matches!(c, '"' | '\u{201c}') && !after_number(&chars[..i]) {
            let (text, end) = quoted(&chars, i)?;
            i = end;
            Tok::Text(text)
        } else if let Some((sign, length)) = comparison(&chars, i) {
            i += length;
            Tok::Sym(sign)
        } else {
            i += 1;
            Tok::Sym(match c {
                '\u{b7}' | '\u{d7}' => '*',
                '\u{2032}' | '\u{2019}' => '\'',
                '\u{2033}' | '\u{201d}' => '"',
                '\u{2212}' => '-',
                '\u{b0}' | '\'' | '"' => c,
                c if "+-*/^(),".contains(c) => c,
                c => return Err(FormulaError::UnexpectedChar { at, c }),
            })
        };
        out.push(Word { at, end: i, tok });
    }
    Ok(out)
}

/// Where the number that starts at `i` ends.
fn number_end(chars: &[char], mut i: usize) -> usize {
    let digits = |mut i: usize| {
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    i = digits(i);
    if chars.get(i) == Some(&'.') {
        i = digits(i + 1);
    }
    if matches!(chars.get(i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(chars.get(j), Some('+' | '-')) {
            j += 1;
        }
        if chars.get(j).is_some_and(char::is_ascii_digit) {
            i = digits(j);
        }
    }
    i
}

/// The text between the sign at `i` and the next `close`, and where it ends.
fn up_to(chars: &[char], i: usize, close: char) -> Result<(String, usize), FormulaError> {
    let n = chars[i + 1..]
        .iter()
        .position(|&d| d == close)
        .ok_or(FormulaError::UnexpectedEnd)?;
    Ok((chars[i + 1..i + 1 + n].iter().collect(), i + n + 2))
}

/// The inside of a stored reference: `u:3` or `f:12:FirstLimit\Length`.
fn parse_stored(inner: &str) -> Option<ParamRef> {
    let (kind, rest) = inner.split_once(':')?;
    match kind {
        "u" => Some(ParamRef::User(super::ParamId(rest.parse().ok()?))),
        "f" => {
            let (id, path) = rest.split_once(':')?;
            Some(ParamRef::Feature {
                feature: FeatureId(id.parse().ok()?),
                path: path.to_owned(),
            })
        }
        _ => None,
    }
}
