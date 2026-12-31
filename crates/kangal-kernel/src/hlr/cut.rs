// SPDX-License-Identifier: AGPL-3.0-or-later
//! Section views: the solids cut by the view plane with the boolean
//! subtraction of a half-space box on the eye's side.

use super::{HlrError, ViewFrame};
use crate::boolean::{subtract, BooleanResult, History, Operand};
use crate::brep::Solid;
use crate::geom::{Frame, Plane};
use crate::primitive::make_box;
use crate::surface::Surface;
use crate::uv::{edge_samples, loop_points};
use glam::{DVec2, DVec3};

/// Segments per full turn of the hatch loops' curved edges.
const LOOP_SEGMENTS: usize = 256;

/// What is left of `solid` beyond the view plane (`None`: nothing), and its
/// cut faces as view-plane loops (outer loop counter-clockwise first, then
/// the holes clockwise).
pub(super) fn cut(
    solid: &Solid,
    index: usize,
    frame: &ViewFrame,
) -> Result<(Option<Solid>, Vec<Vec<Vec<DVec2>>>), HlrError> {
    let look = frame.look();
    let cutter = half_space(solid, frame).ok_or(HlrError::Cut(index))?;
    let (rest, history) = match subtract(solid, &cutter) {
        Ok(BooleanResult::Empty) => return Ok((None, Vec::new())),
        Ok(BooleanResult::Solid { solid, history }) => (solid, history),
        Err(_) => return Err(HlrError::Cut(index)),
    };
    let faces = face_loops(&rest, &history, frame, |pl| {
        pl.normal().dot(look).abs() > 1.0 - 1e-9
            && (pl.origin - frame.origin).dot(look).abs() < 1e-6
    });
    Ok((Some(rest), faces))
}

/// The faces of `rest` that the cutter of `history` left on a plane `on`
/// takes, as view-plane loops of `frame` (outer loop counter-clockwise
/// first, then the holes clockwise).
pub(super) fn face_loops(
    rest: &Solid,
    history: &History,
    frame: &ViewFrame,
    on: impl Fn(&Plane) -> bool,
) -> Vec<Vec<Vec<DVec2>>> {
    let samples = edge_samples(rest, LOOP_SEGMENTS);
    let mut faces = Vec::new();
    for (fi, f) in rest.faces.iter().enumerate() {
        let from_box = history
            .faces
            .get(fi)
            .is_some_and(|o| o.source.operand == Operand::B);
        let on_plane = match &f.surface {
            Surface::Plane(pl) => on(pl),
            _ => false,
        };
        if !(from_box && on_plane) {
            continue;
        }
        let mut loops: Vec<Vec<DVec2>> = f
            .loops
            .iter()
            .map(|lp| {
                loop_points(lp, &samples)
                    .into_iter()
                    .map(|p| frame.to_plane(p))
                    .collect()
            })
            .collect();
        for (k, lp) in loops.iter_mut().enumerate() {
            let ccw = area(lp) > 0.0;
            if ccw != (k == 0) {
                lp.reverse();
            }
        }
        if !loops.is_empty() && loops[0].len() >= 3 {
            faces.push(loops);
        }
    }
    faces
}

/// How far (relative to the size of the solids) a section plane is moved
/// onto a vertex or an axis it nearly holds.
const SNAP: f64 = 1e-5;

/// `frame` moved along its line of sight onto the nearest vertex, or axis
/// of a cylinder or cone lying parallel to the plane, of `solids` when one
/// is within [`SNAP`] of their size. A cut line clicked on the sheet lands
/// a hair off the centre line it was meant for: the plane then passes a
/// few micrometres from edges, axes and lines where faces touch (a boss as
/// wide as its base), which the boolean cannot tell apart from them. On
/// them, it cuts cleanly; the move is far below what a drawing shows, and
/// it does not change the view-plane coordinates.
pub(super) fn snapped(solids: &[&Solid], frame: &ViewFrame) -> ViewFrame {
    let look = frame.look();
    let level = |p: DVec3| (p - frame.origin).dot(look);
    let mut levels = Vec::new();
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for s in solids {
        for &v in &s.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
            levels.push(level(v));
        }
        for f in &s.faces {
            let axis = match &f.surface {
                Surface::Cylinder(c) => Some(c.frame),
                Surface::Cone(c) => Some(c.frame),
                _ => None,
            };
            if let Some(a) = axis {
                if a.z.dot(look).abs() <= 1e-9 {
                    levels.push(level(a.origin));
                }
            }
        }
    }
    if !lo.is_finite() {
        return *frame;
    }
    let reach = SNAP * (hi - lo).length().max(1.0);
    let best = levels
        .into_iter()
        .filter(|d| d.abs() <= reach)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()));
    match best {
        Some(d) if d != 0.0 => ViewFrame {
            origin: frame.origin + look * d,
            ..*frame
        },
        _ => *frame,
    }
}

/// Signed area (counter-clockwise positive).
pub(super) fn area(lp: &[DVec2]) -> f64 {
    let n = lp.len();
    (0..n).map(|i| lp[i].perp_dot(lp[(i + 1) % n])).sum::<f64>() / 2.0
}

/// Further than anything of `solid` is from `p`.
pub(super) fn reach(solid: &Solid, p: DVec3) -> f64 {
    let middles = (solid.edges.iter())
        .flat_map(|e| (0..=8).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0)));
    let points = solid.vertices.iter().copied().chain(middles);
    // Curved faces bulge past their edges by at most their size.
    2.0 * points.map(|q| q.distance(p)).fold(0.0, f64::max) + 10.0
}

/// A box holding everything of the solid on the eye's side of the view
/// plane, one face on the plane.
fn half_space(solid: &Solid, frame: &ViewFrame) -> Option<Solid> {
    let mut lo = frame.origin;
    let mut hi = frame.origin;
    let mut add = |p: DVec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for &v in &solid.vertices {
        add(v);
    }
    for e in &solid.edges {
        for k in 0..=8 {
            add(e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0));
        }
    }
    // Curved faces bulge past their edges by at most their size; the
    // margin covers that.
    let size = 2.0 * (hi - lo).length() + 10.0;
    let up = -frame.look();
    let f = Frame::new(frame.origin, up, frame.x)?;
    let f = Frame {
        origin: frame.origin - f.x * size - f.y * size,
        ..f
    };
    make_box(&f, 2.0 * size, 2.0 * size, size).ok()
}
