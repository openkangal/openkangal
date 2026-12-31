// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds, chamfers and slivers (docs/design/small-detail.md, "Strips"):
//! narrow faces between two others.

use super::look::Look;
use super::{Detail, Kind, SLIVER};
use crate::brep::{CoEdge, FaceId, Solid};
use crate::geom::Mesh;
use crate::surface::Surface;
use glam::DVec3;
use std::f64::consts::PI;

/// Radii this near to each other are one, mm.
const SAME: f64 = 1e-5;

/// A round that turns by more than this has no two faces that would meet
/// without it: the end of a slot.
pub(super) const HALF_TURN: f64 = PI * 175.0 / 180.0;

/// A chamfer turns by an angle between these at each side.
const TURN: [f64; 2] = [PI * 10.0 / 180.0, PI * 80.0 / 180.0];

/// Beside a chamfer the faces are so many times wider than it: the side of a
/// hexagon is none.
const WIDER: f64 = 2.0;

/// Constant rounds with a radius not larger than `below`. Those that hang
/// together with one radius on one side of the material are one detail.
pub(super) fn rounds(look: &Look, below: f64, taken: &[bool]) -> Vec<Detail> {
    let n = look.solid.faces.len();
    let round: Vec<Option<(f64, bool)>> = (0..n)
        .map(|f| round(look, f).filter(|r| !taken[f] && r.0 <= below * (1.0 + 1e-9)))
        .collect();
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for first in 0..n {
        let Some((radius, hollow)) = round[first].filter(|_| !seen[first]) else {
            continue;
        };
        seen[first] = true;
        let mut faces = vec![first];
        let mut k = 0;
        while k < faces.len() {
            for c in look.solid.faces[faces[k]].loops.iter().flatten() {
                let next = look.across(faces[k], c.edge).map(|u| u.face);
                let Some(g) = next.filter(|g| !seen[*g]) else {
                    continue;
                };
                if round[g].is_some_and(|(r, h)| h == hollow && (r - radius).abs() < SAME) {
                    seen[g] = true;
                    faces.push(g);
                }
            }
            k += 1;
        }
        faces.sort_unstable();
        out.push(Detail {
            kind: Kind::Round,
            faces,
            size: radius,
        });
    }
    out
}

/// The radius of the ball that made face `f` and whether the material lies
/// outside it, when `f` runs smoothly into two faces that turn away from each
/// other.
pub(super) fn round(look: &Look, f: FaceId) -> Option<(f64, bool)> {
    let face = &look.solid.faces[f];
    let (radius, is_tube) = match &face.surface {
        Surface::Cylinder(c) => (c.radius, true),
        Surface::Torus(t) => (t.minor, false),
        Surface::Sphere(s) => (s.radius, false),
        _ => return None,
    };
    let edges = || face.loops.iter().flatten();
    if is_tube && edges().any(|c| look.solid.edges[c.edge].seam) {
        return None;
    }
    // The normals where it runs on into others, not into a piece of itself.
    let mut ends = Vec::new();
    for c in edges().filter(|c| look.smooth[c.edge]) {
        let next = look.across(f, c.edge);
        if next.is_none_or(|u| is_one(&face.surface, &look.solid.faces[u.face].surface)) {
            continue;
        }
        let e = &look.solid.edges[c.edge];
        let p = e.eval(0.5 * (e.t0 + e.t1));
        let normal = look.outward(f, p);
        ends.push(match &face.surface {
            // Round about the axis is no turn of the ball.
            Surface::Torus(t) => {
                let out = (p - t.frame.origin).reject_from_normalized(t.frame.z);
                let out = out.normalize_or_zero();
                DVec3::new(normal.dot(out), normal.dot(t.frame.z), 0.0)
            }
            _ => normal,
        });
    }
    let turns = |a: &DVec3, b: &DVec3| a.dot(*b).clamp(-1.0, 1.0).acos();
    let mut largest = 0.0_f64;
    for (i, a) in ends.iter().enumerate() {
        for b in &ends[..i] {
            largest = largest.max(turns(a, b));
        }
    }
    (ends.len() >= 2 && largest > 0.01 && largest < HALF_TURN).then_some((radius, face.reversed))
}

/// Are the two pieces of one cylinder, torus or sphere?
pub(super) fn is_one(a: &Surface, b: &Surface) -> bool {
    let on = |p: DVec3, a: DVec3, b: DVec3| {
        a.cross(b).length() < SAME && (p.reject_from_normalized(a)).length() < SAME
    };
    let same = |a: f64, b: f64| (a - b).abs() < SAME;
    match (a, b) {
        (Surface::Cylinder(a), Surface::Cylinder(b)) => {
            let (f, g) = (&a.frame, &b.frame);
            same(a.radius, b.radius) && on(g.origin - f.origin, f.z, g.z)
        }
        (Surface::Torus(a), Surface::Torus(b)) => {
            let (f, g) = (&a.frame, &b.frame);
            let there = f.origin.distance(g.origin) < SAME;
            there && same(a.minor, b.minor) && same(a.major, b.major)
        }
        (Surface::Sphere(a), Surface::Sphere(b)) => {
            same(a.radius, b.radius) && a.frame.origin.distance(b.frame.origin) < SAME
        }
        _ => false,
    }
}

/// Flat and conical chamfers not wider than `below`, each a detail.
pub(super) fn chamfers(look: &Look, below: f64, taken: &[bool]) -> Vec<Detail> {
    let free = (0..look.solid.faces.len()).filter(|f| !taken[*f]);
    free.filter_map(|f| {
        let width = chamfer(look, f, taken)?;
        (width <= below * (1.0 + 1e-9)).then(|| Detail {
            kind: Kind::Chamfer,
            faces: vec![f],
            size: width,
        })
    })
    .collect()
}

/// The section of a flat or conical chamfer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// How much of the face beside it is cut away, mm.
    pub length: f64,
    /// Between the chamfer and that face, radians.
    pub angle: f64,
    /// The same at the other side.
    pub other: [f64; 2],
}

/// How chamfer `f` of `solid` is cut; `mesh`: the display mesh of the solid.
pub fn read_cut(solid: &Solid, mesh: &Mesh, f: FaceId) -> Option<Cut> {
    let look = Look::new(solid, mesh);
    let strip = cut(&look, f)?;
    let [a, b] = strip.folds.map(f64::abs);
    let whole = (a + b).sin();
    (whole > 1e-6).then(|| Cut {
        length: strip.width * b.sin() / whole,
        angle: a,
        other: [strip.width * a.sin() / whole, b],
    })
}

/// A narrow flat or conical face between two others.
struct Strip {
    width: f64,
    beside: [FaceId; 2],
    /// By how much it turns to each.
    folds: [f64; 2],
}

/// The width of chamfer `f`; `None` when it is none.
fn chamfer(look: &Look, f: FaceId, taken: &[bool]) -> Option<f64> {
    let strip = cut(look, f)?;
    // The chamfers of a corner lean on each other; a round goes before.
    let is_wide = |g: FaceId| taken[g] || look.width(g) >= WIDER * strip.width;
    strip.beside.into_iter().all(is_wide).then_some(strip.width)
}

fn cut(look: &Look, f: FaceId) -> Option<Strip> {
    let face = &look.solid.faces[f];
    if !matches!(face.surface, Surface::Plane(_) | Surface::Cone(_)) {
        return None;
    }
    // Its neighbours, by how long they go along with it.
    let mut beside: Vec<(FaceId, f64, CoEdge)> = Vec::new();
    for c in face.loops.iter().flatten() {
        let Some(g) = look.across(f, c.edge).map(|u| u.face) else {
            continue;
        };
        let length = look.length[c.edge];
        match beside.iter_mut().find(|b| b.0 == g) {
            Some(b) => {
                if length > look.length[b.2.edge] {
                    b.2 = *c;
                }
                b.1 += length;
            }
            None => beside.push((g, length, *c)),
        }
    }
    beside.sort_by(|a, b| b.1.total_cmp(&a.1));
    let [a, b, ..] = beside[..] else {
        return None;
    };
    let width = look.area[f] / (0.5 * (a.1 + b.1));
    let is_strip = b.1 > 0.5 * a.1 && width < 0.5 * b.1;
    let folds = [a, b].map(|(g, _, c)| look.fold(f, c, g));
    let turns = |v: f64| (TURN[0]..=TURN[1]).contains(&v.abs());
    let one_way = folds[0] * folds[1] > 0.0;
    (is_strip && one_way && folds.into_iter().all(turns)).then_some(Strip {
        width,
        beside: [a.0, b.0],
        folds,
    })
}

/// Faces much narrower than `below`.
pub(super) fn slivers(look: &Look, below: f64, taken: &[bool]) -> Vec<Detail> {
    let free = (0..look.solid.faces.len()).filter(|f| !taken[*f]);
    free.map(|f| (f, look.width(f)))
        .filter(|(_, width)| *width <= SLIVER * below)
        .map(|(f, size)| Detail {
            kind: Kind::Sliver,
            faces: vec![f],
            size,
        })
        .collect()
}
