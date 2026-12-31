// SPDX-License-Identifier: AGPL-3.0-or-later
//! Merge ends of a thin revolution (Thin Shaft / Thin Groove with
//! Merge ends, docs/design/revolve.md §7): an open end of a thickened
//! profile carried on, straight along its tangent in the profile's plane,
//! and revolved like the profile, up to the material.
//!
//! The square end is drawn out far past the body (never across the axis)
//! and revolved. For a shaft the part of that extension in the air the body
//! closes off is kept ([`crate::stiffener::fill`]): the wall runs on until
//! it meets the material. For a groove the part of the extension inside the
//! body that touches the end is kept: the groove runs on until it leaves
//! the material.

use crate::boolean::{intersect, BooleanResult, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::geom::Plane;
use crate::prism::FaceTag;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::{revolve, RevolveError};
use crate::stiffener::{fill, FillError, FillFace};
use crate::tol;
use crate::up_to::lumps_of;
use glam::{DQuat, DVec2, DVec3};

/// Where a face of a merged end comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergedFace {
    /// A face (or a piece of one) of the extension, tagged as a
    /// revolution's faces: `Side { curve: 0 }` is the end itself, 1 the
    /// right side, 2 the far end, 3 the left side.
    Extension(FaceTag),
    /// A face (or a piece of one) of the body.
    Body(FaceId),
}

/// The extension of a merged end. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct MergedEnd {
    pub solid: Solid,
    /// Where every face of `solid` comes from (same indices).
    pub faces: Vec<MergedFace>,
}

/// Why an end cannot be merged.
#[derive(Clone, Debug, PartialEq)]
pub enum MergeError {
    /// The end, carried on, meets no material (a shaft) or the extension
    /// runs through the material and out to nowhere.
    NoMaterialAhead,
    /// The extension cannot be revolved.
    Revolve(RevolveError),
    /// A boolean or fill step failed.
    Unsupported(&'static str),
    /// The result failed the checker (a bug; never returned as a solid).
    InvalidResult(Vec<Defect>),
}

impl std::fmt::Display for MergeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MergeError::NoMaterialAhead => write!(f, "no material ahead of the end"),
            MergeError::Revolve(e) => write!(f, "the extension cannot be revolved: {e}"),
            MergeError::Unsupported(what) => write!(f, "not supported: {what}"),
            MergeError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for MergeError {}

fn failed(_: impl std::fmt::Debug) -> MergeError {
    MergeError::Unsupported("the end cannot be carried on to the material")
}

/// The extension of the open end from `left` to `right` (the square end of
/// a thickened profile, in the frame of `plane`), carried on along the unit
/// `out` and revolved like the profile: about the axis through
/// `axis_origin` along `axis_dir` by `angle` (as [`revolve`] takes them),
/// up to `body`. `adds` for a shaft (the extension stops where it meets the
/// material), not for a groove (it stops where it leaves it). `None` when
/// there is nothing to add: a shaft end already in the material, a groove
/// end already in the air, an end that runs into the axis at once.
#[allow(clippy::too_many_arguments)]
pub fn merged_end(
    plane: &Plane,
    left: DVec2,
    right: DVec2,
    out: DVec2,
    axis_origin: DVec2,
    axis_dir: DVec2,
    angle: f64,
    body: &Solid,
    adds: bool,
) -> Result<Option<MergedEnd>, MergeError> {
    let Some((lo, hi)) = body
        .vertices
        .iter()
        .fold(None, |b: Option<(DVec3, DVec3)>, &p| {
            Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
        })
    else {
        return Ok(None);
    };
    let out = out
        .try_normalize()
        .ok_or(MergeError::Unsupported("no end direction"))?;
    let axis = axis_dir
        .try_normalize()
        .ok_or(MergeError::Revolve(RevolveError::BadAxis))?;
    let mid = (left + right) / 2.0;
    let start = plane.point(mid, 0.0);
    let mut length = 2.0 * (hi - lo).length() + 2.0 * start.distance((lo + hi) / 2.0) + 10.0;
    // Never across the axis: the end stops where its first corner reaches
    // it (touching the axis is allowed).
    let n = axis.perp();
    let side = |q: DVec2| (q - axis_origin).dot(n);
    let sign = if side(left).abs() >= side(right).abs() {
        side(left).signum()
    } else {
        side(right).signum()
    };
    let rate = out.dot(n) * sign;
    if rate < 0.0 {
        for c in [left, right] {
            length = length.min((side(c) * sign).max(0.0) / -rate);
        }
    }
    if length <= tol::LINEAR {
        return Ok(None);
    }
    let (fl, fr) = (left + out * length, right + out * length);
    let curves = vec![
        Curve2::Line { a: left, b: right },
        Curve2::Line { a: right, b: fr },
        Curve2::Line { a: fr, b: fl },
        Curve2::Line { a: fl, b: left },
    ];
    let region = regions(&find_loops(&curves, tol::LINEAR));
    let (ext, tags) =
        revolve(plane, &region, axis_origin, axis_dir, angle).map_err(MergeError::Revolve)?;
    // A point inside the end face: its middle, half way round.
    let pivot = plane.point(axis_origin, 0.0);
    let z = (plane.x * axis.x + plane.y * axis.y).normalize();
    let anchor = pivot + DQuat::from_axis_angle(z, angle / 2.0) * (start - pivot);
    let is_end = |t: &FaceTag| matches!(t, FaceTag::Side { curve: 0 });
    if adds {
        let far: Vec<bool> = tags
            .iter()
            .map(|t| matches!(t, FaceTag::Side { curve: 2 }))
            .collect();
        return match fill(&ext, &far, &[anchor], body) {
            Ok(filled) => Ok(Some(MergedEnd {
                faces: filled
                    .faces
                    .iter()
                    .map(|f| match *f {
                        FillFace::Tool(i) => MergedFace::Extension(tags[i].clone()),
                        FillFace::Body(i) => MergedFace::Body(i),
                    })
                    .collect(),
                solid: filled.solid,
            })),
            // The end lies in the material already, or the extension meets
            // none at all.
            Err(FillError::NoMaterial | FillError::StartsInMaterial) => {
                match intersect(&ext, body).map_err(failed)? {
                    BooleanResult::Empty => Err(MergeError::NoMaterialAhead),
                    BooleanResult::Solid { .. } => Ok(None),
                }
            }
            Err(FillError::Through) => Err(MergeError::NoMaterialAhead),
            Err(e) => Err(failed(e)),
        };
    }
    let (inside, history) = match intersect(&ext, body).map_err(failed)? {
        BooleanResult::Solid { solid, history } => (solid, history),
        BooleanResult::Empty => return Ok(None),
    };
    // The lumps that touch the end: a face of theirs comes from it.
    let keep: Vec<usize> = (0..inside.lumps.len())
        .filter(|&l| {
            inside.lumps[l]
                .shells
                .iter()
                .flat_map(|&sh| inside.shells[sh].faces.iter().copied())
                .any(|f| {
                    let source = history.faces[f].source;
                    matches!(source.operand, Operand::A) && is_end(&tags[source.face])
                })
        })
        .collect();
    if keep.is_empty() {
        return Ok(None);
    }
    let (solid, map) = lumps_of(&inside, &keep);
    check_solid(&solid).map_err(MergeError::InvalidResult)?;
    let faces = map
        .iter()
        .map(|&f| {
            let source = history.faces[f].source;
            match source.operand {
                Operand::A => MergedFace::Extension(tags[source.face].clone()),
                Operand::B => MergedFace::Body(source.face),
            }
        })
        .collect();
    Ok(Some(MergedEnd { solid, faces }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::measure::solid_properties;
    use crate::primitive::make_box;
    use std::f64::consts::TAU;

    fn box_solid(lo: DVec3, hi: DVec3) -> Solid {
        let frame = Frame {
            origin: lo,
            ..Frame::WORLD
        };
        let d = hi - lo;
        make_box(&frame, d.x, d.y, d.z).unwrap()
    }

    fn volume(s: &Solid) -> f64 {
        solid_properties(s).expect("measurable").volume
    }

    /// A wall end 2 mm thick at r 10..12 running up along the axis (y) from
    /// h 0, carried on up to a block whose underside is at y 5.
    #[test]
    fn a_shaft_end_runs_on_up_to_the_material() {
        let block = box_solid(DVec3::new(-30.0, 5.0, -30.0), DVec3::new(30.0, 10.0, 30.0));
        let merged = merged_end(
            &Plane::XY,
            DVec2::new(10.0, 0.0),
            DVec2::new(12.0, 0.0),
            DVec2::Y,
            DVec2::ZERO,
            DVec2::Y,
            TAU,
            &block,
            true,
        )
        .unwrap()
        .expect("an extension");
        check_solid(&merged.solid).unwrap();
        // A ring 10..12 mm, 5 mm high.
        let v = volume(&merged.solid);
        let exact = std::f64::consts::PI * (144.0 - 100.0) * 5.0;
        assert!((v - exact).abs() < 1e-6 * exact, "{v} vs {exact}");
    }

    /// A groove end inside the block runs on until it leaves it.
    #[test]
    fn a_groove_end_runs_on_out_of_the_material() {
        let block = box_solid(DVec3::new(-30.0, 0.0, -30.0), DVec3::new(30.0, 10.0, 30.0));
        let merged = merged_end(
            &Plane::XY,
            DVec2::new(10.0, 4.0),
            DVec2::new(12.0, 4.0),
            DVec2::Y,
            DVec2::ZERO,
            DVec2::Y,
            TAU,
            &block,
            false,
        )
        .unwrap()
        .expect("an extension");
        let v = volume(&merged.solid);
        let exact = std::f64::consts::PI * (144.0 - 100.0) * 6.0;
        assert!((v - exact).abs() < 1e-6 * exact, "{v} vs {exact}");
    }

    /// An end heading for the axis stops at it; with no material in the
    /// way it is refused.
    #[test]
    fn an_end_with_no_material_ahead_is_refused() {
        let block = box_solid(DVec3::new(50.0, 0.0, -5.0), DVec3::new(60.0, 10.0, 5.0));
        let r = merged_end(
            &Plane::XY,
            DVec2::new(10.0, 0.0),
            DVec2::new(12.0, 0.0),
            DVec2::new(0.0, -1.0),
            DVec2::ZERO,
            DVec2::Y,
            TAU,
            &block,
            true,
        );
        assert_eq!(r, Err(MergeError::NoMaterialAhead));
    }
}
