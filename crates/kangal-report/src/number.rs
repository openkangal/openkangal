// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one number formatter: significant digits, unit system, print and plain style.
//! Design note: docs/design/analysis-report.md.

use crate::units::{Quantity, UnitSystem};

/// Digits kept of a value the user typed, so that it reads as it was typed.
const GIVEN_DIGITS: usize = 10;
/// The same after a conversion to another unit.
const CONVERTED_DIGITS: usize = 6;

/// How numbers are written: for reading, or for a program (CSV).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// True minus, grouped thousands, `1.23×10⁻⁵`.
    Print,
    /// ASCII: `-1.23e-5`.
    Plain,
}

/// Writes values in one unit system with a number of significant digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbers {
    pub system: UnitSystem,
    pub digits: usize,
}

impl Numbers {
    /// A computed value without its unit: exactly the chosen digits, zeros kept.
    pub fn computed(&self, value: f64, quantity: &Quantity) -> String {
        self.write(value, quantity, false, Style::Print)
    }

    /// A value the user gave, without its unit: as typed, no zeros added.
    pub fn given(&self, value: f64, quantity: &Quantity) -> String {
        self.write(value, quantity, true, Style::Print)
    }

    /// A computed value without its unit: at most the chosen digits, no zeros added. For labels in
    /// a chart.
    pub(crate) fn short(&self, value: f64, quantity: &Quantity) -> String {
        let shown = quantity.unit(self.system).show(value);
        significant(shown, self.digits, false, Style::Print)
    }

    /// The symbol of `quantity`, empty when it has none.
    pub fn symbol(&self, quantity: &Quantity) -> String {
        quantity.unit(self.system).symbol
    }

    /// `number` followed by the symbol of `quantity`.
    pub fn with_unit(&self, number: String, quantity: &Quantity) -> String {
        let symbol = self.symbol(quantity);
        match symbol.as_str() {
            "" => number,
            "°" => number + "°",
            _ => format!("{number}\u{a0}{symbol}"),
        }
    }

    pub(crate) fn write(&self, value: f64, q: &Quantity, given: bool, style: Style) -> String {
        let unit = q.unit(self.system);
        let shown = unit.show(value);
        let digits = match (style, given) {
            (Style::Plain, _) => GIVEN_DIGITS,
            (Style::Print, true) if unit.factor == 1.0 => GIVEN_DIGITS,
            (Style::Print, true) => self.digits.max(CONVERTED_DIGITS),
            (Style::Print, false) => self.digits,
        };
        let keep_zeros = !given && style == Style::Print;
        significant(shown, digits, keep_zeros, style)
    }
}

/// The power of ten of the first digit of `x`, exact at powers of ten; 0 for zero.
pub(crate) fn exponent10(x: f64) -> i32 {
    let text = format!("{:e}", x.abs());
    text.split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0)
}

/// `mantissa * 10^exponent` as the nearest number to that decimal.
pub(crate) fn decimal(mantissa: f64, exponent: i32) -> f64 {
    format!("{mantissa}e{exponent}").parse().unwrap_or(0.0)
}

/// `n` in raised digits.
pub(crate) fn superscript(n: i32) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            _ => '⁰',
        })
        .collect()
}

/// A whole number with its thousands apart.
pub(crate) fn count(n: u64, style: Style) -> String {
    match style {
        Style::Print => grouped(&n.to_string()),
        Style::Plain => n.to_string(),
    }
}

/// Narrow spaces between groups of three, from five digits on.
fn grouped(whole: &str) -> String {
    if whole.len() < 5 {
        return whole.to_string();
    }
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

fn significant(x: f64, digits: usize, keep_zeros: bool, style: Style) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    // The formatter of the language rounds the exact binary value and carries 9.99 to 10.
    let text = format!("{:.*e}", digits.max(1) - 1, x.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mut figures: String = mantissa.chars().filter(|c| *c != '.').collect();
    if !keep_zeros {
        figures.truncate(figures.trim_end_matches('0').len().max(1));
    }
    let sign = match (x < 0.0, style) {
        (false, _) => "",
        (true, Style::Print) => "−",
        (true, Style::Plain) => "-",
    };
    if !(-4..7).contains(&exponent) {
        let (first, rest) = figures.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        return match style {
            Style::Print => format!("{sign}{first}{point}{rest}×10{}", superscript(exponent)),
            Style::Plain => format!("{sign}{first}{point}{rest}e{exponent}"),
        };
    }
    let (whole, fraction) = if exponent < 0 {
        let zeros = "0".repeat((-exponent - 1) as usize);
        ("0".to_string(), zeros + &figures)
    } else {
        let whole_len = exponent as usize + 1;
        if figures.len() <= whole_len {
            let zeros = "0".repeat(whole_len - figures.len());
            (figures + &zeros, String::new())
        } else {
            let fraction = figures.split_off(whole_len);
            (figures, fraction)
        }
    };
    let whole = match style {
        Style::Print => grouped(&whole),
        Style::Plain => whole,
    };
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{fraction}")
}
