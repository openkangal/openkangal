// SPDX-License-Identifier: AGPL-3.0-or-later
//! The hole's values as the tool is built with them, and the parts of the tool
//! that the options of docs/design/hole-extras.md add: the flat round the
//! mouth and the recess at the far end.

use super::{bottom, positive, CAP};
use crate::body::{self, Body, Failure};
use crate::doc::{Document, FarHead, FeatureId, Hole, HoleType, LimitType};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::Operation;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::profile::{Loop, Region};
use kangal_kernel::revolve::revolve;
use kangal_kernel::tol;
use std::borrow::Cow;
use std::f64::consts::{PI, TAU};

/// The wall round the flat cleared at the mouth, and the flat.
pub const FLAT_WALL: ElementId = ElementId(5);
pub const FLAT: ElementId = ElementId(6);
/// The recess at the far end: its wall or cone, and its shoulder.
pub const FAR_WALL: ElementId = ElementId(7);
pub const FAR_FLOOR: ElementId = ElementId(8);
/// The end of that recess on the far face (`EndCap`).
const FAR_CAP: ElementId = ElementId(2);

/// The play that applies to `hole` in `doc`: `[hole, recesses]`. A thread, a
/// tolerance and a taper are made to size.
pub fn play(doc: &Document, hole: &Hole) -> [f64; 2] {
    let play = doc.state.hole_rules.play.filter(|c| c.is_finite());
    let play = play.unwrap_or(0.0);
    [if has_play(hole) { play } else { 0.0 }, play]
}

/// Is the diameter of `hole` cut with the play of the part?
pub fn has_play(hole: &Hole) -> bool {
    !hole.thread.threaded && hole.tolerance.is_none() && hole.kind != HoleType::Tapered
}

/// `hole` with the diameters and the depth of its head as they are cut: the
/// play of the part, and the head under the face.
pub(super) fn as_cut<'a>(doc: &Document, hole: &'a Hole) -> Result<Cow<'a, Hole>, Failure> {
    let [play, wide] = play(doc, hole);
    let under = hole.more.under.unwrap_or(0.0);
    if play == 0.0 && wide == 0.0 && under == 0.0 {
        return Ok(Cow::Borrowed(hole));
    }
    let mut out = hole.clone();
    out.diameter += play;
    if out.kind.has_head_diameter() {
        out.head_diameter += wide;
        if !(under.is_finite() && under >= 0.0) {
            return Err("err_hole_under".into());
        }
        if under > 0.0 {
            match out.kind {
                // The cone begins below a cylinder as wide as the head.
                HoleType::Countersunk => {
                    out.kind = HoleType::Counterdrilled;
                    out.head_depth = under;
                }
                _ => out.head_depth += under,
            }
        }
    }
    if let Some(far) = &mut out.more.far {
        *far.diameter_mut() += wide;
    }
    Ok(Cow::Owned(out))
}

/// Places round the rim the ground is tried at.
const PLACES: usize = 64;

/// The lowest and the highest ground within `radius` of `origin`, as depths
/// along `dir` (unit): the lowest is where a flat square to `dir` leaves no
/// ridge. Tried on the rim, half way in and in the middle; the lowest place of
/// the rim is searched on.
pub(super) fn ground(
    body: &Body,
    origin: DVec3,
    dir: DVec3,
    radius: f64,
) -> Result<[f64; 2], Failure> {
    let (lo, hi) = body::room(&body.solid).ok_or("err_hole_no_body")?;
    let far = lo.distance(origin).max(hi.distance(origin)) + lo.distance(hi);
    let x = dir.any_orthonormal_vector();
    let y = dir.cross(x);
    // The surface nearest to the plane of the hole, going into the material.
    let at = |r: f64, angle: f64| -> Option<f64> {
        let from = origin + (x * angle.cos() + y * angle.sin()) * r - dir * far;
        let ways = bottom::inside(&body.solid, from, dir, 2.0 * far)?;
        let depths = ways.iter().map(|w| w[0] - far);
        depths.min_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    // Where the hole runs out of the material at its point, the next ground
    // that way is the far side of the part: the hole would come in there.
    let from = origin - dir * far;
    let at_point = bottom::inside(&body.solid, from, dir, 2.0 * far).unwrap_or_default();
    let is_here = |t: f64| (t - far).abs() <= 1e-6 * far;
    if at_point.iter().any(|w| is_here(w[1])) && !at_point.iter().any(|w| is_here(w[0])) {
        return Err("err_hole_flat_outward".into());
    }
    let step = TAU / PLACES as f64;
    let rim: Vec<(f64, f64)> = (0..PLACES)
        .map(|k| k as f64 * step)
        .filter_map(|a| Some((a, at(radius, a)?)))
        .collect();
    let inner = (0..PLACES)
        .step_by(8)
        .map(|k| at(radius / 2.0, k as f64 * step))
        .chain([at(0.0, 0.0)]);
    let inner: Vec<f64> = inner.flatten().collect();
    let all = || rim.iter().map(|p| p.1).chain(inner.iter().copied());
    let high = all().fold(f64::INFINITY, f64::min);
    let mut low = all().fold(f64::NEG_INFINITY, f64::max);
    if !(high.is_finite() && low.is_finite()) {
        return Err("err_hole_flat_ground".into());
    }
    if let Some(&(mut middle, _)) = rim.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
        let mut reach = step;
        for _ in 0..30 {
            reach /= 2.0;
            for a in [middle - reach, middle + reach] {
                if let Some(t) = at(radius, a).filter(|t| *t > low) {
                    (low, middle) = (t, a);
                }
            }
        }
    }
    Ok([low, high])
}

/// Puts the cylinder that clears the ground to the flat (at depth 0) in front
/// of the meridian `corners`: `radius` wide, `above` high.
pub(super) fn clear_ground(
    corners: &mut Vec<(DVec2, Role, ElementId)>,
    radius: f64,
    above: f64,
) -> Result<(), Failure> {
    let top = corners.get(1).map_or(0.0, |c| c.0.x);
    if !(radius.is_finite() && radius > top + tol::LINEAR) {
        return Err("err_hole_flat_diameter".into());
    }
    corners[0].0.y = -above;
    let wall = (DVec2::new(radius, -above), Role::Side, FLAT_WALL);
    let floor = (DVec2::new(radius, 0.0), Role::Side, FLAT);
    corners.splice(1..1, [wall, floor]);
    Ok(())
}

/// `tool` with the recess `far` of `hole` where its axis leaves the material:
/// `at` along the y of `frame`, the plane of the meridian. `square`: the far
/// face is square to the axis there.
#[allow(clippy::too_many_arguments)]
pub(super) fn with_far_head(
    doc: &Document,
    hole: &Hole,
    far: &FarHead,
    tool: Body,
    frame: Plane,
    (at, square): (f64, bool),
    feature: FeatureId,
) -> Result<Body, Failure> {
    if hole.limit.kind == LimitType::Dimension {
        return Err("err_hole_far_blind".into());
    }
    let r = hole.diameter / 2.0;
    let wide = far.diameter() / 2.0;
    if !(wide.is_finite() && wide > r + tol::LINEAR) {
        return Err("err_hole_far_diameter".into());
    }
    let p = DVec2::new;
    // Out of the far face by the recess's radius, where that is not square to
    // the axis: it leaves no lip.
    let out = at + if square { 0.0 } else { wide };
    let (depth, points) = match *far {
        FarHead::Bore { depth, .. } => {
            if !positive(depth) {
                return Err("err_hole_far_depth".into());
            }
            let from = at - depth;
            let points = vec![p(0.0, from), p(wide, from), p(wide, out), p(0.0, out)];
            (depth, points)
        }
        FarHead::Sink { angle, .. } => {
            if !(angle.is_finite() && angle > 1e-6 && angle < PI - 1e-6) {
                return Err("err_hole_head_angle".into());
            }
            let slope = (angle / 2.0).tan();
            // From inside the hole, so that the cone crosses its wall.
            let from = at - (wide - r / 2.0) / slope;
            let mut points = vec![p(0.0, from), p(r / 2.0, from), p(wide, at)];
            if out > at {
                points.push(p(wide, out));
            }
            points.push(p(0.0, out));
            ((wide - r) / slope, points)
        }
    };
    if at - depth <= head_depth(hole) + tol::LINEAR {
        return Err("err_hole_far_depth".into());
    }
    // The names of the curves in their order; the last one runs up the axis.
    let mut names = vec![(Role::Side, FAR_FLOOR)];
    names.resize(points.len() - 2, (Role::Side, FAR_WALL));
    names.resize(points.len(), (Role::EndCap, FAR_CAP));
    let region = Region {
        outer: Loop::polygon(points.clone(), (0..points.len()).collect()),
        holes: Vec::new(),
    };
    let (solid, tags) = revolve(&frame, &[region], DVec2::ZERO, DVec2::Y, TAU)
        .map_err(|_| Failure::from("err_bool_result"))?;
    let faces = tags.iter().map(|tag| {
        let (role, element) = match tag {
            FaceTag::Side { curve } => names[*curve],
            FaceTag::StartCap { .. } | FaceTag::EndCap { .. } => (Role::StartCap, CAP),
        };
        FaceName::new(feature, role, element, 0)
    });
    let mut faces: Vec<FaceName> = faces.collect();
    body::number_pieces(&solid, &mut faces);
    let recess = Body::new(solid, faces);
    body::combine(doc, Operation::Unite, &tool, &recess)?.ok_or_else(|| "err_bool_result".into())
}

/// How deep the head at the near end goes.
fn head_depth(hole: &Hole) -> f64 {
    let cone = || (hole.head_diameter - hole.diameter) / 2.0 / (hole.head_angle / 2.0).tan();
    match hole.kind {
        HoleType::Simple | HoleType::Tapered => 0.0,
        HoleType::Counterbored => hole.head_depth,
        HoleType::Countersunk => cone(),
        HoleType::Counterdrilled => hole.head_depth + cone(),
    }
}
