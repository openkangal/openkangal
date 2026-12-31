// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers of a formula with their units (docs/design/parameters.md §3):
//! `5 kN`, `3 1/2 in`, `1' 3 1/2"`, `1'-3 1/2"`, `30° 15' 20"`, `-20 °C`.
//! Each of them is one number of one unit in the formula's tree.

use super::expr::{Expr, FormulaError, Parser};
use super::lex::{Tok, Word};
use super::unit_lit::{Dim, UnitLit};

/// One of `u` where it stands without a number (the `m³` of `kg/m³`); a
/// degree of a temperature scale is there a difference of temperature.
pub(super) fn one_of(u: UnitLit) -> Expr {
    if u.is_scale() {
        Expr::Num(u.factor(), Some(UnitLit::kelvin()))
    } else {
        Expr::Num(1.0, Some(u))
    }
}

fn whole(w: Option<&Word>) -> Option<f64> {
    match w?.tok {
        Tok::Num(v) if v.fract() == 0.0 => Some(v),
        _ => None,
    }
}

impl Parser<'_> {
    fn word(&self, ahead: usize) -> Option<&Word> {
        self.toks.get(self.at + ahead)
    }

    fn is_sign(&self, ahead: usize, c: char) -> bool {
        self.word(ahead).is_some_and(|w| w.tok == Tok::Sym(c))
    }

    /// Does the word `ahead` follow the one before it without a space?
    fn touches(&self, ahead: usize) -> bool {
        let at = self.at + ahead;
        at > 0
            && self
                .toks
                .get(at)
                .is_some_and(|w| w.at == self.toks[at - 1].end)
    }

    /// The number `v` at the current place, and the unit written after it.
    pub(super) fn number(&mut self, v: f64) -> Result<(f64, Option<UnitLit>), FormulaError> {
        let v = self.fraction(v);
        let sign = matches!(self.peek(), Some(Tok::Sym(_)));
        let Some(unit) = self.unit()? else {
            return Ok((v, None));
        };
        if unit == UnitLit::foot() {
            if let Some(inches) = self.inches(sign) {
                return Ok((12.0 * v + inches, Some(UnitLit::inch())));
            }
        }
        if unit == UnitLit::degree() {
            let minutes = self.part('\'');
            let seconds = self.part('"');
            return Ok((v + minutes / 60.0 + seconds / 3600.0, Some(unit)));
        }
        Ok((v, Some(unit)))
    }

    /// Takes the number `v` and, after it, what makes it a mixed number
    /// (`3 1/2`) or a fraction of a length (`1/2"`, `1/2in`). `1 / 2in`
    /// with spaces is a division, as it always was.
    fn fraction(&mut self, v: f64) -> f64 {
        let first =
            self.at == 0 || !matches!(self.toks[self.at - 1].tok, Tok::Sym('*' | '/' | '^'));
        self.at += 1;
        if v.fract() != 0.0 {
            return v;
        }
        let over = |p: &Self, slash: usize| {
            (p.is_sign(slash, '/') && p.touches(slash) && p.touches(slash + 1))
                .then(|| whole(p.word(slash + 1)))
                .flatten()
                .filter(|d| *d > 0.0)
        };
        if let Some(n) = whole(self.word(0)) {
            if let Some(d) = over(self, 1) {
                self.at += 3;
                return v + n / d;
            }
        } else if let Some(d) = over(self, 0) {
            let of_length = match self.word(2).map(|w| &w.tok) {
                Some(Tok::Sym('"' | '\'')) => true,
                Some(Tok::Name(name, false)) => {
                    UnitLit::from_name(name).is_some_and(|u| u.dim() == Dim::LENGTH)
                }
                _ => false,
            };
            if first && of_length {
                self.at += 2;
                return v / d;
            }
        }
        v
    }

    /// The unit at the current place, taken; a word that is no unit is an
    /// error, for nothing else may follow a number.
    fn unit(&mut self) -> Result<Option<UnitLit>, FormulaError> {
        let unit = match self.peek() {
            // `5 and 3 < x`.
            Some(Tok::Name(name, false)) if super::logic::is_logic_word(name) => return Ok(None),
            Some(Tok::Name(name, false)) => {
                UnitLit::from_name(name).ok_or_else(|| FormulaError::UnknownUnit(name.clone()))?
            }
            Some(Tok::Sym('\'')) => UnitLit::foot(),
            Some(Tok::Sym('"')) => UnitLit::inch(),
            Some(Tok::Sym('\u{b0}')) => {
                self.at += 1;
                return Ok(Some(self.degree_word()));
            }
            _ => return Ok(None),
        };
        self.at += 1;
        Ok(Some(unit))
    }

    /// After a degree sign: the degree of an angle, or of a temperature
    /// scale when its letter follows at once (`°C`).
    pub(super) fn degree_word(&mut self) -> UnitLit {
        let scale = match self.peek() {
            Some(Tok::Name(name, false)) if self.touches(0) => match name.as_str() {
                "C" => UnitLit::from_name("degC"),
                "F" => UnitLit::from_name("degF"),
                _ => None,
            },
            _ => None,
        };
        if scale.is_some() {
            self.at += 1;
        }
        scale.unwrap_or_else(UnitLit::degree)
    }

    /// The inches after feet: `3 1/2"`, `3in`, or as drawings join them with
    /// a dash, `1'-3"` (without spaces; `1' - 3"` is a subtraction). After
    /// the foot `sign` their own mark may be left out.
    fn inches(&mut self, sign: bool) -> Option<f64> {
        let start = self.at;
        let dash = sign && self.is_sign(0, '-') && self.touches(0) && self.touches(1);
        self.at += usize::from(dash);
        let Some(&Tok::Num(v)) = self.peek() else {
            self.at = start;
            return None;
        };
        let v = self.fraction(v);
        let marked = match self.peek() {
            Some(Tok::Sym('"')) => true,
            Some(Tok::Name(name, false)) => UnitLit::from_name(name) == Some(UnitLit::inch()),
            _ => false,
        };
        if marked {
            self.at += 1;
        } else if dash || !sign {
            self.at = start;
            return None;
        }
        Some(v)
    }

    /// The minutes or seconds of an angle: a number with `mark`, else 0.
    fn part(&mut self, mark: char) -> f64 {
        match self.peek() {
            Some(&Tok::Num(v)) if self.is_sign(1, mark) => {
                self.at += 2;
                v
            }
            _ => 0.0,
        }
    }

    /// `20 °C` after a minus sign, taken: 20 and the scale.
    pub(super) fn degrees_below_zero(&mut self) -> Option<(f64, UnitLit)> {
        let start = self.at;
        if let Some(&Tok::Num(v)) = self.peek() {
            self.at += 1;
            if let Ok(Some(u)) = self.unit() {
                if u.is_scale() {
                    self.after_unit = true;
                    return Some((v, u));
                }
            }
        }
        self.at = start;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::expr::{assign, eval, parse, BareUnits};
    use super::*;
    use crate::params::ParamKind;

    fn length(text: &str) -> Result<f64, FormulaError> {
        let q = eval(
            &parse(text, &|_| None)?,
            &|_| Err(FormulaError::Empty),
            BareUnits::FORMULA,
        )?;
        assign(q, ParamKind::Length, BareUnits::FORMULA)
    }

    fn raw(text: &str) -> (f64, Dim) {
        let e = parse(text, &|_| None).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let q = eval(&e, &|_| Err(FormulaError::Empty), BareUnits::FORMULA).unwrap();
        (q.v, q.dim)
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{a} is not {b}");
    }

    #[test]
    fn feet_inches_and_fractions_are_one_number() {
        for (text, inches) in [
            ("1' 3 1/2\"", 15.5),
            ("1'3.5\"", 15.5),
            ("1'-3 1/2\"", 15.5),
            ("1' - 3\"", 9.0),
            ("1' 3", 15.0),
            ("1ft 3in", 15.0),
            ("1' 1/2\"", 12.5),
            ("1/2\"", 0.5),
            ("1/2in", 0.5),
            ("3 1/2 in", 3.5),
            ("-1' 3\"", -15.0),
            ("2 * 1' 6\"", 36.0),
            ("1\u{2032} 3\u{2033}", 15.0),
        ] {
            near(length(text).unwrap(), inches * 25.4);
        }
        // With spaces it is the division it was.
        assert!(matches!(
            length("1 / 2in"),
            Err(FormulaError::Result { .. })
        ));
        near(length("3 1/2").unwrap(), 3.5);
        assert!(length("1ft 3").is_err());
    }

    #[test]
    fn degrees_minutes_seconds_and_temperatures() {
        near(raw("30\u{b0} 15' 36\"").0, 30.26f64.to_radians());
        near(raw("30\u{b0} 36\"").0, 30.01f64.to_radians());
        near(raw("-30\u{b0} 30'").0, -30.5f64.to_radians());
        assert_eq!(raw("20\u{b0}C").1, Dim::TEMPERATURE);
        near(raw("20\u{b0}C").0, 293.15);
        near(raw("-20 \u{b0}C").0, 253.15);
        near(raw("-40degF").0, 233.15);
        near(raw("30\u{b0}C - 10\u{b0}C").0, 20.0);
        // In a compound unit a degree is a difference.
        near(
            raw("5 W/(m\u{b2}*K)").0,
            raw("5 W/(m\u{b2}\u{b7}\u{b0}C)").0,
        );
        near(raw("9 W/\u{b0}F").0, raw("16.2 W/K").0);
    }

    #[test]
    fn units_join_and_dimensions_cancel() {
        assert_eq!(raw("7850 kg/m\u{b3}").1, Dim::DENSITY);
        near(raw("7850 kg/m^3").0, 7.85e-6);
        near(raw("5 N\u{b7}m").0, raw("5000 N*mm").0);
        near(length("10 kN / 2 MPa / 50 mm").unwrap(), 100.0);
        // A length and a force do not add; a bare number is no force.
        assert!(matches!(
            length("5 mm + 3 kN"),
            Err(FormulaError::Mismatch { .. })
        ));
        assert!(matches!(
            length("5 + 3 kN"),
            Err(FormulaError::Mismatch { .. })
        ));
        // A name that is no unit after a unit, and a unit after no unit.
        assert!(length("5 mm * s2x").is_err());
        assert!(length("5 * mm").is_err());
    }

    #[test]
    fn a_decimal_comma_is_read_and_arguments_stay_apart() {
        near(length("12,5").unwrap(), 12.5);
        near(length("(1,5 + 2) * 2").unwrap(), 7.0);
        near(length("max(1,5)").unwrap(), 5.0);
        near(length("max(1, 5)").unwrap(), 5.0);
        near(length("max(1,5; 1,25)").unwrap(), 1.5);
        near(length("max(1,5; min(2,5; 9))").unwrap(), 2.5);
        assert!(length("1,2,3").is_err());
    }

    #[test]
    fn what_is_printed_reads_back() {
        for text in [
            "1' 3 1/2\"",
            "7850 kg/m\u{b3}",
            "5 W/(m\u{b2}*K)",
            "-20 \u{b0}C",
            "2 * -20 \u{b0}C",
            "30\u{b0} 15'",
        ] {
            let e = parse(text, &|_| None).unwrap();
            let printed = e.print(&|_| String::new());
            assert_eq!(parse(&printed, &|_| None).unwrap(), e, "{text}: {printed}");
        }
    }
}
