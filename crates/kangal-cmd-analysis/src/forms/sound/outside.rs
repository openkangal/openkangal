// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of a part as triangles for the sound outside it, with the size its
//! waves need as far as the integral equation stays small.

use super::room::Enclosed;
use crate::analysis::{FormValues, Weight};
use glam::DVec3;
use kangal_analysis::sound::skin_mesh;
use kangal_analysis::AnalysisError;
use kangal_kernel::brep::FaceId;
use kangal_sound::radiation::{Skin, Surface, GOOD, LEAST};
use kangal_sound::Medium;

/// Triangles beyond which the equation cannot be solved.
const TOO_MANY: usize = 40_000;
/// The longest edge of a triangle over the size asked for.
const LONGEST: f64 = 1.6;
/// The size of a skin whose waves are very long, as a part of its radius.
const COARSEST: f64 = 0.35;

/// What the size of the triangles goes by.
pub(super) struct Wanted {
    /// Asked for by the user, mm; 0: by itself.
    pub(super) size: f64,
    /// Hz and mm/s.
    pub(super) highest: f64,
    pub(super) speed: f64,
    /// Not more triangles than about this unless the user gives their size.
    pub(super) most: f64,
}

pub(super) fn middle(part: &Enclosed) -> DVec3 {
    let drawn = kangal_kernel::tess::tessellate(&part.solid);
    let (low, high) = drawn.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
    0.5 * (low + high)
}

/// The triangles on the `on` faces, and the face of each.
pub(super) fn surface(
    part: &Enclosed,
    wanted: &Wanted,
    on: &dyn Fn(FaceId) -> bool,
    stopped: fn() -> bool,
) -> Result<(Surface, Vec<FaceId>), AnalysisError> {
    let size = if wanted.size > 0.0 {
        wanted.size
    } else {
        let drawn = kangal_kernel::tess::tessellate(&part.solid);
        let area: f64 = (drawn.tris.iter())
            .map(|t| 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length())
            .sum();
        let (low, high) = drawn.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
        let wave = wanted.speed / (GOOD * wanted.highest) / LONGEST;
        // An even triangle of this size has 0.433 of its square.
        let least = (area / (0.433 * wanted.most)).sqrt();
        let most = COARSEST * 0.5 * (high - low).length();
        wave.min(most).max(least)
    };
    let made = skin_mesh(&part.solid, size, on, stopped)?;
    let count = made.0.triangles.len();
    if count > TOO_MANY {
        return Err(AnalysisError::Condition(format!(
            "the skin has {count} triangles, more than the {TOO_MANY} the equation of the outside \
             can take: give larger elements"
        )));
    }
    Ok(made)
}

/// Up to which frequency a skin is good, and still rough, Hz.
pub(super) fn carries(skin: &Skin, medium: &Medium) -> [f64; 2] {
    [GOOD, LEAST].map(|n| medium.speed / (n * skin.longest))
}

/// Says whether it carries what was asked for up to `highest`.
pub(super) fn say(out: FormValues, [good, rough]: [f64; 2], highest: f64) -> FormValues {
    let (weight, end) = if highest <= good * (1.0 + 1e-9) {
        (Weight::Good, "which holds the whole sweep.".to_owned())
    } else if highest <= rough {
        let end = format!("the sweep goes up to {highest:.0} Hz: what lies above is rough.");
        (Weight::Warning, end)
    } else {
        let end = format!(
            "the sweep goes up to {highest:.0} Hz: do not trust what lies above {rough:.0} Hz. \
             Give smaller elements or a lower highest frequency."
        );
        (Weight::Critical, end)
    };
    let text = format!("The skin is fine enough up to {good:.0} Hz, {end}");
    out.number("good_up_to", good).say(weight, text)
}
