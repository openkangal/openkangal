// SPDX-License-Identifier: AGPL-3.0-or-later
//! One measured curve as it is typed, pasted or read from a file.

use crate::command::{Cell, Sheet, SheetRow};
use kangal_calibrate::{Reading, StrainAs, StressAs};
use kangal_matdata::{csv, Unit};

pub(super) const STRAINS: [StrainAs; 4] = [
    StrainAs::Strain,
    StrainAs::Percent,
    StrainAs::Stretch,
    StrainAs::Logarithmic,
];
pub(super) const STRAIN_KEYS: &[&str] = &[
    "mt_strain_plain",
    "mt_strain_percent",
    "mt_strain_stretch",
    "mt_strain_log",
];
pub(super) const STRESSES: [StressAs; 2] = [StressAs::Engineering, StressAs::True];
pub(super) const STRESS_KEYS: &[&str] = &["mt_stress_first", "mt_stress_true"];
pub(super) const UNITS: [Unit; 5] = [Unit::MPa, Unit::KPa, Unit::Pa, Unit::Psi, Unit::Ksi];
pub(super) const UNIT_KEYS: &[&str] = &[
    "mt_unit_mpa",
    "mt_unit_kpa",
    "mt_unit_pa",
    "mt_unit_psi",
    "mt_unit_ksi",
];
pub(super) const TIMES: [Unit; 3] = [Unit::Second, Unit::Minute, Unit::Hour];
pub(super) const TIME_KEYS: &[&str] = &["mt_time_s", "mt_time_min", "mt_time_h"];

pub(super) struct Measured {
    pub name: String,
    pub how: Reading,
    /// Of the first column, where it is a time.
    pub time: Unit,
    /// MPa, of a creep test.
    pub level: f64,
    pub celsius: f64,
    pub points: Vec<[f64; 2]>,
}

impl Measured {
    pub fn new(number: usize) -> Measured {
        Measured {
            name: format!("Test {number}"),
            how: Reading::default(),
            time: Unit::Hour,
            level: 0.0,
            celsius: 20.0,
            points: Vec::new(),
        }
    }

    /// Takes a whole table; what was there goes.
    pub fn paste(&mut self, text: &str) -> Result<(), &'static str> {
        let points = csv::read_points(text).map_err(|_| "err_matw_rows")?;
        if points.is_empty() {
            return Err("err_matw_no_points");
        }
        self.points = points;
        Ok(())
    }

    pub fn set(&mut self, (row, column): (usize, usize), text: &str) -> Result<(), &'static str> {
        let number = text.trim().replace(',', ".").parse::<f64>().ok();
        let number = number.filter(|v| v.is_finite()).ok_or("err_matw_number")?;
        let place = self.points.get_mut(row).and_then(|p| p.get_mut(column));
        *place.ok_or("err_matw_no_row")? = number;
        Ok(())
    }

    /// A row after `row`, half a step on or alike.
    pub fn add_row(&mut self, row: Option<usize>) -> usize {
        let at = row.map_or(self.points.len(), |r| (r + 1).min(self.points.len()));
        let before = at.checked_sub(1).map(|k| self.points[k]);
        let next = match (before, self.points.get(at)) {
            (Some(a), Some(b)) => [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
            (Some(a), None) => a,
            _ => [0.0; 2],
        };
        self.points.insert(at, next);
        at
    }

    pub fn sheet(&self, timed: bool, creep: bool, loops: bool) -> Sheet {
        let first = match timed {
            true => format!("Time, {}", self.time.text()),
            false if loops => "Half the swing of plastic strain".into(),
            false => "Strain".into(),
        };
        let second = match creep {
            true => "Creep strain".into(),
            false if loops => format!("Half the swing of stress, {}", self.how.unit.text()),
            false => format!("Stress, {}", self.how.unit.text()),
        };
        let cell = |v: f64| Cell::typed(v.to_string(), true);
        Sheet {
            columns: vec![first, second],
            rows: self
                .points
                .iter()
                .map(|p| SheetRow::of(vec![cell(p[0]), cell(p[1])]))
                .collect(),
        }
    }
}
