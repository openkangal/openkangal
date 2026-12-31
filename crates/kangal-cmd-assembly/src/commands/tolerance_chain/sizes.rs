// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sizes of a chain of tolerances as the dialog has them: a name, which
//! way it counts, its nominal, its tolerance as typed and how the parts lie;
//! read from cells and from a whole table pasted.

use crate::command::number_text;
use crate::drafting_symbols::iso286::{self, FitError};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_handcalc::chain::{Made, Size};

/// The columns of the table.
pub(super) const NAME: usize = 0;
pub(super) const WAY: usize = 1;
pub(super) const NOMINAL: usize = 2;
pub(super) const TOLERANCE: usize = 3;
pub(super) const MADE: usize = 4;

pub(super) const WAYS: [&str; 2] = ["chain_adds", "chain_takes"];
pub(super) const MADES: [&str; 2] = ["chain_usual", "chain_even"];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub name: String,
    pub size: Size,
    /// A length or an angle.
    pub quantity: Q,
    /// As typed: `0.1`, `+0.2 -0.1`, `H7`.
    pub tolerance: String,
    /// Its place in the chain found from the constraints; `None`: typed or taken
    /// from two faces.
    pub found: Option<usize>,
    /// Half the tolerance that sharing the wanted gap gives it.
    pub proposed: Option<f64>,
}

/// Effects this near to one are written as a way.
const PLAIN: f64 = 1e-6;

impl Row {
    pub fn new(name: String, nominal: f64, adds: bool) -> Row {
        Row {
            name,
            size: Size {
                nominal,
                upper: 0.0,
                lower: 0.0,
                effect: if adds { 1.0 } else { -1.0 },
                measured: false,
                made: Made::Usual,
            },
            quantity: Q::Length,
            tolerance: "0".into(),
            found: None,
            proposed: None,
        }
    }

    /// How it counts when it lies along the gap: the place of the words in
    /// [`WAYS`]; `None`: by a factor.
    pub fn way(&self, gap: Q) -> Option<usize> {
        let plain = self.quantity == gap && (self.size.effect.abs() - 1.0).abs() < PLAIN;
        plain.then_some(usize::from(self.size.effect < 0.0))
    }

    /// The effect in shown units: how many mm of the gap for a degree of the size.
    fn factor(&self, gap: Q, f: &NumberFormat) -> f64 {
        self.size.effect * f.factor(self.quantity) / f.factor(gap)
    }

    /// The effect in words, or as a number with its unit.
    pub fn effect(&self, gap: Q, f: &NumberFormat, lang: Lang) -> String {
        if let Some(way) = self.way(gap) {
            return tr(lang, WAYS[way]).to_owned();
        }
        let number = number_text(self.factor(gap, f), 4);
        if self.quantity == gap {
            return number;
        }
        let unit = |q| f.suffix(q).trim_start();
        format!("{number} {}/{}", unit(gap), unit(self.quantity))
    }

    pub fn made(&self) -> &'static str {
        MADES[usize::from(self.size.made == Made::Even)]
    }

    /// The nominal as its cell shows it.
    pub fn nominal(&self, f: &NumberFormat) -> String {
        match self.quantity {
            Q::Length => f.number(Q::Length, self.size.nominal),
            q => f.text(q, self.size.nominal),
        }
    }

    /// The row with `text` typed into `column` of a chain of `gap`; or why not.
    pub fn typed(
        &self,
        column: usize,
        text: &str,
        gap: Q,
        f: &NumberFormat,
    ) -> Result<Row, &'static str> {
        let text = text.trim();
        let mut row = self.clone();
        match column {
            NAME if text.is_empty() => return Err("err_chain_name"),
            NAME => row.name = text.to_owned(),
            WAY => {
                let typed = effect_of(text).ok_or("err_chain_way")?;
                row.size.effect = match typed {
                    Typed::Way(sign) => sign,
                    Typed::Factor(v) => v * f.factor(gap) / f.factor(self.quantity),
                };
            }
            NOMINAL => {
                (row.size.nominal, row.quantity) = nominal_of(text, f).ok_or("err_chain_number")?;
                // A class has other deviations at another size.
                (row.size.upper, row.size.lower) =
                    deviations(&row.tolerance, row.size.nominal, row.quantity, f)?;
            }
            TOLERANCE => {
                (row.size.upper, row.size.lower) =
                    deviations(text, row.size.nominal, row.quantity, f)?;
                row.tolerance = text.to_owned();
                row.proposed = None;
            }
            MADE => row.size.made = made_of(text).ok_or("err_chain_made")?,
            _ => {}
        }
        Ok(row)
    }

    /// Gives it these deviations.
    pub fn set_deviations(&mut self, upper: f64, lower: f64, f: &NumberFormat) {
        (self.size.upper, self.size.lower) = (upper, lower);
        self.tolerance = deviations_text(upper, lower, self.quantity, f);
    }

    /// As a line of the table, parted by tabs, whatever the language.
    pub fn line(&self, gap: Q, f: &NumberFormat) -> String {
        let nominal = self.nominal(f);
        let way = match self.way(gap) {
            Some(0) => "+".to_owned(),
            Some(_) => "-".to_owned(),
            None => format!("{}", self.factor(gap, f)),
        };
        let made = tr(Lang::En, self.made());
        format!(
            "{}\t{way}\t{nominal}\t{}\t{made}",
            self.name, self.tolerance
        )
    }
}

/// Deviations as they are typed.
pub(super) fn deviations_text(upper: f64, lower: f64, q: Q, f: &NumberFormat) -> String {
    let number = |v: f64| number_text(v / f.factor(q), 7);
    if (upper + lower).abs() < 1e-12 {
        return number(upper);
    }
    let signed = |v: f64| {
        if v > 0.0 {
            format!("+{}", number(v))
        } else {
            number(v)
        }
    };
    format!("{} {}", signed(upper), signed(lower))
}

/// `text` is one of `keys` in some language.
fn one_of(keys: [&str; 2], text: &str) -> Option<usize> {
    let same = |key: &&str| {
        [Lang::En, Lang::Tr]
            .iter()
            .any(|l| tr(*l, key).eq_ignore_ascii_case(text))
    };
    keys.iter().position(same)
}

/// An effect as typed.
enum Typed {
    Way(f64),
    /// In shown units.
    Factor(f64),
}

/// `+`, `-`, the words for them, or a factor such as `-0.5`.
fn effect_of(text: &str) -> Option<Typed> {
    if let Some(i) = one_of(WAYS, text) {
        return Some(Typed::Way(if i == 0 { 1.0 } else { -1.0 }));
    }
    let plain = text.replace(',', ".").replace('\u{2212}', "-");
    match plain.as_str() {
        "+" => return Some(Typed::Way(1.0)),
        "-" => return Some(Typed::Way(-1.0)),
        _ => {}
    }
    // A unit after the number, as the cell shows it, says nothing new.
    let number = plain.split_whitespace().next()?;
    match number.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(Typed::Factor(v)),
        _ => match plain.chars().next()? {
            '+' => Some(Typed::Way(1.0)),
            '-' => Some(Typed::Way(-1.0)),
            _ => None,
        },
    }
}

fn made_of(text: &str) -> Option<Made> {
    let all = [Made::Usual, Made::Even];
    one_of(MADES, text).map(|i| all[i])
}

/// A length, or an angle when it is written with the unit of one.
fn nominal_of(text: &str, f: &NumberFormat) -> Option<(f64, Q)> {
    let as_length = value(text, Q::Length, f).map(|v| (v, Q::Length));
    as_length.or_else(|| value(text, Q::Angle, f).map(|v| (v, Q::Angle)))
}

fn value(text: &str, q: Q, f: &NumberFormat) -> Option<f64> {
    let text = text.trim().replace(',', ".").replace('\u{2212}', "-");
    let text = text.strip_prefix('+').unwrap_or(&text);
    let v = f.parse_quantity(q, text).ok()?;
    v.is_finite().then_some(v)
}

/// The upper and the lower deviation `text` says at `nominal`, mm: one
/// number is plus-minus, two are the deviations in any order, a letter and a
/// grade are a class of ISO 286.
fn deviations(
    text: &str,
    nominal: f64,
    q: Q,
    f: &NumberFormat,
) -> Result<(f64, f64), &'static str> {
    let text = text.trim();
    if text.starts_with(|c: char| c.is_ascii_alphabetic()) {
        if q != Q::Length {
            return Err("err_chain_angle_class");
        }
        return iso286::deviations(text, nominal.abs()).map_err(|why| match why {
            FitError::NoValues(_) | FitError::Sizes { .. } => "err_chain_no_values",
            _ => "err_chain_class",
        });
    }
    let bare = ["\u{b1}", "+/-", "+-"]
        .iter()
        .find_map(|sign| text.strip_prefix(sign));
    if let Some(half) = bare {
        let half = value(half, q, f).ok_or("err_chain_tolerance")?.abs();
        return Ok((half, -half));
    }
    let parted = |c: char| c.is_whitespace() || matches!(c, '/' | ';' | '|');
    let parts: Vec<&str> = text.split(parted).filter(|p| !p.is_empty()).collect();
    let number = |t: &str| value(t, q, f).ok_or("err_chain_tolerance");
    match parts[..] {
        [] => Ok((0.0, 0.0)),
        [half] => {
            let half = number(half)?.abs();
            Ok((half, -half))
        }
        [a, b] => {
            let (a, b) = (number(a)?, number(b)?);
            Ok((a.max(b), a.min(b)))
        }
        _ => Err("err_chain_tolerance"),
    }
}

/// The rows of a pasted table: name, + or - or a factor, size, tolerance and how the
/// parts lie, parted by tabs or semicolons; the last two may be left out. A
/// first line without a number is its heading.
pub(super) fn read(text: &str, gap: Q, f: &NumberFormat) -> Result<Vec<Row>, &'static str> {
    let mut rows = Vec::new();
    for (i, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let tab = if line.contains('\t') { '\t' } else { ';' };
        let cells: Vec<&str> = line.split(tab).map(str::trim).collect();
        let nominal = cells.get(NOMINAL).and_then(|c| nominal_of(c, f));
        let Some((nominal, quantity)) = nominal else {
            if i == 0 {
                continue;
            }
            return Err("err_chain_paste");
        };
        let mut row = Row::new(String::new(), nominal, true);
        row.quantity = quantity;
        for (column, cell) in cells.iter().enumerate() {
            let left_out = cell.is_empty() && column >= TOLERANCE;
            if column != NOMINAL && !left_out {
                row = row.typed(column, cell, gap, f)?;
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tolerance_is_read_as_it_is_written() {
        let f = NumberFormat::default();
        let at = |text| deviations(text, 25.0, Q::Length, &f);
        for text in ["0.1", "0,1", "\u{b1}0.1", "+/-0.1", "+- 0.1 mm"] {
            assert_eq!(at(text), Ok((0.1, -0.1)), "{text}");
        }
        for text in ["+0.2 -0.1", "+0.2/-0.1", "-0.1; 0.2"] {
            assert_eq!(at(text), Ok((0.2, -0.1)), "{text}");
        }
        assert_eq!(at("0 -0.1"), Ok((0.0, -0.1)));
        assert_eq!(at("H7"), Ok((0.021, 0.0)));
        assert_eq!(at("j6"), Ok((0.009, -0.004)));
        assert_eq!(at("z6"), Err("err_chain_no_values"));
        assert_eq!(at("Q9"), Err("err_chain_class"));
        assert_eq!(at("1 2 3"), Err("err_chain_tolerance"));
        assert_eq!(deviations_text(0.021, 0.0, Q::Length, &f), "+0.021 0");
        assert_eq!(deviations_text(0.1, -0.1, Q::Length, &f), "0.1");
    }

    #[test]
    fn an_angle_and_a_factor_come_back_as_they_were_written() {
        crate::i18n::set_texts(|_| None);
        let f = NumberFormat::default();
        let text = "Lean;-0.5 mm/deg;30 deg;1\nWidth;0.25;40;0.1";
        let rows = read(text, Q::Length, &f).unwrap();
        assert_eq!(rows[0].quantity, Q::Angle);
        let one = 1f64.to_radians();
        assert!((rows[0].size.nominal - 30.0 * one).abs() < 1e-12);
        assert!((rows[0].size.upper - one).abs() < 1e-12);
        assert!((rows[0].size.effect * one + 0.5).abs() < 1e-12);
        assert_eq!(rows[1].size.effect, 0.25);
        let lines: Vec<String> = rows.iter().map(|r| r.line(Q::Length, &f)).collect();
        let again = read(&lines.join("\n"), Q::Length, &f).unwrap();
        for (a, b) in rows.iter().zip(&again) {
            assert!((a.size.effect - b.size.effect).abs() < 1e-12);
            assert!((a.size.nominal - b.size.nominal).abs() < 1e-12);
        }
        let why = rows[0].typed(TOLERANCE, "H7", Q::Length, &f);
        assert_eq!(why, Err("err_chain_angle_class"));
    }
}
