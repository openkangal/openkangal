// SPDX-License-Identifier: AGPL-3.0-or-later
//! The special law of a material: one that ordinary values do not tell, with
//! its own numbers and curves (docs/design/special-laws.md). What each law
//! asks for stands in one table ([`LawKind::numbers`], [`LawKind::curves`]):
//! windows, files and checks go by it.

mod breaking;
mod kinds;

use crate::error::{DataError, PropertyError};
use crate::evaluate::given;
use crate::material::Material;
use crate::property::Property;
use crate::table::check_temperature;
use crate::value::Quality;
use crate::TemperatureUnit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use kinds::LawKind;

/// What a number may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    /// Any finite one.
    Any,
    /// 0 or more.
    FromZero,
    AboveZero,
}

/// A number a law asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberOf {
    pub key: &'static str,
    pub label: &'static str,
    /// As it is written; empty for a plain number.
    pub unit: &'static str,
    pub allowed: Allowed,
    /// Taken when it is not given; `None`: it has to be given.
    pub usual: Option<f64>,
    /// In a few words what it does.
    pub says: &'static str,
}

/// A curve a law asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurveOf {
    pub key: &'static str,
    pub label: &'static str,
    /// What its first and its second numbers are, with their units.
    pub axes: [&'static str; 2],
    pub needed: bool,
    pub says: &'static str,
}

/// A number as it is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LawNumber {
    One(f64),
    /// `[°C, value]`, the temperatures rising; straight lines between them,
    /// nothing beside them.
    Over(Vec<[f64; 2]>),
}

/// The law of a material with its numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialLaw {
    pub law: LawKind,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers: BTreeMap<String, LawNumber>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curves: BTreeMap<String, Vec<[f64; 2]>>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A special law at one temperature: every number it asks for is there.
#[derive(Clone, Debug, PartialEq)]
pub struct SpecialLawAt {
    pub law: LawKind,
    numbers: Vec<(&'static str, f64)>,
    curves: Vec<(&'static str, Vec<[f64; 2]>)>,
}

impl SpecialLawAt {
    /// The number `key`, one of [`LawKind::numbers`]; NaN for another one,
    /// which every law refuses.
    pub fn number(&self, key: &str) -> f64 {
        let found = self.numbers.iter().find(|n| n.0 == key);
        found.map_or(f64::NAN, |n| n.1)
    }

    /// The numbers `keys` in their order.
    pub fn all<const N: usize>(&self, keys: [&str; N]) -> [f64; N] {
        keys.map(|k| self.number(k))
    }

    /// The curve `key`, when it is given.
    pub fn curve(&self, key: &str) -> Option<&[[f64; 2]]> {
        let found = self.curves.iter().find(|c| c.0 == key);
        found.map(|c| &c.1[..])
    }
}

impl LawNumber {
    /// The temperatures it is given at, K.
    fn kelvins(&self) -> impl Iterator<Item = f64> + '_ {
        let points = match self {
            LawNumber::One(_) => &[][..],
            LawNumber::Over(points) => points,
        };
        points
            .iter()
            .map(|p| TemperatureUnit::Celsius.to_kelvin(p[0]))
    }

    /// The value at `kelvin`.
    pub fn at(&self, kelvin: f64) -> Result<f64, DataError> {
        let points = match self {
            LawNumber::One(v) if v.is_finite() => return Ok(*v),
            LawNumber::One(_) => return Err(DataError::NotANumber),
            LawNumber::Over(points) => points,
        };
        if !points.iter().flatten().all(|v| v.is_finite()) {
            return Err(DataError::NotANumber);
        }
        if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
            return Err(DataError::TemperaturesNotRising);
        }
        let [Some(first), Some(last)] = [points.first(), points.last()] else {
            return Err(DataError::EmptyTable);
        };
        let at = TemperatureUnit::Celsius.of_kelvin(kelvin);
        // The rounding between the two scales is no other temperature.
        if !(at >= first[0] - 1e-6 && at <= last[0] + 1e-6) {
            let kelvin_of = |c: f64| TemperatureUnit::Celsius.to_kelvin(c);
            return Err(DataError::OutsideTable {
                at: kelvin,
                min: kelvin_of(first[0]),
                max: kelvin_of(last[0]),
            });
        }
        let on =
            |w: &[[f64; 2]]| w[0][1] + (w[1][1] - w[0][1]) * (at - w[0][0]) / (w[1][0] - w[0][0]);
        let within = points.windows(2).find(|w| at <= w[1][0]);
        Ok(within.map_or(last[1], on))
    }

    /// As it is typed: `200`, or `200 at 20; 150 at 300`.
    pub fn text(&self) -> String {
        match self {
            LawNumber::One(v) => v.to_string(),
            LawNumber::Over(points) => {
                let one = |p: &[f64; 2]| format!("{} at {}", p[1], p[0]);
                points.iter().map(one).collect::<Vec<_>>().join("; ")
            }
        }
    }

    /// Reads what [`LawNumber::text`] writes; a comma counts as a point.
    pub fn read(text: &str) -> Option<LawNumber> {
        let parts: Vec<&str> = text.split(';').map(str::trim).collect();
        if let [one] = parts[..] {
            if let Some(v) = number(one) {
                return Some(LawNumber::One(v));
            }
        }
        let point = |part: &&str| {
            let (value, celsius) = part.split_once("at")?;
            Some([number(celsius)?, number(value)?])
        };
        let points: Option<Vec<[f64; 2]>> = parts.iter().map(point).collect();
        points.map(LawNumber::Over)
    }
}

fn number(text: &str) -> Option<f64> {
    let v = text.trim().replace(',', ".").parse::<f64>().ok();
    v.filter(|v| v.is_finite())
}

/// Points as they are typed: `0 0; 0.1 5; 0.2 20`.
pub fn curve_text(points: &[[f64; 2]]) -> String {
    let one = |p: &[f64; 2]| format!("{} {}", p[0], p[1]);
    points.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// Reads what [`curve_text`] writes; a line break or a tab does as well.
pub fn read_curve(text: &str) -> Option<Vec<[f64; 2]>> {
    let lines = text.split([';', '\n']).map(str::trim);
    let point = |line: &str| {
        let mut parts = line.split_whitespace().map(number);
        match (parts.next(), parts.next(), parts.next()) {
            (Some(a), Some(b), None) => Some([a?, b?]),
            _ => None,
        }
    };
    lines.filter(|l| !l.is_empty()).map(point).collect()
}

impl Allowed {
    fn check(self, v: f64) -> Result<f64, DataError> {
        match self {
            Allowed::AboveZero if v <= 0.0 => Err(DataError::NotPositive(v)),
            Allowed::FromZero if v < 0.0 => Err(DataError::Negative(v)),
            _ => Ok(v),
        }
    }
}

impl SpecialLaw {
    pub fn new(law: LawKind) -> SpecialLaw {
        SpecialLaw {
            law,
            quality: Quality::User,
            ..SpecialLaw::default()
        }
    }

    /// The temperatures (K) at which a number of it is given.
    pub(crate) fn kelvins(&self) -> Vec<f64> {
        self.numbers.values().flat_map(LawNumber::kelvins).collect()
    }

    pub fn at(&self, kelvin: f64) -> Result<SpecialLawAt, DataError> {
        let (numbers, curves) = (self.law.numbers(), self.law.curves());
        // A name nobody reads would be a number that does nothing.
        let known = |key: &&String| {
            numbers.iter().any(|n| n.key == key.as_str())
                || curves.iter().any(|c| c.key == key.as_str())
        };
        let mut keys = self.numbers.keys().chain(self.curves.keys());
        if let Some(key) = keys.find(|k| !known(k)) {
            return Err(DataError::UnknownPart(key.clone()));
        }
        let of = |n: &NumberOf| {
            let v = match (self.numbers.get(n.key), n.usual) {
                (Some(v), _) => v.at(kelvin)?,
                (None, Some(v)) => v,
                (None, None) => return Err(DataError::PartMissing(n.label)),
            };
            Ok((n.key, n.allowed.check(v)?))
        };
        let numbers = numbers.iter().map(of).collect::<Result<_, _>>()?;
        let mut given = Vec::new();
        for c in curves {
            match self.curves.get(c.key) {
                Some(points) => {
                    if !points.iter().flatten().all(|v| v.is_finite()) {
                        return Err(DataError::NotANumber);
                    }
                    if points.len() < 2 {
                        return Err(DataError::TooFewPoints);
                    }
                    if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
                        return Err(DataError::CurveNotRising);
                    }
                    given.push((c.key, points.clone()));
                }
                None if c.needed => return Err(DataError::PartMissing(c.label)),
                None => {}
            }
        }
        Ok(SpecialLawAt {
            law: self.law,
            numbers,
            curves: given,
        })
    }
}

impl Material {
    /// Its special law with every number at `t` kelvin.
    pub fn special_law_at(&self, t: f64) -> Result<SpecialLawAt, PropertyError> {
        self.numbers_at(&self.special_law, Property::SpecialLaw, &LawKind::ALL, t)
    }

    /// How it breaks by the state of stress, with every number at `t` kelvin.
    pub fn breaking_by_state_at(&self, t: f64) -> Result<SpecialLawAt, PropertyError> {
        let own = &self.breaking_by_state;
        self.numbers_at(own, Property::BreakingByState, &LawKind::BREAKING, t)
    }

    fn numbers_at(
        &self,
        law: &Option<SpecialLaw>,
        property: Property,
        kinds: &[LawKind],
        t: f64,
    ) -> Result<SpecialLawAt, PropertyError> {
        let law = given(law, property)?;
        if !kinds.contains(&law.law) {
            return Err(DataError::UnknownPart(law.law.label().to_owned()).of(property));
        }
        check_temperature(t)
            .and_then(|()| law.at(t))
            .map_err(|e| e.of(property))
    }
}
