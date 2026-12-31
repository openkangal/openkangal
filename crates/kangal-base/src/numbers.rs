// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a number is written in dialogs, trees and messages.

use std::borrow::Cow;

/// Decimals of an editable value in a dialog or settings window.
pub const FIELD_DECIMALS: usize = 3;
/// Decimals of a measured value (Measure results and other read-only rows).
pub const READING_DECIMALS: usize = 4;

/// `v` with at most `decimals` decimals and no trailing zeros ("10", "2.5");
/// a value that rounds to zero is "0". The one number format of the dialogs.
pub fn number_text(v: f64, decimals: usize) -> String {
    let v = if v.abs() < 0.5 * 10f64.powi(-(decimals as i32)) {
        0.0
    } else {
        v
    };
    let mut s = format!("{v:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

/// So many digits after the point nobody types: the number was computed.
const COMPUTED: usize = 10;
/// Digits left of one in a sentence.
const DIGITS: i32 = 6;

/// `text` with its computed numbers written as people read them:
/// `-84.29999999999998` becomes `-84.3`.
///
/// Decision: done with the whole sentence and not only where a number is put into
/// it. Several hundred sentences of the engines take numbers, more come with every
/// engine, and one that is forgotten shows the rounding of the computer to the
/// person. Numbers people type have fewer digits and stay as they are, and so do
/// lines with a formula in them.
pub fn readable(text: &str) -> Cow<'_, str> {
    if text.contains(['`', '*', '^', '\\']) {
        return Cow::Borrowed(text);
    }
    let digits = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
    let mut out = String::new();
    // Up to where `text` is in `out`.
    let mut done = 0;
    for (at, _) in text.match_indices('.') {
        let whole = text[..at].bytes().rev().take_while(u8::is_ascii_digit);
        let start = at - whole.count();
        let end = at + 1 + digits(&text[at + 1..]);
        // A letter or a point before it: a name, or a number with parts.
        let before = text[..start].chars().next_back();
        let is_part = before.is_some_and(|c| c.is_alphanumeric() || "._".contains(c));
        if start == at || end - at <= COMPUTED || is_part || text[end..].starts_with(['e', 'E']) {
            continue;
        }
        let Ok(v) = text[start..end].parse::<f64>() else {
            continue;
        };
        out += &text[done..start];
        out += &few_digits(v);
        done = end;
    }
    match done {
        0 => Cow::Borrowed(text),
        _ => Cow::Owned(out + &text[done..]),
    }
}

/// `v`, which is not negative, with [`DIGITS`] digits that count, and all before
/// the point.
fn few_digits(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let first = v.log10().floor() as i32;
    match DIGITS - 1 - first {
        // Smaller than a millionth: the zeros would have to be counted.
        n if n > 12 => format!("{v:.3e}"),
        n => number_text(v, n.max(0) as usize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computed_numbers_in_a_sentence_are_rounded() {
        for (text, want) in [
            (
                "Air at -84.29999999999998 °C: too cold",
                "Air at -84.3 °C: too cold",
            ),
            (
                "293.15000000000003 K, then 0.30000000000000004 s",
                "293.15 K, then 0.3 s",
            ),
            ("(1234567.891234567890)", "(1234568)"),
            ("0.000012345678901234 m", "0.0000123457 m"),
            ("0.000000000012345678901 m", "1.235e-11 m"),
            ("up to 99.99999999999999 %.", "up to 100 %."),
        ] {
            assert_eq!(readable(text), want);
        }
        // Typed ones, names, versions and formulas.
        for text in [
            "3.14159265 rad",
            "Pressure.1",
            "part1.23456789012345",
            "2 * 3.14159265358979",
            "1.2.12345678901234",
            "no number",
        ] {
            assert!(matches!(readable(text), Cow::Borrowed(_)), "{text}");
        }
    }

    #[test]
    fn numbers_have_no_trailing_zeros_and_no_negative_zero() {
        assert_eq!(number_text(10.0, FIELD_DECIMALS), "10");
        assert_eq!(number_text(2.5, FIELD_DECIMALS), "2.5");
        assert_eq!(number_text(0.0004, FIELD_DECIMALS), "0");
        assert_eq!(number_text(-0.0001, FIELD_DECIMALS), "0");
        assert_eq!(number_text(1.23456, FIELD_DECIMALS), "1.235");
        assert_eq!(number_text(100.0, 0), "100");
    }
}
