// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bolt whose shank is pushed from the side, because friction does not hold
//! its parts: shear and pull together, and the edge of the hole it leans on, by
//! table 3.4 of EN 1993-1-8.
//!
//! The formulas were compared with the Design Manual for Structural Stainless
//! Steel (third edition, 6.2.3 and 6.2.4), which prints them, and with an open
//! table of the resistances of bolts; not with the standard itself.

use super::thread::{Strengths, Thread};
use crate::error::{not_negative, positive, FastenError};
use crate::verdict::Verdict;

/// `gamma_M2`, as recommended.
const SAFETY: f64 = 1.25;
/// `gamma_M3`: friction counts only when it holds so many times the shear.
pub(super) const RESERVE: f64 = 1.25;
/// What the thread stands in pull, as a part of the tensile strength.
const PULL: f64 = 0.9;
/// With shear the pull counts by this much less.
const BESIDE_SHEAR: f64 = 1.4;
/// A hole larger than a usual one holds so much less.
const WIDE_HOLE: f64 = 0.8;
/// The most `k1 alpha_b` counts in a lap of two plates with one row of bolts:
/// it bends, and the shank stands aslant in its hole (EN 1993-1-8, 3.6.1).
const ONLY_ROW: f64 = 1.5;

/// How the bolts of a joint stand across the force.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Row {
    /// In several rows, or the shank is cut twice.
    Several,
    /// All in one row, through two plates that lie on each other.
    Only,
    #[default]
    Unknown,
}

/// A plate a bolt goes through, about its hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub thickness: f64,
    /// The diameter of the hole.
    pub hole: f64,
    /// From the middle of the hole to the nearest edge of the plate, whatever
    /// way the shear goes, and to the middle of the nearest other hole.
    pub edge: f64,
    pub next: Option<f64>,
    /// Tensile strength, MPa; of stainless steel the reduced one, see
    /// [`Plate::reduced`].
    pub tensile: f64,
}

/// The usual clearance of a hole for a bolt: EN 1090-2, normal round holes.
fn usual_clearance(diameter: f64) -> f64 {
    match diameter {
        d if d <= 14.0 => 1.0,
        d if d <= 24.0 => 2.0,
        _ => 3.0,
    }
}

impl Plate {
    /// The strength that keeps the hole from growing much in a steel without
    /// a clear yield point: `0.5 fy + 0.6 fu`, at most `fu`.
    pub fn reduced(yielding: f64, tensile: f64) -> f64 {
        (0.5 * yielding + 0.6 * tensile).min(tensile)
    }

    /// The force of a shank its hole stands, N.
    pub fn holds(&self, diameter: f64, bolt: f64, row: Row) -> Result<f64, FastenError> {
        let most = match row {
            Row::Only => ONLY_ROW,
            Row::Several | Row::Unknown => f64::INFINITY,
        };
        let factor = self.factor(diameter, bolt)?.min(most);
        Ok(factor * self.tensile * diameter * self.thickness / SAFETY)
    }

    /// `k1 alpha_b`, less in a wide hole.
    fn factor(&self, diameter: f64, bolt: f64) -> Result<f64, FastenError> {
        positive(self.thickness, "the thickness of a plate")?;
        let hole = positive(self.hole, "the hole of a bolt")?;
        let edge = positive(self.edge, "the edge beside a hole")?;
        let tensile = positive(self.tensile, "the tensile strength of a plate")?;
        let next = self.next.unwrap_or(f64::INFINITY);
        let along = (edge / (3.0 * hole)).min(next / (3.0 * hole) - 0.25);
        let along = along.min(bolt / tensile).clamp(0.0, 1.0);
        let across = (2.8 * edge / hole - 1.7).min(1.4 * next / hole - 1.7);
        let across = across.clamp(0.0, 2.5);
        let wide = hole - diameter > usual_clearance(diameter) + 1e-6;
        let part = if wide { WIDE_HOLE } else { 1.0 };
        Ok(part * across * along)
    }
}

/// What the thread stands, N: the shear of one cut through it, and the pull.
pub fn thread_holds(thread: &Thread, strengths: &Strengths) -> Result<[f64; 2], FastenError> {
    let tensile = positive(strengths.counted, "the tensile strength of a bolt")?;
    let part = positive(strengths.sheared, "the shear strength of a bolt")?;
    let whole = tensile * thread.area() / SAFETY;
    Ok([part * whole, PULL * whole])
}

/// The demands on a shank that carries `shear` and that the loads pull with
/// `pull`, N. The preload is not in the pull: it goes as the shank gives way.
pub(super) fn judge(
    (thread, strengths): (&Thread, &Strengths),
    [shear, pull]: [f64; 2],
    (plates, row): (&[Option<Plate>; 2], Row),
) -> Result<Vec<Verdict>, FastenError> {
    let shear = not_negative(shear, "the shear of a bolt")?;
    let [cut, torn] = thread_holds(thread, strengths)?;
    let alone = pull.max(0.0) / torn;
    let both = shear / cut + alone / BESIDE_SHEAR;
    let mut out = vec![Verdict::share(
        "Shear and pull of the shank",
        both.max(alone),
        1.0,
    )];
    let mut least: Option<f64> = None;
    for plate in plates.iter().flatten() {
        let own = plate.holds(thread.diameter, strengths.counted, row)?;
        least = Some(least.map_or(own, |l| l.min(own)));
    }
    out.extend(least.map(|l| Verdict::force("The shank against its hole", shear, l)));
    Ok(out)
}

/// What the row of a bolt of this diameter and strength changes for the holes
/// of `plates`; `None` where another bound counts first.
pub(super) fn row_note(
    (diameter, bolt): (f64, f64),
    plates: &[Option<Plate>; 2],
    row: Row,
) -> Result<Option<String>, FastenError> {
    let mut most: f64 = 0.0;
    for plate in plates.iter().flatten() {
        most = kangal_field::larger(most, plate.factor(diameter, bolt)?);
    }
    if most <= ONLY_ROW {
        return Ok(None);
    }
    Ok(match row {
        Row::Several => None,
        Row::Only => Some(format!(
            "Its two plates are a lap with one row of bolts, which bends: their holes count with \
             at most {ONLY_ROW} times the tensile strength, not {most:.2} (EN 1993-1-8, 3.6.1). \
             The rule wants a washer under the head and under the nut"
        )),
        Row::Unknown => Some(format!(
            "A lap of two plates with only one row of bolts holds less than is judged here, and \
             whether this is one is not known: its holes then count with {ONLY_ROW} times the \
             tensile strength, not {most:.2} (EN 1993-1-8, 3.6.1)"
        )),
    })
}
