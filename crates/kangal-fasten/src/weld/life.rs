// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of a seam that cracks from its root: the stresses in the throat
//! handed to `kangal-fatigue` as a field with one place for each place of the
//! seam. Design: `docs/design/fastening.md`, "Life of a seam".
//!
//! After EN 1993-1-9, chapter 5: across the seam the size of normal stress
//! and shear square to it counts together, the shear along it by itself, and
//! the damages of both add up. Compared with the text of EN 1993-1-9:2005:
//! table 8.5, details 3 and 8, for the classes, 8(3) for the sum. No partial
//! factor is applied.

use super::seam::Throat;
use crate::error::FastenError;
use glam::DVec3;
use kangal_fatigue::weld::{Acting, Weld};
use kangal_fatigue::{compute, FatigueCase, Loading, Measure, Strength};

/// The field has the stress across the seam along this direction, and the
/// shear along the seam on the plane across it.
pub const ACROSS: DVec3 = DVec3::X;
pub const ALONG: DVec3 = DVec3::Y;

/// The classes of a seam, for the stress across it and the shear along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamClasses {
    pub across: Weld,
    pub along: Weld,
}

impl Default for SeamClasses {
    /// A fillet or a butt weld without full penetration, cracking from its
    /// root: 36 across, 80 along (table 8.5, detail 3).
    fn default() -> Self {
        SeamClasses {
            across: Weld::new(36.0),
            along: Weld {
                acting: Acting::Shear,
                ..Weld::new(80.0)
            },
        }
    }
}

/// The life of each place of a seam.
#[derive(Clone, Debug, PartialEq)]
pub struct SeamLife {
    /// The damage after the wanted repeats, of both stresses together; from
    /// 1 on the seam has cracked.
    pub damage: Vec<f64>,
    /// How many repeats each place stands.
    pub life: Vec<f64>,
    /// The place with the most damage.
    pub place: usize,
}

/// The stresses of a seam as tensors, for any study of fatigue: the class
/// across the seam goes with [`Measure::Direction`] of [`ACROSS`], the one
/// along it with [`Measure::ShearAlong`]. The sign is that of the stress
/// across the throat, or of the shear where that is larger.
pub fn stresses_of(throats: &[Throat]) -> Vec<[f64; 6]> {
    let tensor = |t: &Throat| {
        let through = t.normal + t.bending.abs().copysign(t.normal);
        let sign = if through.abs() >= t.across.abs() {
            through
        } else {
            t.across
        };
        let across = through.hypot(t.across).copysign(sign);
        [across, 0.0, 0.0, 0.0, 0.0, t.along]
    };
    throats.iter().map(tensor).collect()
}

/// The life of a seam whose forces come and go as `loading` says.
pub fn seam_life(
    throats: &[Throat],
    classes: &SeamClasses,
    loading: &Loading,
    wanted: f64,
) -> Result<SeamLife, FastenError> {
    let field = stresses_of(throats);
    let one = |weld: &Weld, measure: Measure| {
        let mut case =
            FatigueCase::new(&field, loading.clone(), Strength::Stress(weld.strength()?));
        case.measure = measure;
        case.wanted = wanted;
        compute(&case, &mut |_| true)
    };
    let across = one(&classes.across, Measure::Direction(ACROSS))?;
    let along = Measure::ShearAlong {
        across: ACROSS,
        along: ALONG,
    };
    let along = one(&classes.along, along)?;
    let damage: Vec<f64> = (across.damage.iter().zip(&along.damage))
        .map(|(a, b)| a + b)
        .collect();
    let place = (0..damage.len())
        .max_by(|a, b| damage[*a].total_cmp(&damage[*b]))
        .unwrap_or(0);
    Ok(SeamLife {
        life: damage.iter().map(|d| wanted / d).collect(),
        damage,
        place,
    })
}
