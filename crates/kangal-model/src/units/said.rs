// SPDX-License-Identifier: AGPL-3.0-or-later
//! Written sentences with the decimal sign of the person (docs/design/
//! parameters.md §6, "Sentences").

use super::Style;
use kangal_base::numbers::readable;
use std::borrow::Cow;

/// Words before a number that is a name: a version, a class, a standard.
const NAMING: &[&str] = &[
    "v", "ver", "version", "rev", "revision", "release", "edition", "class", "grade", "iso", "en",
    "din", "astm", "aisi", "asme", "sae", "vdi", "nr", "no", "section", "sec", "chapter", "clause",
    "table", "figure", "fig", "equation", "eq",
];

/// Property classes of bolts and nuts.
const CLASSES: &[&str] = &[
    "3.6", "4.6", "4.8", "5.6", "5.8", "6.8", "8.8", "9.8", "10.9", "12.9",
];

/// Units that make the number before them a quantity. Those that are words
/// or letters of other meanings too (in, a, t, h) are left out.
const UNITS: &[&str] = &[
    "%", "\u{2030}", "\u{b0}", "\u{b0}C", "\u{b0}F", "deg", "rad", "nm", "\u{b5}m", "\u{3bc}m",
    "um", "mm", "cm", "dm", "m", "km", "thou", "ft", "mg", "g", "kg", "lb", "oz", "N", "kN", "MN",
    "kgf", "lbf", "kip", "Pa", "kPa", "MPa", "GPa", "bar", "psi", "ksi", "mJ", "J", "kJ", "MJ",
    "mW", "W", "kW", "MW", "Hz", "kHz", "MHz", "GHz", "K", "\u{b5}s", "ms", "s", "min", "rpm",
    "mV", "V", "kV", "mA", "kA", "mT", "\u{3a9}", "dB", "ml", "l", "L", "lm", "lx", "cd",
];

impl Style {
    /// One number written with a point, with the sign of the person. Only for
    /// a text that can be nothing but a number (an axis, a scale); a sentence
    /// goes through [`Style::said`].
    pub fn figure(self, number: &str) -> String {
        self.signed(number.to_owned())
    }

    /// A sentence as the person reads it: its computed numbers with the digits
    /// that say something ([`readable`]), and its decimal points as commas where
    /// that is the sign chosen.
    ///
    /// Decision: sentences (notes, results, remarks) are stored with a point
    /// and turned only here, at the moment they are shown. What is stored is
    /// then the same on every computer, and the sign can be changed at any
    /// time without computing anything again.
    ///
    /// Decision: a point is turned only where it is surely that of a number,
    /// since a wrong comma changes a name, while a point left over is still
    /// read rightly. Left alone are therefore
    /// - names and what is numbered like them (`Pressure.1`, `AlSi7Mg0.6`),
    ///   file names, and lines with a formula in them;
    /// - versions and standards (`Version 1.2`, `ISO 1.2`);
    /// - classes of bolts (`8.8`) and material numbers (`1.4301`), which look
    ///   like numbers, unless a unit or a sign such as `=` tells otherwise;
    /// - a number after a word with a capital and without a unit
    ///   (`Plate 2.5`), which may be somebody's name for a part.
    pub fn said(self, text: &str) -> Cow<'_, str> {
        match readable(text) {
            Cow::Borrowed(text) => self.turned(text),
            Cow::Owned(text) => Cow::Owned(self.turned(&text).into_owned()),
        }
    }

    fn turned(self, text: &str) -> Cow<'_, str> {
        if !self.has_comma() || !text.contains('.') {
            return Cow::Borrowed(text);
        }
        let lines: Vec<Cow<str>> = text.split('\n').map(line).collect();
        match lines.iter().any(|l| matches!(l, Cow::Owned(_))) {
            true => Cow::Owned(lines.join("\n")),
            false => Cow::Borrowed(text),
        }
    }
}

fn line(text: &str) -> Cow<'_, str> {
    if text.contains(['`', '*', '^', '\\'])
        || text.contains(":/")
        || text.starts_with('/')
        || names_a_file(text)
    {
        return Cow::Borrowed(text);
    }
    let points: Vec<usize> = text
        .match_indices('.')
        .map(|(at, _)| at)
        .filter(|at| is_decimal(text, *at))
        .collect();
    if points.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = text.as_bytes().to_vec();
    for at in &points {
        out[*at] = b',';
    }
    // Between the parts of a point a comma would be read as a decimal one.
    for (open, close) in brackets(text) {
        let own = &text[open..close];
        let is_list = own.contains(", ")
            && (own.chars()).all(|c| c.is_ascii_digit() || " .,+-\u{2212}~".contains(c));
        if is_list && points.iter().any(|p| (open..close).contains(p)) {
            for (at, _) in own.match_indices(", ") {
                out[open + at] = b';';
            }
        }
    }
    // One ASCII sign took the place of another.
    String::from_utf8(out).map_or(Cow::Borrowed(text), Cow::Owned)
}

/// The insides of the round brackets that hold no others.
fn brackets(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    for (at, c) in text.char_indices() {
        match c {
            '(' => open = Some(at + 1),
            ')' => out.extend(open.take().map(|o| (o, at))),
            _ => {}
        }
    }
    out
}

/// A word ends like a file: `plate 1.5.step`.
fn names_a_file(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_end_matches(|c: char| !c.is_alphanumeric());
        let Some((name, end)) = word.rsplit_once('.') else {
            return false;
        };
        name.ends_with(|c: char| c.is_alphanumeric() || "_-)".contains(c))
            && end.starts_with(|c: char| c.is_ascii_alphabetic())
            && (2..=8).contains(&end.len())
            && end.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

/// Is the point at `at` surely the decimal sign of a number?
fn is_decimal(text: &str, at: usize) -> bool {
    let digits = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
    let whole = text[..at].bytes().rev().take_while(u8::is_ascii_digit);
    let (start, end) = (at - whole.count(), at + 1 + digits(&text[at + 1..]));
    if start == at || end == at + 1 {
        return false;
    }
    let number = &text[start..end];
    // A power of ten belongs to it.
    let mut after = &text[end..];
    let mut has_power = false;
    if let Some(power) = after.strip_prefix(['e', 'E']) {
        let power = power.strip_prefix(['-', '+']).unwrap_or(power);
        has_power = digits(power) > 0;
        after = &power[digits(power)..];
        if !has_power {
            return false;
        }
    }
    let Some(sign) = before(&text[..start]) else {
        return false;
    };
    let has_unit = has_power || unit_follows(after);
    let next = after.chars().next();
    let ends = match next {
        None => true,
        Some('.') => after[1..].chars().next().is_none_or(char::is_whitespace),
        Some('/') => after[1..].starts_with(['+', '-', '\u{2212}']),
        Some(c) => c.is_whitespace() || ")]};:,!?|\"'\u{2013}\u{2026}\u{d7}".contains(c),
    };
    if !(ends || has_unit) {
        return false;
    }
    if has_unit {
        return true;
    }
    match sign {
        Before::Sure => true,
        Before::Named => false,
        Before::Open => !(CLASSES.contains(&number) || is_material_number(number)),
    }
}

/// What stands before a number.
enum Before {
    /// `=`, `<`, a plus or minus: it can only be a number.
    Sure,
    /// Nothing that tells.
    Open,
    /// A word that makes a name of it, unless a unit follows.
    Named,
}

/// `None`: the digits are a part of something else.
fn before(text: &str) -> Option<Before> {
    const SURE: &str = "=<>~\u{b1}\u{2248}\u{2264}\u{2265}";
    let last = text.chars().next_back();
    if let Some(sign) = last.filter(|c| "+-\u{2212}".contains(*c)) {
        let rest = &text[..text.len() - sign.len_utf8()];
        let free = |c: char| c.is_whitespace() || "([;:,|/".contains(c) || SURE.contains(c);
        return rest
            .chars()
            .next_back()
            .is_none_or(free)
            .then_some(Before::Sure);
    }
    match last {
        None => return Some(Before::Open),
        Some(c) if SURE.contains(c) => return Some(Before::Sure),
        // `f(1.5)` is a formula.
        Some('(') => {
            let called = text[..text.len() - 1].chars().next_back();
            let called = called.is_some_and(|c| c.is_alphanumeric() || c == '_');
            return (!called).then_some(Before::Open);
        }
        Some(c) if "[{|\"\u{2013}\u{d7}\u{d8}".contains(c) => return Some(Before::Open),
        Some(c) if c.is_whitespace() => {}
        Some(_) => return None,
    }
    let text = text.trim_end();
    if text.ends_with(|c: char| SURE.contains(c)) {
        return Some(Before::Sure);
    }
    let word = text.rsplit(char::is_whitespace).next().unwrap_or("");
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
    if NAMING.contains(&bare.to_lowercase().as_str()) {
        return Some(Before::Named);
    }
    // `Safety: 2.5` says what the number is, `Plate 2.5` may be a name.
    let is_capital = bare.starts_with(char::is_uppercase) && word.ends_with(char::is_alphanumeric);
    Some(match is_capital {
        true => Before::Named,
        false => Before::Open,
    })
}

/// Does a unit stand right after a number?
fn unit_follows(after: &str) -> bool {
    let text = after.strip_prefix([' ', '\u{a0}']).unwrap_or(after);
    let end = |c: char| c.is_whitespace() || "/\u{b7}\u{b2}\u{b3},;:.)]!?".contains(c);
    let unit = text.split(end).next().unwrap_or("");
    UNITS.contains(&unit)
}

/// `1.4301`: the group of the material, then four digits.
fn is_material_number(number: &str) -> bool {
    let (group, rest) = number.split_once('.').unwrap_or((number, ""));
    matches!(group, "0" | "1" | "2" | "3") && rest.len() == 4 && !number.starts_with("0.0")
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMA: Style = Style {
        trailing_zeros: false,
        comma: true,
        fraction: 0,
        large: 0,
        small: 0,
    };

    #[test]
    fn numbers_in_sentences_get_the_sign_and_names_keep_their_point() {
        for (text, shown) in [
            (
                "The largest stress is 27.35 MPa.",
                "The largest stress is 27,35 MPa.",
            ),
            (
                "safety factor 2.5; limit 1.5",
                "safety factor 2,5; limit 1,5",
            ),
            ("Safety: 2.5", "Safety: 2,5"),
            ("x = -0.25, y = 1.5e-4", "x = -0,25, y = 1,5e-4"),
            ("(1.5, -2, 0.25) mm", "(1,5; -2; 0,25) mm"),
            ("+0.021/-0.013", "+0,021/-0,013"),
            ("0.5%\t12.75\n3.25\u{b0}", "0,5%\t12,75\n3,25\u{b0}"),
            ("Pressure.1: 8.8 kN on Pad.2", "Pressure.1: 8,8 kN on Pad.2"),
            ("1.4301 mm of 1.4301", "1,4301 mm of 1.4301"),
            (
                "M8, class 8.8, 10.5 N\u{b7}m",
                "M8, class 8.8, 10,5 N\u{b7}m",
            ),
        ] {
            assert_eq!(COMMA.said(text), shown);
            assert_eq!(Style::default().said(text), text);
        }
    }

    #[test]
    fn a_computed_number_is_rounded_before_its_sign_is_turned() {
        let text = "Air at -84.29999999999998 \u{b0}C";
        assert_eq!(COMMA.said(text), "Air at -84,3 \u{b0}C");
        assert_eq!(Style::default().said(text), "Air at -84.3 \u{b0}C");
    }

    #[test]
    fn what_is_no_number_or_may_be_none_stays() {
        for text in [
            "Pressure.1",
            "Sketch.1.2",
            "Version 1.2",
            "OpenKangal 0.1.1",
            "8.8",
            "10.9",
            "1.4301",
            "AlSi7Mg0.6",
            "Plate 2.5",
            "bracket 1.5.step",
            "C:\\parts\\size 1.5 b",
            "`Length` + 2.5",
            "max(1.5; H)",
            "2.5*H",
            "Done. 3 of 4",
            "",
        ] {
            assert_eq!(COMMA.said(text), text);
        }
    }
}
