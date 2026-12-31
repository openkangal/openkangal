// SPDX-License-Identifier: AGPL-3.0-or-later
//! A section whose plane lies in a face of the body (docs/design/wireframe.md,
//! "Trimmed sections").
//!
//! The plane holds that face as a whole, so what bounds the section there is the
//! rim of the face. Where the body goes on beyond the rim, as below the step of
//! an L, the rim lies in the middle of the section and is no outline: left in,
//! it would divide the outline and the pieces would not close.

use super::{Patch, Piece, Side, Target};
use crate::boolean::point_in_solid;
use crate::brep::{BodyKind, Solid};
use crate::tol;
use glam::DVec3;

/// How far (mm) beside a piece the body is looked for.
const BESIDE: f64 = 1e-3;

/// A face of a body that lies in the plane it is cut by.
pub(super) struct Held<'a> {
    solid: &'a Solid,
    /// The normal of the plane.
    normal: DVec3,
    /// Which of the faces cut it is.
    pub face: usize,
}

/// The face number `face` of `faces`, which lies in the surface of `other`.
/// `None` when that is no whole plane, or when `faces` are not all the faces of
/// a solid: there every piece is wanted.
pub(super) fn held<'a>(faces: &[Target<'a>], face: usize, other: &Target) -> Option<Held<'a>> {
    let (Target::Face(solid, _), Target::Plane(plane)) = (faces[face], other) else {
        return None;
    };
    let same = |t: &&Target| matches!(t, Target::Face(s, _) if std::ptr::eq(*s, solid));
    let whole = faces.iter().filter(same).count() >= solid.faces.len();
    (whole && solid.kind() == Some(BodyKind::Solid)).then(|| Held {
        solid,
        normal: plane.normal(),
        face,
    })
}

/// The parts of `piece`, cut out of a face of the solid `of`, that bound the
/// section: those with the body on both sides are left out. `held` are the faces
/// in the plane, `patches` those of all the faces cut.
pub(super) fn outline(piece: Piece, of: &Solid, held: &[Held], patches: &[Patch]) -> Vec<Piece> {
    let mine = || held.iter().filter(move |h| std::ptr::eq(h.solid, of));
    let Some(normal) = mine().next().map(|h| h.normal) else {
        return vec![piece];
    };
    let (curve, [t0, t1]) = piece;
    let mut ts = vec![t0, t1];
    for corner in mine().flat_map(|h| &patches[h.face].corners) {
        let t = curve.project_in(*corner, t0, t1);
        let p = curve.eval(t);
        let inside = [t0, t1]
            .iter()
            .all(|&e| curve.eval(e).distance(p) > tol::LINEAR);
        if inside && p.distance(*corner) <= tol::LINEAR {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    let body_at = |p: DVec3| {
        mine().any(|h| patches[h.face].side(p) != Side::Out) || point_in_solid(of, p) == Some(true)
    };
    let within = |a: f64, b: f64| {
        let m = 0.5 * (a + b);
        let p = curve.eval(m);
        let reach = p.distance(curve.eval(a)).min(p.distance(curve.eval(b)));
        let step = BESIDE.min(0.1 * reach).max(10.0 * tol::LINEAR);
        let across = normal.cross(curve.d1(m)).normalize_or_zero() * step;
        body_at(p + across) && body_at(p - across)
    };
    let mut out: Vec<[f64; 2]> = Vec::new();
    for w in ts.windows(2) {
        if within(w[0], w[1]) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last[1] == w[0] => last[1] = w[1],
            _ => out.push([w[0], w[1]]),
        }
    }
    out.into_iter().map(|r| (curve.clone(), r)).collect()
}
