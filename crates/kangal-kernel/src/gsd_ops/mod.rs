// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface operations of Surface Design beyond the swept and
//! filled surfaces (docs/design/gsd-offset-extrapolate-blend.md):
//!
//! - [`offset_sheet`]: a sheet moved along its normal, face by face with
//!   its topology kept: a constant distance per face, or a face whose
//!   distance runs smoothly between the constant distances of its
//!   neighbours (Offset and Variable Offset), or every free-form
//!   face fitted only within a deviation (Rough Offset).
//! - [`extrapolate_sheet`] and [`extrapolate_curve`]: a surface grown past
//!   free edges, a curve past one of its ends, by a length or up to a
//!   plane or a surface, tangent or curvature continuous (Extrapolate).
//! - [`blend`]: the surface between two curves, each end of the blend
//!   point, tangent or curvature continuous with a support (Blend).
//! - [`analysis`]: the readings of the CAD analyses (draft angle per
//!   point, the curvatures of a surface), [`joints`]: how faces meet, and
//!   [`most_bent`]: where a body has its smallest radius, [`folds`]: where
//!   an offset cannot follow a sheet.
//! - [`curve_cutter`]: what cuts a sheet along a curve drawn on it.
//!
//! Every sheet an operation returns passes
//! [`check_sheet`](crate::check::check_sheet), every wire
//! [`check_wire`](crate::check::check_wire).

pub mod analysis;
mod blend;
mod blend_form;
mod blend_trim;
mod coupling;
mod curve_cutter;
mod cut_along;
mod cut_off;
mod extrapolate;
mod fit_curve;
pub mod folds;
mod inside;
pub mod joints;
pub mod most_bent;
mod moved_edge;
mod offset;
mod own_way;
mod place;
mod reach;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_blend_trim;
#[cfg(test)]
mod tests_curve_cutter;
#[cfg(test)]
mod tests_folds;
#[cfg(test)]
mod tests_joints;
#[cfg(test)]
mod tests_most_bent;
#[cfg(test)]
mod tests_run_on;
#[cfg(test)]
mod tests_up_to;

pub(crate) use blend::support_normal;
pub use blend::{blend, BlendError, BlendSide, BlendSpec, Continuity};
pub use blend_form::{BlendForm, Led};
pub use blend_trim::{blend_trimmed, BlendFace, TrimError, TrimmedBlend};
pub use curve_cutter::curve_cutter;
pub(crate) use cut_along::cut_along_from;
pub use cut_along::CutAlongError;
pub use cut_off::cut_off;
pub use extrapolate::{
    extrapolate_curve, extrapolate_sheet, Bending, ExtOrigin, ExtrapolateError, ExtrapolateSpec,
    Extrapolated, Extremities, Limit,
};
pub(crate) use fit_curve::fit_between;
pub use inside::inside;
pub(crate) use moved_edge::Rail;
pub(crate) use offset::SHARP;
pub use offset::{offset_sheet, offset_sheet_by, FaceOffset, OffsetSheet, SheetOffsetError};
pub use place::{gap_to, point_inside};

use crate::brep::{FaceId, Solid};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// The parameter box `[u0, u1] × [v0, v1]` of face `f`: the bounds of its
/// loops in the parameter plane of its surface; `None` when the loops
/// cannot be mapped (a loop around a pole) or bound no area.
pub(crate) fn face_box(solid: &Solid, f: FaceId) -> Option<[[f64; 2]; 2]> {
    let face = solid.faces.get(f)?;
    let samples = crate::uv::edge_samples(solid, crate::CIRCLE_SEGMENTS);
    let mut loops = Vec::with_capacity(face.loops.len());
    for l in &face.loops {
        loops.push(crate::uv::loop_uv(face, l, &samples).ok()?);
    }
    crate::uv::align_holes(&face.surface, &mut loops);
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for q in loops.iter().flatten() {
        lo = lo.min(q.uv);
        hi = hi.max(q.uv);
    }
    (lo.is_finite() && hi.is_finite() && hi.x > lo.x && hi.y > lo.y)
        .then_some([[lo.x, hi.x], [lo.y, hi.y]])
}

/// Does face `f` cover a whole period of its surface in some direction
/// (a full tube)? A fitted replacement of such a face would lose its seam.
pub(crate) fn whole_turn(surface: &Surface, b: [[f64; 2]; 2]) -> bool {
    let d = surface.domain();
    [d.u_period, d.v_period]
        .iter()
        .zip(b)
        .any(|(p, r)| p.is_some_and(|w| r[1] - r[0] >= w * (1.0 - 1e-6)))
}

/// The tolerance a fitted piece of geometry keeps to its target: well
/// inside the modelling tolerance, so neighbours meet within it.
pub(crate) const FIT: f64 = 0.1 * tol::LINEAR;

/// The normal curvature of `surface` at `uv` in the unit tangent direction
/// `w`, against the unit normal `n` (positive: the surface bends towards
/// `n` that way). `None` where the parameters are degenerate.
pub(crate) fn normal_curvature(surface: &Surface, uv: DVec2, n: DVec3, w: DVec3) -> Option<f64> {
    let [su, sv] = surface.d1(uv);
    let [suu, suv, svv] = surface.d2(uv);
    // w = a·Su + b·Sv by least squares in the tangent plane.
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = e * g - f * f;
    if !(det.abs() > 1e-24) {
        return None;
    }
    let (wu, wv) = (w.dot(su), w.dot(sv));
    let a = (g * wu - f * wv) / det;
    let b = (e * wv - f * wu) / det;
    let len2 = (su * a + sv * b).length_squared();
    if !(len2 > 1e-24) {
        return None;
    }
    let k = (a * a * suu.dot(n) + 2.0 * a * b * suv.dot(n) + b * b * svv.dot(n)) / len2;
    k.is_finite().then_some(k)
}
