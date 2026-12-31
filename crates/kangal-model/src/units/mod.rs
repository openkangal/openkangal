// SPDX-License-Identifier: AGPL-3.0-or-later
//! Display units (docs/design/parameters.md §6): the one number formatter.
//!
//! The document stores mm and radians, always, and every other quantity in
//! one unit too (`table.rs`). What the user sees and types is in the display
//! units of the options with the options' decimals. Every place that prints
//! or parses a number with a unit (dialog rows, the value bar, sketch
//! dimensions, Measure, the tree, analysis results, MCP texts) goes through
//! [`NumberFormat`].

mod keys;
pub mod reader;
mod said;
mod table;
mod thousands;
mod write;

pub use kangal_base::unit_system::UnitSystem;
pub use table::{Quantity, UnitDef};
pub use thousands::TwoWays;
pub use write::Style;

use crate::command::number_text;
use crate::params::expr::{self, BareUnits, FormulaError};
use crate::params::{value, ParamKind};

/// The unit lengths are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LengthUnit {
    #[default]
    Mm,
    Inch,
    /// Feet with inches: `1' 3 1/2"`.
    FootInch,
    Foot,
    Thou,
    Yard,
    Nm,
    Um,
    Cm,
    Dm,
    M,
    Km,
}

impl LengthUnit {
    pub const ALL: [LengthUnit; 12] = [
        LengthUnit::Mm,
        LengthUnit::Inch,
        LengthUnit::FootInch,
        LengthUnit::Foot,
        LengthUnit::Thou,
        LengthUnit::Yard,
        LengthUnit::Nm,
        LengthUnit::Um,
        LengthUnit::Cm,
        LengthUnit::Dm,
        LengthUnit::M,
        LengthUnit::Km,
    ];

    /// The stored names in the order of [`Self::ALL`] (options file, MCP).
    pub const NAMES: &'static [&'static str] = &[
        "mm", "in", "ft-in", "ft", "thou", "yd", "nm", "um", "cm", "dm", "m", "km",
    ];

    pub fn name(self) -> &'static str {
        LengthUnit::NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<LengthUnit> {
        let name = match name.trim() {
            "inch" => "in",
            n => n,
        };
        LengthUnit::ALL.into_iter().find(|u| u.name() == name)
    }

    /// mm per unit; feet with inches are counted in inches.
    pub fn factor(self) -> f64 {
        match self {
            LengthUnit::Mm => 1.0,
            LengthUnit::Inch | LengthUnit::FootInch => 25.4,
            LengthUnit::Foot => 304.8,
            LengthUnit::Thou => 0.0254,
            LengthUnit::Yard => 914.4,
            LengthUnit::Nm => 1e-6,
            LengthUnit::Um => 1e-3,
            LengthUnit::Cm => 10.0,
            LengthUnit::Dm => 100.0,
            LengthUnit::M => 1e3,
            LengthUnit::Km => 1e6,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            LengthUnit::Mm => " mm",
            LengthUnit::Inch => " in",
            LengthUnit::FootInch => "",
            LengthUnit::Foot => " ft",
            LengthUnit::Thou => " thou",
            LengthUnit::Yard => " yd",
            LengthUnit::Nm => " nm",
            LengthUnit::Um => " \u{b5}m",
            LengthUnit::Cm => " cm",
            LengthUnit::Dm => " dm",
            LengthUnit::M => " m",
            LengthUnit::Km => " km",
        }
    }
}

/// The unit angles are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleUnit {
    #[default]
    Deg,
    Rad,
    /// Degrees with minutes and seconds: `30° 15' 20"`.
    Dms,
    Grad,
    Turn,
}

impl AngleUnit {
    pub const ALL: [AngleUnit; 5] = [
        AngleUnit::Deg,
        AngleUnit::Rad,
        AngleUnit::Dms,
        AngleUnit::Grad,
        AngleUnit::Turn,
    ];

    /// The stored names in the order of [`Self::ALL`].
    pub const NAMES: &'static [&'static str] = &["deg", "rad", "dms", "grad", "turn"];

    pub fn name(self) -> &'static str {
        AngleUnit::NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<AngleUnit> {
        AngleUnit::ALL.into_iter().find(|u| u.name() == name.trim())
    }

    /// Radians per unit; degrees with minutes are counted in degrees.
    pub fn factor(self) -> f64 {
        match self {
            AngleUnit::Deg | AngleUnit::Dms => std::f64::consts::PI / 180.0,
            AngleUnit::Rad => 1.0,
            AngleUnit::Grad => std::f64::consts::PI / 200.0,
            AngleUnit::Turn => std::f64::consts::TAU,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            AngleUnit::Deg => " deg",
            AngleUnit::Rad => " rad",
            AngleUnit::Dms => "",
            AngleUnit::Grad => " grad",
            AngleUnit::Turn => " turn",
        }
    }
}

/// The display units and decimals: how every number with a unit is printed
/// and read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberFormat {
    pub length: LengthUnit,
    pub angle: AngleUnit,
    /// Decimals, unless `decimals_of` says otherwise.
    pub decimals: usize,
    /// The other quantities, by [`Quantity::index`]: 0 the usual unit (an
    /// area or a volume follows the length), else the place in
    /// [`Quantity::units`] from 1.
    pub units: [u8; Quantity::COUNT],
    /// Decimals of one quantity, by its index; `None`: `decimals`.
    pub decimals_of: [Option<u8>; Quantity::COUNT],
    pub style: Style,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat {
            length: LengthUnit::Mm,
            angle: AngleUnit::Deg,
            decimals: crate::command::FIELD_DECIMALS,
            units: [0; Quantity::COUNT],
            decimals_of: [None; Quantity::COUNT],
            style: Style::default(),
        }
    }
}

impl NumberFormat {
    /// mm and degrees with `decimals`.
    pub fn metric(decimals: usize) -> NumberFormat {
        NumberFormat {
            decimals,
            ..Default::default()
        }
    }

    /// The same with a point, for a text that is kept in a document: it is read
    /// on other computers too, and the window turns it where it is shown
    /// ([`Style::said`]).
    pub fn with_point(mut self) -> NumberFormat {
        self.style.comma = false;
        self
    }

    /// The same units with other decimals.
    pub fn with_decimals(self, decimals: usize) -> NumberFormat {
        NumberFormat {
            decimals,
            decimals_of: [None; Quantity::COUNT],
            ..self
        }
    }

    /// The unit of a quantity that has a table of them.
    fn unit(&self, q: Quantity) -> Option<&'static UnitDef> {
        match self.units[q.index()] {
            0 => q.of_length(self.length).or(q.units().first()),
            n => q.units().get(usize::from(n) - 1),
        }
    }

    pub fn decimals(&self, q: Quantity) -> usize {
        self.decimals_of[q.index()].map_or(self.decimals, usize::from)
    }

    /// Stored units per display unit.
    pub fn factor(&self, q: Quantity) -> f64 {
        match q {
            Quantity::Length => self.length.factor(),
            Quantity::Angle => self.angle.factor(),
            _ => self.unit(q).map_or(1.0, |u| u.factor),
        }
    }

    /// The stored value of zero in the display unit (0 °C is 273.15 K).
    fn offset(&self, q: Quantity) -> f64 {
        self.unit(q).map_or(0.0, |u| u.offset)
    }

    /// A stored value (mm, radians, ...) in display units.
    pub fn to_display(&self, q: Quantity, v: f64) -> f64 {
        (v - self.offset(q)) / self.factor(q)
    }

    /// A value in display units as stored (mm, radians, ...).
    pub fn from_display(&self, q: Quantity, v: f64) -> f64 {
        v * self.factor(q) + self.offset(q)
    }

    /// The unit as written after a number, with its space: " mm", " in",
    /// " deg", " kN", ...; empty for a real number and for the units that
    /// are written into the number (`1' 3"`).
    pub fn suffix(&self, q: Quantity) -> &'static str {
        match q {
            Quantity::Length => self.length.suffix(),
            Quantity::Angle => self.angle.suffix(),
            _ => self.unit(q).map_or("", |u| u.suffix),
        }
    }

    /// The number of a stored value in display units, without the unit
    /// ("25.4", "1").
    pub fn number(&self, q: Quantity, v: f64) -> String {
        self.display_number(q, self.to_display(q, v))
    }

    /// The number of a value that is in display units already.
    pub fn display_number(&self, q: Quantity, v: f64) -> String {
        let d = self.decimals(q);
        let text = match (q, self.length, self.angle) {
            (Quantity::Length, LengthUnit::FootInch, _) => self.style.feet_inches(v, d),
            (Quantity::Length, LengthUnit::Inch, _) => self.style.inches(v, d),
            (Quantity::Angle, _, AngleUnit::Dms) => self.style.minutes(v, d),
            _ => self.style.plain(v, d),
        };
        self.style.signed(text)
    }

    /// The unit of a column of numbers in a table, for its head, and what a
    /// stored value is divided by to stand in it.
    pub fn column(&self, q: Quantity) -> (&'static str, f64) {
        (self.result_suffix(q).trim_start(), self.factor(q))
    }

    /// The number and its unit ("1 in", "30 deg").
    pub fn text(&self, q: Quantity, v: f64) -> String {
        format!("{}{}", self.number(q, v), self.suffix(q))
    }

    /// A result as numbers people compare: four significant digits, or the
    /// decimals chosen for its quantity. Without the unit.
    pub fn result_number(&self, q: Quantity, v: f64) -> String {
        let v = self.to_display(q, v);
        let text = match self.decimals_of[q.index()] {
            Some(d) => self.style.plain(v, usize::from(d)),
            None => significant(v),
        };
        self.style.signed(text)
    }

    /// The unit written after a result: as [`Self::suffix`], but lengths in
    /// feet and inches are plain inches.
    pub fn result_suffix(&self, q: Quantity) -> &'static str {
        match (q, self.length, self.angle) {
            (Quantity::Length, LengthUnit::FootInch, _) => LengthUnit::Inch.suffix(),
            (Quantity::Angle, _, AngleUnit::Dms) => AngleUnit::Deg.suffix(),
            _ => self.suffix(q),
        }
    }

    /// A result with its unit: `27.35 MPa`.
    pub fn result(&self, q: Quantity, v: f64) -> String {
        format!("{}{}", self.result_number(q, v), self.result_suffix(q))
    }

    /// The numbers of results side by side (the parts of a force).
    pub fn result_list(&self, q: Quantity, values: &[f64]) -> String {
        let texts: Vec<String> = values.iter().map(|v| self.result_number(q, *v)).collect();
        texts.join(if self.style.has_comma() { "; " } else { ", " })
    }

    /// The short sign beside a value where there is little room (the labels
    /// and the value bar of a sketch): a degree sign, any unit but mm;
    /// `None` when the number says it all.
    pub fn mark(&self, q: Quantity) -> Option<&'static str> {
        match (q, self.length, self.angle) {
            (Quantity::Angle, _, AngleUnit::Deg) => Some("\u{b0}"),
            (Quantity::Length, LengthUnit::Mm, _) => None,
            _ => Some(self.suffix(q).trim_start()).filter(|s| !s.is_empty()),
        }
    }

    /// An angle on a label: `30°`, `0.5 rad`, `30° 15'`.
    pub fn angle_label(&self, v: f64) -> String {
        let number = self.number(Quantity::Angle, v);
        match (self.angle, self.mark(Quantity::Angle)) {
            (AngleUnit::Deg, Some(sign)) => format!("{number}{sign}"),
            (_, Some(sign)) => format!("{number} {sign}"),
            (_, None) => number,
        }
    }

    /// How far one step of dragging a value goes, in display units: about
    /// half a millimetre or half a degree, a round number of the unit.
    pub fn drag_step(&self, q: Quantity) -> f64 {
        match q {
            Quantity::Length => 0.5 / 10f64.powf(self.length.factor().log10().round()),
            Quantity::Angle => 0.5f64.to_radians() / self.angle.factor(),
            Quantity::Real => 0.1,
            _ => 0.5,
        }
    }

    /// Several numbers of one quantity as they stand in a list or a point:
    /// a decimal comma asks for another sign between them.
    pub fn list(&self, q: Quantity, values: &[f64]) -> String {
        let between = if self.style.has_comma() { "; " } else { ", " };
        let texts: Vec<String> = values.iter().map(|v| self.number(q, *v)).collect();
        texts.join(between)
    }

    /// A parameter's value with its unit; yes or no in words. A text or a
    /// choice is no number: [`Self::held_text`].
    pub fn param_text(&self, kind: ParamKind, v: f64) -> String {
        match kind {
            ParamKind::Truth => value::truth_word(v != 0.0).to_owned(),
            ParamKind::Text | ParamKind::Choice => String::new(),
            kind => self.text(kind.quantity(), v),
        }
    }

    /// What a parameter of any kind holds.
    pub fn held_text(&self, kind: ParamKind, held: &value::Held) -> String {
        match held {
            value::Held::Text(t) | value::Held::Choice(t) => t.clone(),
            held => self.param_text(kind, held.number()),
        }
    }

    /// The same of a row of the parameters; a cost may not be known.
    pub fn row_text(&self, row: &crate::params::ParamRow) -> String {
        match row.known {
            true if row.kind.is_words() => row.text.clone(),
            true => self.param_text(row.kind, row.value),
            false => crate::i18n::tr(crate::i18n::Lang::En, "fx_not_known").to_owned(),
        }
    }

    /// The units a number without a unit is read in when typed into a
    /// field: the display units.
    pub fn bare(&self) -> BareUnits {
        BareUnits {
            length: self.length.factor(),
            angle: self.angle.factor(),
            other: None,
        }
    }

    /// Reads a value typed into a field of `kind`: a number in display
    /// units, a number with a unit (`2 in`, `10 mm`, `30deg`), or
    /// arithmetic on such numbers (`2 * 25.4`). No parameter names: a
    /// formula with names goes through the parameters (`Session::
    /// set_field_formula`). Returns the stored value (mm, radians).
    pub fn parse(&self, kind: ParamKind, text: &str) -> Result<f64, FormulaError> {
        if let Some(q) = kind.told_quantity() {
            return self.parse_quantity(q, text);
        }
        let e = expr::parse(&self.style.plain_numbers(text), &|_| None)?;
        let v = expr::eval_any(
            &e,
            &|r| Err(FormulaError::UnknownName(format!("{r:?}"))),
            self.bare(),
        )?;
        value::assign_val(v, kind, &[], self.bare()).map(|held| held.number())
    }

    /// [`Self::parse`] of a field that shows `current`: its own text, left
    /// as it is, is the value it stands for and not the rounded one, so a
    /// field entered and left never moves a length.
    pub fn parse_over(
        &self,
        kind: ParamKind,
        text: &str,
        current: f64,
    ) -> Result<f64, FormulaError> {
        let q = kind.quantity();
        let text = text.trim();
        if text == self.number(q, current) || text == self.text(q, current) {
            return Ok(current);
        }
        self.parse(kind, text)
    }

    /// [`Self::parse_quantity`] of a field that shows `current`.
    pub fn parse_quantity_over(
        &self,
        q: Quantity,
        text: &str,
        current: f64,
    ) -> Result<f64, FormulaError> {
        let text = text.trim();
        if text == self.number(q, current) || text == self.text(q, current) {
            return Ok(current);
        }
        self.parse_quantity(q, text)
    }

    /// Reads a value of any quantity: a number in its display unit, or with
    /// a unit of the same dimension (`2 bar` for a pressure). A value of
    /// another dimension is refused by name.
    pub fn parse_quantity(&self, q: Quantity, text: &str) -> Result<f64, FormulaError> {
        // A degree more is not the temperature of one degree: the sign only
        // says how large the step is.
        if q == Quantity::TemperatureDifference {
            let signs = [
                ("degC", 1.0),
                ("\u{b0}C", 1.0),
                ("degF", 5.0 / 9.0),
                ("\u{b0}F", 5.0 / 9.0),
            ];
            for (sign, factor) in signs {
                if let Some(number) = text.trim().strip_suffix(sign) {
                    return Ok(self.parse_quantity(Quantity::Real, number)? * factor);
                }
            }
        }
        if q == Quantity::StressIntensity {
            for u in q.units() {
                if let Some(number) = text.trim().strip_suffix(u.name) {
                    return Ok(self.parse_quantity(Quantity::Real, number)? * u.factor);
                }
            }
        }
        let (dim, coherent) = q.dim();
        let bare = BareUnits {
            other: Some((dim, self.factor(q) * coherent)),
            ..self.bare()
        };
        let e = expr::parse(&self.style.plain_numbers(text), &|_| None)?;
        let got = expr::eval(
            &e,
            &|r| Err(FormulaError::UnknownName(format!("{r:?}"))),
            bare,
        )?;
        if got.bare && got.dim == expr::Dim::REAL {
            return Ok(self.from_display(q, got.v));
        }
        if got.dim != dim {
            return Err(FormulaError::Result {
                expected: dim,
                found: got.dim,
            });
        }
        Ok(got.v / coherent)
    }
}

/// Four significant digits, no trailing zeros.
fn significant(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return number_text(v, 0);
    }
    let digits = 3 - v.abs().log10().floor() as i32;
    if digits > 9 {
        return format!("{v:.3e}");
    }
    if digits >= 0 {
        return number_text(v, digits as usize);
    }
    // Above 9999 the digits after the fourth are zeros.
    let step = 10f64.powi(-digits);
    number_text((v / step).round() * step, 0)
}

#[cfg(test)]
mod tests;
