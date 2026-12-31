// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangulation of trimmed faces on curved surfaces
//! (docs/design/kernel.md §6).
//!
//! The face is triangulated in a plane **chart** ([`Chart`]) in which its
//! surface has no singular point:
//!
//! - cylinders and tori: the parameter plane ([`crate::uv`]), scaled by the
//!   lengths of the parameter derivatives (exact on a cylinder);
//! - cones: their development into the plane (an isometry); the apex, a
//!   segment of the parameter plane, is one ordinary point there;
//! - spheres: a stereographic projection from a point off the face
//!   (conformal and circle-preserving, so Delaunay in the plane is Delaunay
//!   on the sphere) of the face's boundary without its seams: seams and
//!   poles play no role.
//!
//! In the parameter plane a pole is a whole segment and `u` is arbitrary
//! there: a triangle counter-clockwise in the parameter plane can be folded
//! in space, and refining it made thinner folded slivers (a sphere face
//! through both poles with a notch across its seam: tens of thousands of
//! triangles, mesh volume 1 % off). The charts avoid this by construction.
//!
//! 1. **Constrained Delaunay triangulation** of the loop points: incremental
//!    insertion with Lawson flips, recovery of every loop segment by flips,
//!    and removal of the triangles outside the face (parity across loop
//!    segments). If a segment cannot be recovered, ear clipping is used
//!    instead. From here on loop segments are constraints: never flipped,
//!    never split, so the boundary points stay exactly the shared edge
//!    samples (watertightness).
//! 2. On doubly curved surfaces (sphere, torus) interior grid points, one
//!    segment angle apart, are inserted (points too close to the boundary are
//!    skipped).
//! 3. Interior edges are split at their midpoint in the chart until every
//!    triangle is within the chord tolerance of the surface and does not tilt
//!    away from the surface normal. After every insertion Lawson flips keep
//!    the mesh Delaunay in the local metric of the chart (the parameter
//!    plane scaled at the quad's centre; the other charts are isotropic).
//! 4. Only in the parameter-plane fall-back of a sphere (no projection point
//!    found): around a pole the fan is rebuilt in space, see [`refan`].
//!
//! A free-form face whose border is a rectangle of its parameters gets a
//! grid instead ([`patch`]).
//!
//! Every step keeps a valid triangulation of the chart's region, so the
//! result is a valid triangulation of the face.

use crate::brep::Face;
use crate::geom::Mesh;
use crate::profile::{ear_clip, merge_holes};
use crate::steps::Steps;
use crate::surface::{Cone, Sphere, Surface};
use crate::tol;
use crate::uv::UvPoint;
use glam::{DMat2, DVec2, DVec3};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

mod squash;
use squash::squash;

mod chart;
mod coarse;
mod delaunay;
mod grids;
mod local;
mod mesh2;
mod patch;
mod rings;
mod seams;
use chart::chord_tolerance;
use coarse::CoarseBoundary;
use delaunay::{constrained_delaunay, rings_simple};
use grids::{bspline_grid, sphere_grid, torus_grid};
use local::LocalTolerance;
use mesh2::crosses;
use rings::{refan, triangulate_rings};

const NONE: usize = usize::MAX;
/// Triangles per face beyond which refinement stops.
const MAX_TRIANGLES: usize = 200_000;
/// Refinement passes.
const MAX_PASSES: usize = 16;
/// The same where a distance is asked for.
///
/// Decision: until all keep it, which this only bounds. A pass splits half of
/// the triangles that are too far off, and few of a fan: a ball asked for
/// within a 20 000th of its size takes 55 passes. After 16 it had triangles
/// from pole to pole, 24 mm inside a ball of 40.
const ASKED_PASSES: usize = 100;
/// The radius of curvature a general B-spline face is tessellated for is at
/// least this fraction of the face's size across ([`chord_tolerance`]).
const SIZE_FLOOR: f64 = 1e-3;

/// Whether a face of `mesh` has as many triangles as one may have: its
/// refinement stopped there, and some of them can stand far off the surface.
pub(crate) fn is_cut_short(mesh: &Mesh) -> bool {
    // A few of them had no width and were left out.
    let full = MAX_TRIANGLES - MAX_TRIANGLES / 100;
    if mesh.tris.len() < full {
        return false;
    }
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for t in &mesh.tris {
        *counts.entry(t.face).or_default() += 1;
    }
    counts.values().any(|&n| n >= full)
}

/// Where a point lies in a triangulation.
enum Location {
    Inside(usize),
    /// On edge `k` of triangle `i`.
    OnEdge(usize, usize),
}

/// An indexed triangulation in the parameter plane with neighbour links.
struct Mesh2 {
    uv: Vec<DVec2>,
    p: Vec<DVec3>,
    t: Vec<[usize; 3]>,
    /// `n[i][k]`: the triangle across edge `t[i][k] → t[i][k + 1]`, or `NONE`
    /// on the boundary (a constraint).
    n: Vec<[usize; 3]>,
    /// A triangle at each vertex ([`NONE`]: not in the mesh yet).
    at: Vec<usize>,
}

/// How much a straight direction (the rulings of cylinders and cones) is
/// compressed relative to the curved one.
const RULING_COMPRESSION: f64 = 32.0;

/// The plane a face is triangulated in.
///
/// The parameter plane is a good chart for cylinders and tori, but at a pole
/// (sphere poles, the cone apex) one point of the surface is a whole segment of
/// it and `u` is arbitrary there: a triangle can be counter-clockwise in the
/// parameter plane and folded in space (a sphere face through both poles with a
/// notch across its seam). Spheres and cones therefore use charts in which the
/// poles are ordinary points.
pub(crate) enum Chart<'a> {
    /// The parameter plane (cylinders, tori, free-form faces; and the
    /// fall-back), with how much each parameter direction is compressed
    /// for Delaunay decisions and edge lengths ([`squash`]; `(1, 1)` for
    /// the analytic surfaces).
    Param(&'a Surface, DVec2),
    /// The development of a cone into the plane (an isometry): polar
    /// coordinates `(ρ, φ)` with `ρ` the distance from the apex along a
    /// ruling and `φ = −σ·sin|α|·u`, `σ` the sign of the half angle (so the
    /// map keeps the orientation of the parameter plane). The apex is the
    /// origin, an ordinary point.
    Developed {
        surface: &'a Surface,
        cone: Cone,
        /// `−σ·sin|α|`.
        k: f64,
        /// `φ` of the middle of the face's `u` range (the branch of `atan2`).
        phi_mid: f64,
    },
    /// The stereographic projection of a sphere from its point `centre − r·d`
    /// (off the face) onto the tangent plane at `centre + r·d`, with axes
    /// `e1 × e2 = d`. Conformal and circle-preserving: Delaunay in the plane
    /// is Delaunay on the sphere, and the poles are ordinary points. The
    /// orientation is that of the sphere's (outward) normal.
    Stereo {
        centre: DVec3,
        r: f64,
        d: DVec3,
        e1: DVec3,
        e2: DVec3,
    },
}

/// Even–odd containment in closed rings of the plane, with the ring
/// segments bucketed in horizontal strips (interior grid points are tested
/// by the hundred thousand; most of them may lie outside the face).
struct Strips {
    lo: f64,
    h: f64,
    strips: Vec<Vec<(DVec2, DVec2)>>,
}

/// Ring segments in space bucketed in cubic cells, for "closer than `r`"
/// queries with `r` at most the cell size.
struct Cells {
    cell: f64,
    map: HashMap<(i64, i64, i64), Vec<usize>>,
    segs: Vec<(DVec3, DVec3)>,
}

/// Triangles (counter-clockwise seen from outside) of a face on a curved
/// surface whose loops are given in the parameter plane. Spheres should use
/// [`triangulate_sphere_face`]; this is their fall-back.
pub fn triangulate_face(face: &Face, loops: &[Vec<UvPoint>], steps: Steps) -> Vec<[DVec3; 3]> {
    let surface = &face.surface;
    let mut rings: Vec<Vec<(DVec2, DVec3)>> = loops
        .iter()
        .map(|l| l.iter().map(|q| (q.uv, q.p)).collect())
        .collect();
    if let Surface::Cone(cone) = surface {
        // The developed cone: the apex (a segment of the parameter plane)
        // becomes one point; drop the duplicate it leaves in the ring.
        let all: Vec<f64> = rings.iter().flatten().map(|q| q.0.x).collect();
        let (lo, hi) = all
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &u| {
                (lo.min(u), hi.max(u))
            });
        let k = -cone.half_angle.signum() * cone.half_angle.sin().abs();
        let chart = Chart::Developed {
            surface,
            cone: *cone,
            k,
            phi_mid: k * (lo + hi) / 2.0,
        };
        let apex = cone.apex();
        for ring in &mut rings {
            for q in ring.iter_mut() {
                q.0 = Chart::developed(cone, k, q.0);
            }
            let n = ring.len();
            let keep: Vec<bool> = (0..n)
                .map(|i| {
                    let next = ring[(i + 1) % n].1;
                    !(ring[i].1 == next && ring[i].1.distance(apex) <= tol::LINEAR)
                })
                .collect();
            let mut i = 0;
            ring.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
        return triangulate_rings(&chart, surface, rings, face.reversed, steps, Vec::new());
    }
    if let Surface::Bspline(b) = surface {
        // Unwrapping may leave the loops a whole period off the domain (a
        // seam walked towards -u at a pole): bring them back, so the grid
        // from the knots covers them.
        let [du, dv] = b.domain();
        for (dir, d) in [(0, du), (1, dv)] {
            let Some(period) = b.period(dir) else {
                continue;
            };
            let lo = rings
                .iter()
                .flatten()
                .map(|q| q.0[dir])
                .fold(f64::INFINITY, f64::min);
            if !lo.is_finite() {
                continue;
            }
            let shift = ((lo - d[0]) / period + 1e-9).floor() * period;
            if shift != 0.0 {
                for q in rings.iter_mut().flatten() {
                    q.0[dir] -= shift;
                }
            }
        }
        for ring in &mut rings {
            seams::straighten(b, ring);
        }
        if let Some(tris) = patch::patch(surface, b, &rings, face.reversed, steps) {
            return tris;
        }
    }
    let chart = Chart::Param(surface, squash(surface, &rings));
    let steiner = match surface {
        Surface::Torus(_) | Surface::Sphere(_) => torus_grid(surface, &rings, steps),
        Surface::Bspline(b) => bspline_grid(surface, b, &rings, steps),
        _ => Vec::new(),
    };
    let tris = triangulate_rings(&chart, surface, rings, face.reversed, steps, steiner);
    // The fall-back for spheres: rebuild the fans at the poles.
    let mut poles: Vec<DVec3> = loops
        .iter()
        .flatten()
        .filter(|q| surface.pole_at(q.p, tol::LINEAR).is_some())
        .map(|q| q.p)
        .collect();
    poles.dedup();
    poles.into_iter().fold(tris, refan)
}

/// Triangles (counter-clockwise seen from outside) of a face on a sphere,
/// given its boundary without seams: closed rings of points in space (the
/// edge samples, closing point not repeated; material on the left seen from
/// outside). The face is triangulated in a stereographic chart from a point
/// off the face (the poles and the seam play no role). `None` when no such
/// point is found (the caller falls back to the parameter plane).
pub fn triangulate_sphere_face(
    face: &Face,
    sphere: &Sphere,
    rings: &[Vec<DVec3>],
    steps: Steps,
) -> Option<Vec<[DVec3; 3]>> {
    let pts: Vec<DVec3> = rings.iter().flatten().copied().collect();
    if pts.len() < 3 {
        return None;
    }
    let (o, r) = (sphere.frame.origin, sphere.radius);
    // Candidate projection centres: the frame's axes and diagonals, the
    // directions of the rings' centres and their antipodes, and points just
    // off every ring on the side without material.
    let mut cands: Vec<DVec3> = Vec::new();
    let f = &sphere.frame;
    for a in [-1.0, 0.0, 1.0] {
        for b in [-1.0, 0.0, 1.0] {
            for c in [-1.0, 0.0, 1.0] {
                if a != 0.0 || b != 0.0 || c != 0.0 {
                    cands.push((f.x * a + f.y * b + f.z * c).normalize());
                }
            }
        }
    }
    let sign = if face.reversed { -1.0 } else { 1.0 };
    for ring in rings {
        let c = ring.iter().fold(DVec3::ZERO, |s, &p| s + (p - o)) / ring.len() as f64;
        if c.length() > 1e-9 * r {
            cands.push(c.normalize());
            cands.push(-c.normalize());
        }
        let n = ring.len();
        let picks = 8.min(n);
        for k in 0..picks {
            let i = k * n / picks;
            let (p, q) = (ring[i], ring[(i + 1) % n]);
            let t = q - p;
            let len = t.length();
            if len <= 0.0 {
                continue;
            }
            let normal = (p - o).normalize();
            // Material is on the left (n × t) seen from outside the face.
            let left = normal.cross(t / len) * sign;
            for off in [0.5 * len, 0.05 * r] {
                let x = (p + (q - p) * 0.5 - left * off - o).normalize_or_zero();
                if x != DVec3::ZERO {
                    cands.push(x);
                }
            }
        }
    }
    // The candidates by their clearance from the boundary samples, largest
    // first.
    let mut ranked: Vec<(f64, DVec3)> = cands
        .into_iter()
        .map(|q| {
            let s = o + q * r;
            let clearance = pts
                .iter()
                .map(|p| p.distance(s))
                .fold(f64::INFINITY, f64::min);
            (clearance, q)
        })
        .filter(|&(c, _)| c > 1e-6 * r)
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let q = ranked.into_iter().map(|(_, q)| q).find(|&q| {
        let d = -q;
        let e1 = d.any_orthonormal_vector();
        let chart = Chart::Stereo {
            centre: o,
            r,
            d,
            e1,
            e2: d.cross(e1),
        };
        let projected: Vec<Vec<DVec2>> = rings
            .iter()
            .map(|ring| ring.iter().map(|&p| chart.project(p)).collect())
            .collect();
        // The projection centre is off the face exactly when the material is
        // bounded in the plane: the signed areas of the rings (material on
        // the left seen along the outward normal) add up positive. That holds
        // for the rings' straight segments in the plane, which are arcs
        // bulging away from the centre on the sphere: a centre close to a
        // sparsely sampled boundary can bend them across each other (a narrow
        // face or hole), so the projected rings must also stay simple.
        let area: f64 = projected.iter().map(|w| crate::profile::area(w)).sum();
        area * sign > 0.0 && rings_simple(&projected)
    })?;
    let d = -q;
    let e1 = d.any_orthonormal_vector();
    let chart = Chart::Stereo {
        centre: o,
        r,
        d,
        e1,
        e2: d.cross(e1),
    };
    let plane_rings: Vec<Vec<(DVec2, DVec3)>> = rings
        .iter()
        .map(|ring| {
            let mut ring: Vec<(DVec2, DVec3)> =
                ring.iter().map(|&p| (chart.project(p), p)).collect();
            if face.reversed {
                // The material-left order seen along the inward normal.
                ring.reverse();
            }
            ring
        })
        .collect();
    if plane_rings.iter().flatten().any(|q| !q.0.is_finite()) {
        return None;
    }
    let steiner = sphere_grid(&chart, sphere, &plane_rings, steps);
    let surface = Surface::Sphere(*sphere);
    // The rings are already in the orientation of the surface normal.
    let tris = triangulate_rings(&chart, &surface, plane_rings, false, steps, steiner);
    Some(if face.reversed {
        tris.into_iter().map(|[a, b, c]| [a, c, b]).collect()
    } else {
        tris
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_patch;
