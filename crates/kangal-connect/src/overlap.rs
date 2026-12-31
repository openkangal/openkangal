// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two bodies do besides their contacts: share a volume, or meet only
//! at an edge (docs/design/connections.md, "Overlaps").
//!
//! The boolean intersection of the kernel is exact but dear, and parts that
//! only touch are its hardest input. So a point deeper than the tolerance
//! in both bodies is looked for first; only then is the volume computed. A
//! body with room all round it in a hole of the other is not asked at all.

use crate::body::{Body, Bounds};
use crate::bolt::{Bolt, BoltEnd};
use crate::contact::Contact;
use crate::through::runs_clear;
use glam::DVec3;
use kangal_geom::boolean;
use kangal_geom::bvh::Bvh;
use kangal_geom::geom::{ray_triangle, Ray, Tri};
use kangal_geom::measure::{solid_properties, solids_within};

/// Points of each body looked at inside the other, at most.
const POINTS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Meeting {
    Nothing,
    Overlap {
        a: usize,
        b: usize,
        /// What they share.
        volume: f64,
        /// Twice the volume over its skin: the thickness of a thin slab.
        thickness: f64,
    },
    /// They come within the tolerance without faces that look at each
    /// other.
    EdgeOnly {
        a: usize,
        b: usize,
        distance: f64,
    },
    /// A solid that cannot be prepared, or a common volume the kernel could
    /// not make: nothing is known.
    Unknown {
        a: usize,
        b: usize,
    },
}

pub(crate) fn check(
    bodies: &[Body],
    a: usize,
    b: usize,
    contacts: &[Contact],
    bolts: &[Bolt],
    tol: f64,
) -> Meeting {
    // A thread drawn as a plain cylinder may overlap its nut or its hole.
    let threaded = bolts.iter().any(|k| {
        let thread = |x: usize| {
            k.nuts.contains(&x)
                || (k.end == BoltEnd::ThreadedHole && k.far.iter().any(|f| f.part == x))
        };
        (k.body == a && thread(b)) || (k.body == b && thread(a))
    });
    if threaded || kangal_geom::interrupt::stopped() {
        return Meeting::Nothing;
    }
    let (x, y) = (&bodies[a], &bodies[b]);
    match shared_point(x, y, tol) {
        None => return Meeting::Unknown { a, b },
        Some(true) => {
            let Ok(common) = boolean::intersect(&x.solid, &y.solid) else {
                return Meeting::Unknown { a, b };
            };
            // Nothing in common after all: the point was wrong.
            if let Some(common) = common.solid() {
                return match solid_properties(common) {
                    Some(p) if p.volume > 0.0 && p.area > 0.0 => Meeting::Overlap {
                        a,
                        b,
                        volume: p.volume,
                        thickness: 2.0 * p.volume / p.area,
                    },
                    _ => Meeting::Unknown { a, b },
                };
            }
        }
        Some(false) => {}
    }
    if contacts.iter().any(|c| c.bodies == [a, b]) {
        return Meeting::Nothing;
    }
    match solids_within(&x.solid, &y.solid, tol) {
        Some(c) => Meeting::EdgeOnly {
            a,
            b,
            distance: c.distance,
        },
        None => Meeting::Nothing,
    }
}

/// Whether some point lies in both bodies, below the skin of both by half
/// of `tol`: parts in each other by more than `tol`. `None` when a solid cannot be asked.
fn shared_point(x: &Body, y: &Body, tol: f64) -> Option<bool> {
    let (Some(p), Some(q)) = (x.bounds, y.bounds) else {
        return Some(false);
    };
    let common = (p.0.max(q.0), p.1.min(q.1));
    if (common.1 - common.0).min_element() <= tol {
        return Some(false);
    }
    if runs_clear(x, y, &common, 0.5 * tol) || runs_clear(y, x, &common, 0.5 * tol) {
        return Some(false);
    }
    let (dx, dy) = (x.distance()?, y.distance()?);
    let in_both = |p: DVec3| {
        dx.contains(p) == Some(true)
            && dy.contains(p) == Some(true)
            && dx.distance(p) >= 0.5 * tol
            && dy.distance(p) >= 0.5 * tol
    };
    Some(
        below_skin(x, &common, tol).any(in_both)
            || below_skin(y, &common, tol).any(in_both)
            || piercing(x, y, &common, tol).into_iter().any(in_both)
            || piercing(y, x, &common, tol).into_iter().any(in_both),
    )
}

fn within(p: DVec3, b: &Bounds) -> bool {
    p.cmpge(b.0).all() && p.cmple(b.1).all()
}

fn normal(t: &[DVec3; 3]) -> DVec3 {
    (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero()
}

/// Points of `s` half the tolerance below its skin, within `bx`: one under
/// each triangle (some of them when there are many).
fn below_skin<'a>(s: &'a Body, bx: &Bounds, tol: f64) -> impl Iterator<Item = DVec3> + 'a {
    let middles: Vec<(usize, DVec3)> = s
        .tris
        .iter()
        .enumerate()
        .flat_map(|(f, tris)| tris.iter().map(move |t| (f, (t[0] + t[1] + t[2]) / 3.0)))
        .filter(|x| within(x.1, bx))
        .collect();
    let step = middles.len().div_ceil(POINTS).max(1);
    middles.into_iter().step_by(step).map(move |(f, p)| {
        // From the exact surface, not from the triangle.
        let face = &s.solid.faces[f];
        let (uv, p) = face.surface.closest(p);
        p - face.normal(uv) * (0.505 * tol)
    })
}

/// Points in both bodies next to where the triangles' sides of `s` go
/// through the skin of `o`: bodies that cross like a plus sign have no
/// corner in each other.
fn piercing(s: &Body, o: &Body, bx: &Bounds, tol: f64) -> Vec<DVec3> {
    let skin: Vec<[DVec3; 3]> = o.tris.iter().flatten().copied().collect();
    let boxes: Vec<Bounds> = skin
        .iter()
        .map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])))
        .collect();
    let tree = Bvh::new(&boxes);
    let mut out = Vec::new();
    for t in s.tris.iter().flatten() {
        let ns = normal(t);
        let middle = (t[0] + t[1] + t[2]) / 3.0;
        for k in 0..3 {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            let (lo, hi) = (p.min(q).max(bx.0), p.max(q).min(bx.1));
            if lo.cmpgt(hi).any() {
                continue;
            }
            for j in tree.overlapping(lo, hi) {
                let u = &skin[j];
                let no = normal(u);
                let (dp, dq) = ((p - u[0]).dot(no), (q - u[0]).dot(no));
                if dp * dq >= 0.0 || dp.abs().min(dq.abs()) <= tol {
                    continue;
                }
                let ray = Ray {
                    origin: p,
                    dir: (q - p).normalize_or_zero(),
                };
                let tri = Tri {
                    p: *u,
                    normal: no,
                    face: 0,
                };
                let Some(at) = ray_triangle(&ray, &tri) else {
                    continue;
                };
                if at > p.distance(q) {
                    continue;
                }
                let hit = p + ray.dir * at;
                let inward = (middle - hit)
                    .reject_from_normalized(ray.dir)
                    .normalize_or_zero();
                out.push(hit - no * 3.0 * tol - ns * tol + inward * tol);
                if out.len() >= POINTS {
                    return out;
                }
            }
        }
    }
    out
}
