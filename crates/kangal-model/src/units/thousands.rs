// SPDX-License-Identifier: AGPL-3.0-or-later
//! Typed numbers with signs between the thousands (docs/design/
//! parameters.md §6, "Two ways to read a number"). `1,234,567` and
//! `1.234,5` can only be meant one way. `1,234` can be meant as 1.234 or
//! as 1234: the decimal sign of the settings decides, and
//! [`Style::two_ways`] tells what to say about it.

use super::Style;
use crate::i18n::{tr, Lang};
use std::borrow::Cow;

/// A number that can be read in two ways: how it was typed and read, and how
/// the other is written so that it can only mean that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwoWays {
    pub typed: String,
    pub read: String,
    pub other: String,
}

impl TwoWays {
    /// What to say about it, in words.
    pub fn text(&self, lang: Lang) -> String {
        let of_thousands = !self.read.contains('.');
        let key = match of_thousands {
            true => "note_typed_thousands",
            false => "note_typed_decimals",
        };
        [&self.typed, &self.read, &self.other]
            .into_iter()
            .fold(tr(lang, key).to_owned(), |t, part| {
                t.replacen("{}", part, 1)
            })
    }
}

/// A number in a text: where it begins and ends, and what it is without
/// signs between the thousands.
struct Found {
    at: usize,
    end: usize,
    plain: String,
    other: Option<String>,
}

impl Style {
    /// `text` with its numbers as the formula language writes them: no signs
    /// between thousands, a point before the decimals. The commas between
    /// the arguments of a function stay.
    pub fn plain_numbers(self, text: &str) -> Cow<'_, str> {
        let found = self.numbers(text);
        if found.iter().all(|f| text[f.at..f.end] == f.plain) {
            return Cow::Borrowed(text);
        }
        let (mut out, mut from) = (String::new(), 0);
        for f in found {
            out += &text[from..f.at];
            out += &f.plain;
            from = f.end;
        }
        Cow::Owned(out + &text[from..])
    }

    /// What was typed where only a number is asked for. One number comes with a
    /// point before its decimals, for readers that know no other sign; the
    /// numbers of a longer text (`210 GPa`, `+0,1 -0,2`) as
    /// [`Style::plain_numbers`] has them.
    pub fn plain_number(self, text: &str) -> Cow<'_, str> {
        let plain = self.plain_numbers(text);
        if !plain.contains(',') {
            return plain;
        }
        let pointed = plain.trim().replace(',', ".");
        match pointed.parse::<f64>() {
            Ok(_) => Cow::Owned(pointed),
            Err(_) => plain,
        }
    }

    /// The first number of `text` that can be read in two ways.
    pub fn two_ways(self, text: &str) -> Option<TwoWays> {
        let found = self.numbers(text).into_iter();
        let mut twofold = found.filter_map(|f| {
            Some(TwoWays {
                typed: text[f.at..f.end].to_owned(),
                other: f.other?,
                read: f.plain,
            })
        });
        twofold.next()
    }

    /// The numbers with a comma or two signs, from left to right.
    fn numbers(self, text: &str) -> Vec<Found> {
        let mut out = Vec::new();
        // The open brackets: whether each holds the arguments of a function.
        let mut calls: Vec<bool> = Vec::new();
        let mut before = ' ';
        let mut word = ' ';
        let mut i = 0;
        while let Some(c) = text[i..].chars().next() {
            let of_name = before.is_alphanumeric() || matches!(before, '_' | '.' | '\\' | ',');
            let mut next = i + c.len_utf8();
            match c {
                '`' | '{' => {
                    let close = if c == '{' { '}' } else { c };
                    next = text[next..]
                        .find(close)
                        .map_or(text.len(), |n| next + n + close.len_utf8());
                }
                '(' => calls.push(word.is_alphanumeric() || word == '_'),
                ')' => {
                    calls.pop();
                }
                '0'..='9' if !of_name => {
                    let run = text[i..].find(|c: char| !(c.is_ascii_digit() || ".,".contains(c)));
                    let run = &text[i..run.map_or(text.len(), |n| i + n)];
                    let run = run.trim_end_matches([',', '.']);
                    next = i + run.len();
                    let power = text[next..].starts_with(['e', 'E']);
                    if !calls.contains(&true) && !power {
                        if let Some((plain, other)) = self.read(run) {
                            out.push(Found {
                                at: i,
                                end: next,
                                plain,
                                other,
                            });
                        }
                    }
                }
                _ => {}
            }
            before = text[..next].chars().next_back().unwrap_or(' ');
            if !before.is_whitespace() {
                word = before;
            }
            i = next;
        }
        out
    }

    /// `run`, digits with signs in them, as a plain number, and what else it
    /// could be; `None`: the formula language reads it as it is, or not at
    /// all.
    fn read(self, run: &str) -> Option<(String, Option<String>)> {
        let last = run.rfind([',', '.'])?;
        let sign = run[last..].chars().next()?;
        let between = if sign == ',' { '.' } else { ',' };
        let without = |sign: char| run.replace(sign, "");
        if grouped(run, sign) {
            if run.matches(sign).count() > 1 {
                return Some((without(sign), None));
            }
            let (as_decimal, as_thousands) = (run.replace(',', "."), without(sign));
            return match (sign, self.has_comma()) {
                (',', false) => Some((as_thousands, Some(as_decimal))),
                // A point is always a decimal one: formulas are shown with it.
                (_, true) => Some((as_decimal, Some(as_thousands))),
                _ => None,
            };
        }
        // Thousands, then the decimals after the other sign.
        let (whole, decimals) = (&run[..last], &run[last + 1..]);
        (grouped(whole, between)).then(|| (whole.replace(between, "") + "." + decimals, None))
    }
}

/// One to three digits, not a zero first, then groups of three after `sign`.
fn grouped(text: &str, sign: char) -> bool {
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let mut parts = text.split(sign);
    let first = parts.next().unwrap_or("");
    let head = (1..=3).contains(&first.len()) && digits(first) && !first.starts_with('0');
    let mut groups = 0;
    head && parts.all(|p| {
        groups += 1;
        p.len() == 3 && digits(p)
    }) && groups > 0
}

#[cfg(test)]
mod tests {
    use super::super::{NumberFormat, Quantity};
    use crate::params::ParamKind;

    fn format(comma: bool) -> NumberFormat {
        let mut f = NumberFormat::default();
        f.style.comma = comma;
        f
    }

    fn length(comma: bool, text: &str) -> f64 {
        format(comma).parse(ParamKind::Length, text).unwrap()
    }

    #[test]
    fn the_decimal_sign_of_the_settings_decides_what_1_234_is() {
        assert_eq!(length(false, "1,234"), 1234.0);
        assert_eq!(length(true, "1,234"), 1.234);
        let pressure = format(false).parse_quantity(Quantity::Pressure, "1,234 MPa");
        assert_eq!(pressure, Ok(1234.0));
        let said = format(false).style.two_ways("2 * 1,234 mm").unwrap();
        let texts = [&*said.typed, &*said.read, &*said.other];
        assert_eq!(texts, ["1,234", "1234", "1.234"]);
        let said = format(true).style.two_ways("1,234").unwrap();
        assert_eq!((&*said.read, &*said.other), ("1.234", "1234"));
        // A point is a decimal one in every setting, but may have been meant
        // otherwise where the comma is.
        assert_eq!(length(true, "1.234"), 1.234);
        assert!(format(true).style.two_ways("1.234").is_some());
        assert_eq!(format(false).style.two_ways("1.234"), None);
    }

    #[test]
    fn a_number_with_one_meaning_is_read_in_it_without_a_word() {
        for comma in [false, true] {
            for (text, value) in [
                ("12,5", 12.5),
                ("0,125", 0.125),
                ("1234,567", 1234.567),
                ("1,2345", 1.2345),
                ("1,234,567", 1_234_567.0),
                ("1.234.567", 1_234_567.0),
                ("1,234.5", 1234.5),
                ("1.234,5 mm", 1234.5),
                ("1,234e2", 123.4),
                ("max(1,234)", 234.0),
                ("2 * (1,5 + 1)", 5.0),
            ] {
                assert_eq!(length(comma, text), value, "{text}");
                assert_eq!(format(comma).style.two_ways(text), None, "{text}");
            }
        }
    }

    #[test]
    fn one_number_is_handed_on_with_a_point() {
        for (comma, text, plain) in [
            (true, "1,234", "1.234"),
            (false, "1,234", "1234"),
            (true, "1.234,5", "1234.5"),
            (false, "1.234,5", "1234.5"),
            (false, "-12,5", "-12.5"),
            (true, "1.234", "1.234"),
            (false, "1,234 MPa", "1234 MPa"),
            (true, "+0,1 -0,2", "+0,1 -0,2"),
            (true, "", ""),
        ] {
            assert_eq!(format(comma).style.plain_number(text), plain, "{text}");
        }
    }

    #[test]
    fn names_and_everything_else_stay() {
        let style = format(false).style;
        for text in ["`Bolt 1,234`", "{u:1}", "Pad.1,234", "1,2,3", "ş,234", ""] {
            assert_eq!(style.plain_numbers(text), text);
        }
        assert_eq!(style.plain_numbers("Width + 1,250"), "Width + 1250");
        // What is written is read back.
        for comma in [false, true] {
            let f = format(comma);
            for v in [1.234, 1234.0, 1234.567, 0.125] {
                assert_eq!(length(comma, &f.text(Quantity::Length, v)), v);
            }
        }
    }
}
