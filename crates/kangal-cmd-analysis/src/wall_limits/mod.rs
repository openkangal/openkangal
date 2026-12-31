// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses through walls held against a file of limits
//! (docs/design/wall-limits.md): the window and the report read here what
//! `kangal_walls` works out.
//!
//! * `reading.rs`: the split stress of every study along a line.
//! * `through.rs`: the line through the wall at a point that was picked.
//! * `tables.rs`: what came out, as tables and words.

mod reading;
mod tables;
mod through;

pub(crate) use reading::{Read, Studies};
pub(crate) use tables::Told;
pub(crate) use through::through;

use crate::analysis::WallLimits;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::i18n::{tr, Lang};
use crate::params::expr::Dim;
use crate::params::own::{FieldName, Kind, Own};
use kangal_walls::{Found, Names, Rules, Wall};

/// What came out at one line.
pub(crate) struct AtLine {
    pub(crate) read: Read,
    pub(crate) found: Vec<Found>,
}

/// Every line of `kept`, in order; else why one gives nothing, in words.
pub(crate) struct Checked {
    pub(crate) lines: Vec<Result<AtLine, String>>,
    /// Groups the sums name that no study has.
    pub(crate) missing: Vec<String>,
}

/// A name a formula of the file may read, and its number.
type Named = (FieldName, fn(&Names) -> f64);

const fn named(name: &'static str, dim: Dim, factor: f64, of: fn(&Names) -> f64) -> Named {
    let kind = Kind::Number;
    (
        FieldName {
            name,
            kind,
            dim,
            factor,
        },
        of,
    )
}

/// MPa in what the formulas count in: mm, kg, s.
const MPA: f64 = 1e3;

const NAMES: [Named; 8] = [
    named("Pm", Dim::PRESSURE, MPA, |n| n.pm),
    named("PL", Dim::PRESSURE, MPA, |n| n.pl),
    named("PLPb", Dim::PRESSURE, MPA, |n| n.pl_pb),
    named("PQ", Dim::PRESSURE, MPA, |n| n.pq),
    named("S", Dim::PRESSURE, MPA, |n| n.strength),
    named("k", Dim::REAL, 1.0, |n| n.k),
    named("T", Dim::TEMPERATURE, 1.0, |n| n.celsius + ZERO_CELSIUS),
    named("t", Dim::LENGTH, 1.0, |n| n.thickness),
];

/// Works out `text` in MPa.
fn formula(text: &str, names: &Names, lang: Lang) -> Result<f64, String> {
    let fields = NAMES.map(|n| n.0);
    let own = Own::new(text, "MPa", &fields).map_err(|e| e.text(lang))?;
    let read = |field: usize, _: usize, out: &mut [f64]| {
        out.fill(NAMES[field].1(names));
    };
    Ok(own.values(1, &read)[0])
}

/// Holds the lines of `kept` against `rules`, its file.
pub(crate) fn check(
    studies: &mut Studies,
    kept: &WallLimits,
    rules: &Rules,
    lang: Lang,
) -> Checked {
    let mut missing = Vec::new();
    let mut lines = Vec::new();
    for line in &kept.lines {
        let read = studies.read(line, kept.system);
        let found = read.map_err(|key| tr(lang, key).to_owned());
        lines.push(found.and_then(|read| {
            let names = kangal_walls::missing_groups(rules, &read.loads);
            missing = names.into_iter().map(str::to_owned).collect();
            let wall = Wall {
                material: &read.material,
                at_change: line.at_change,
                thickness: read.thickness,
                loads: &read.loads,
                at_rest: !kept.never_empty,
            };
            let work = |text: &str, names: &Names| formula(text, names, lang);
            let found = kangal_walls::judge(rules, &kept.case, &wall, &work);
            let found = found.map_err(|e| e.to_string())?;
            Ok(AtLine { read, found })
        }));
    }
    Checked { lines, missing }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_a_formula_with_units() {
        let n = Names {
            pm: 50.0,
            pl: f64::NAN,
            pl_pb: 60.0,
            pq: 80.0,
            strength: 150.0,
            k: 1.2,
            celsius: 100.0,
            thickness: 20.0,
        };
        let of = |text| formula(text, &n, Lang::En);
        assert!((of("1.5*k*S").unwrap() - 270.0).abs() < 1e-9);
        assert!((of("Pm + 5 MPa").unwrap() - 55.0).abs() < 1e-9);
        assert!((of("S * t / (10 mm)").unwrap() - 300.0).abs() < 1e-9);
        assert!(of("PL").unwrap().is_nan());
        assert!(of("k").is_err() && of("Sm").is_err());
    }
}
