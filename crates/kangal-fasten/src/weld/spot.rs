// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spot welds between two sheets, by the formulas of EN 1993-1-3 for cold
//! formed sheets.
//!
//! Shear, the usual diameter and the limits were compared with the text of EN
//! 1993-1-3:2006, 8.4 and table 8.5. That clause has **no** resistance
//! against pulling the sheets apart and none for pull and shear together:
//! both are assumptions here, for which no source was found, and
//! [`Spot::notes`] says so where they matter. The end of a sheet (`1.4 t e1
//! fu`) and its cross-section between the spots are not judged: they need
//! what is around the spot.

use crate::error::{check, positive, FastenError};
use crate::verdict::Verdict;
use glam::DVec3;
use std::f64::consts::PI;

/// The clause is for sheets up to these thicknesses, mm: the thinner and the
/// thicker one (8.4(1)).
const MOST: [f64; 2] = [3.0, 4.0];
/// The nugget should be stronger than the sheet by this factor (table 8.5,
/// "Conditions").
const NUGGET_OVER_SHEET: f64 = 1.25;
/// Less pull than this part of the shear is not worth a word.
const PULL_COUNTS: f64 = 0.01;
/// From spot to spot, in diameters (table 8.5, "Range of validity").
const PITCH: [f64; 2] = [3.0, 8.0];

/// The sheets of a spot weld.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotSheet {
    /// The thinner and the thicker one, mm.
    pub thin: f64,
    pub thick: f64,
    /// Tensile strength of the thinner one, MPa.
    pub tensile: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Of the nugget, mm.
    pub diameter: f64,
}

/// What one spot carries, N.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpotForces {
    /// Along the sheets, and pulling them apart.
    pub shear: f64,
    pub pull: f64,
}

impl Spot {
    /// The nugget resistance welding usually gives in a sheet this thick
    /// (8.4(6)); tests of the own welds should show it (8.4(7)).
    pub fn usual(thin: f64) -> Spot {
        Spot {
            diameter: 5.0 * thin.max(0.0).sqrt(),
        }
    }

    /// The demands on one spot; `safety` is `gamma_M2`, 1.25 as recommended.
    pub fn judge(
        &self,
        sheet: &SpotSheet,
        forces: &SpotForces,
        safety: f64,
    ) -> Result<Vec<Verdict>, FastenError> {
        positive(self.diameter, "the diameter of a spot weld")?;
        let t = positive(sheet.thin, "the thickness of a sheet")?;
        check(
            sheet.thick >= t,
            "a second sheet not thinner than the first",
        )?;
        let strength = positive(sheet.tensile, "the tensile strength of a sheet")?
            / positive(safety, "the safety factor of a spot weld")?;
        let beside = self.beside(sheet) * strength;
        let nugget = self.nugget() * strength;
        let shear = beside.min(nugget);
        // Not of the clause: see the head of this file.
        let pull = 0.5 * nugget;
        let (acting, pulled) = (forces.shear.abs(), forces.pull.max(0.0));
        Ok(vec![
            Verdict::force("Sheet beside the spot", acting, beside),
            Verdict::force("Shear of the nugget", acting, nugget),
            Verdict::force("Sheets pulled apart", pulled, pull),
            Verdict::share("Both together", acting / shear + pulled / pull, 1.0),
        ])
    }

    /// The area that stands for the sheet as it tears or folds beside the
    /// nugget, mm²; the root wants the thickness in mm.
    fn beside(&self, sheet: &SpotSheet) -> f64 {
        let (d, t) = (self.diameter, sheet.thin);
        let area = 2.7 * t.sqrt() * d;
        if sheet.thick > 2.5 * t {
            area.min(0.7 * d * d).min(3.1 * t * d)
        } else {
            area
        }
    }

    /// The area of the nugget, mm².
    fn nugget(&self) -> f64 {
        PI / 4.0 * self.diameter * self.diameter
    }

    /// What of this spot the rules do not cover, or want to be looked at
    /// besides, in words.
    pub fn notes(&self, sheet: &SpotSheet, forces: &SpotForces) -> Vec<String> {
        let mut out = Vec::new();
        let [thin, thick] = MOST;
        // A measured thickness is not exact.
        let over = |value: f64, most: f64| value > most * (1.0 + 1e-6);
        if over(sheet.thin, thin) || over(sheet.thick, thick) {
            out.push(format!(
                "The sheets are {:.1} and {:.1} mm thick: the rules for spots end at {thin} mm for the thinner and {thick} mm for the thicker one",
                sheet.thin, sheet.thick
            ));
        }
        if forces.pull > PULL_COUNTS * forces.shear.abs() {
            out.push(
                "The rules give no strength of a spot against pulling the sheets apart: half of what its nugget carries in shear is assumed, and a straight line for both together. Test it where the pull matters"
                    .to_owned(),
            );
        }
        if self.nugget() < NUGGET_OVER_SHEET * self.beside(sheet) {
            out.push(
                "The nugget is not 1.25 times as strong as the sheet beside it: it may shear off before the sheet tears, without a warning"
                    .to_owned(),
            );
        }
        let usual = Spot::usual(sheet.thin).diameter;
        if over(self.diameter, usual) {
            out.push(format!(
                "A nugget of {:.1} mm is larger than the {usual:.1} mm that count for this sheet without tests",
                self.diameter
            ));
        }
        out
    }

    /// Said when a spot stands nearer to the next one or farther from it than
    /// the rules hold for.
    pub fn spacing_note(&self, places: &[DVec3]) -> Option<String> {
        let nearest = |i: usize| {
            let others = places.iter().enumerate().filter(|(k, _)| *k != i);
            others
                .map(|(_, p)| p.distance(places[i]))
                .fold(f64::INFINITY, f64::min)
        };
        let all = (0..places.len()).map(nearest).filter(|d| d.is_finite());
        let [least, most] = all.fold([f64::INFINITY, 0.0], |[a, b], d| [d.min(a), d.max(b)]);
        let [from, to] = PITCH.map(|p| p * self.diameter);
        let outside = least < from * (1.0 - 1e-6) || most > to * (1.0 + 1e-6);
        (least.is_finite() && outside).then(|| {
            format!("The rules for spots are for {from:.0} to {to:.0} mm from one to the next")
        })
    }
}
