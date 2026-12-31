// SPDX-License-Identifier: AGPL-3.0-or-later
//! The text cut into words, numbers and signs, each with its line.

use crate::EquationError;

#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    Name(String),
    Number(f64),
    Text(String),
    Sign(&'static str),
    End,
}

/// A text longer than this is no model a person wrote.
const LONGEST: usize = 1_000_000;
/// Names are put behind each other for parts in parts.
const LONGEST_NAME: usize = 1000;

/// Two signs before one, so that `<=` is not read as `<`.
const SIGNS: [&str; 28] = [
    ".*", "./", ".+", ".-", ".^", "<=", ">=", "<>", "==", ":=", "(", ")", "[", "]", "{", "}", ",",
    ";", ":", ".", "=", "<", ">", "+", "-", "*", "/", "^",
];

pub fn words(text: &str) -> Result<Vec<(Word, usize)>, EquationError> {
    if text.len() > LONGEST {
        return EquationError::model("the text of the model is longer than a million signs");
    }
    let mut out = Vec::new();
    let mut line = 1;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '\n' {
            line += 1;
        }
        if c.is_whitespace() || c == '\u{feff}' {
            rest = &rest[c.len_utf8()..];
        } else if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if rest.starts_with("/*") {
            let Some(end) = rest.find("*/") else {
                return EquationError::text(line, "a remark that begins with /* has no end");
            };
            line += rest[..end].matches('\n').count();
            rest = &rest[end + 2..];
        } else if c == '"' {
            let (own, after) = quoted(&rest[1..], line)?;
            out.push((Word::Text(own), line));
            line += rest[..rest.len() - after.len()].matches('\n').count();
            rest = after;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let is_in = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let end = rest.find(|c| !is_in(c)).unwrap_or(rest.len());
            if end > LONGEST_NAME {
                return EquationError::text(line, "a name is longer than a thousand signs");
            }
            out.push((Word::Name(rest[..end].to_owned()), line));
            rest = &rest[end..];
        } else if c.is_ascii_digit() || (c == '.' && second_is_digit(rest)) {
            let end = number_end(rest);
            let Some(v) = rest[..end].parse().ok().filter(|v: &f64| v.is_finite()) else {
                return EquationError::text(line, format!("{} is no number", &rest[..end]));
            };
            out.push((Word::Number(v), line));
            rest = &rest[end..];
        } else {
            let Some(sign) = SIGNS.iter().find(|s| rest.starts_with(**s)) else {
                return EquationError::text(line, format!("the sign {c} has no meaning here"));
            };
            out.push((Word::Sign(*sign), line));
            rest = &rest[sign.len()..];
        }
    }
    out.push((Word::End, line));
    Ok(out)
}

fn second_is_digit(text: &str) -> bool {
    text.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
}

fn quoted(text: &str, line: usize) -> Result<(String, &str), EquationError> {
    let mut out = String::new();
    let mut signs = text.char_indices();
    while let Some((at, c)) = signs.next() {
        match c {
            '"' => return Ok((out, &text[at + 1..])),
            '\\' => out.extend(signs.next().map(|s| s.1)),
            c => out.push(c),
        }
    }
    EquationError::text(line, "a text in quotation marks has no end")
}

fn number_end(text: &str) -> usize {
    let b = text.as_bytes();
    let digits = |mut at: usize| {
        while b.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let mut at = digits(0);
    // `1.*x` is one times x.
    let is_sign = matches!(b.get(at + 1), Some(b'*' | b'/' | b'+' | b'-' | b'^'));
    if b.get(at) == Some(&b'.') && !is_sign {
        at = digits(at + 1);
    }
    if matches!(b.get(at), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(at + 1), Some(b'+' | b'-')));
        let end = digits(at + 1 + sign);
        if end > at + 1 + sign {
            at = end;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_into_its_words() {
        let all = words("der(x) = -2.5e-1*x; // way\n/* a\nb */ y <= .5 \"a \\\" b\"").unwrap();
        let own: Vec<&Word> = all.iter().map(|w| &w.0).collect();
        assert_eq!(own.len(), 15);
        assert_eq!(own[6], &Word::Number(0.25));
        assert_eq!(own[11], &Word::Sign("<="));
        assert_eq!(own[13], &Word::Text("a \" b".into()));
        assert_eq!(all[10].1, 3);
        assert!(words("x = 3 ?").is_err() && words("\"x").is_err());
    }
}
