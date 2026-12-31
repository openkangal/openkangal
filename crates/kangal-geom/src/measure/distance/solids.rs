// SPDX-License-Identifier: AGPL-3.0-or-later
//! The minimum distance between two solids, up to a reach
//! (docs/design/large-documents.md, "Distance before the boolean").
//!
//! The tessellations say which faces come near each other: every triangle
//! lies within a known sag of its face, so the distance of two triangles
//! less their sags bounds that of the faces from below. Only the face
//! pairs whose bound is within the reach are measured exactly
//! ([`super::patch_patch`]), nearest bound first, until the next bound
//! is beyond the best distance found. Each face is prepared once.

use super::sags::triangle_sags;
use super::{patch_patch, Aabb, Best, Closest, NearBy, Patch};
use crate::brep::Solid;
use crate::bvh::Bvh;
use crate::tess::tessellate;
use crate::triangle::{triangle_distance, Corners};
use crate::CIRCLE_SEGMENTS;
use glam::DVec3;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Solids nearer than this touch: no nearer pair is looked for.
const TOUCHING: f64 = 1e-9;

/// A solid made ready for its distance to others: its triangles with how far
/// the faces may lie off them, in a tree, and what was worked out of its faces
/// so far.
// Kept by a caller that asks for the distance of one solid to many: making it
// takes longer than most of the distances.
pub struct Net {
    tris: Vec<(usize, Corners)>,
    /// Per triangle: its sag, and its box grown by it.
    sag: Vec<f64>,
    boxes: Vec<(DVec3, DVec3)>,
    tree: Bvh,
    /// Per face, a box holding it.
    hulls: Vec<Option<Aabb>>,
    patches: Vec<OnceLock<Option<Box<Patch>>>>,
}

impl Net {
    pub fn new(solid: &Solid) -> Net {
        let mesh = tessellate(solid);
        let sags = triangle_sags(solid, &mesh, CIRCLE_SEGMENTS);
        let mut net = Net {
            tris: Vec::with_capacity(mesh.tris.len()),
            sag: Vec::with_capacity(mesh.tris.len()),
            boxes: Vec::with_capacity(mesh.tris.len()),
            tree: Bvh::default(),
            hulls: vec![None; solid.faces.len()],
            patches: (0..solid.faces.len()).map(|_| OnceLock::new()).collect(),
        };
        for (t, sag) in mesh.tris.iter().zip(sags) {
            let f = t.face as usize;
            if f >= solid.faces.len() {
                continue;
            }
            let g = DVec3::splat(sag);
            let lo = t.p[0].min(t.p[1]).min(t.p[2]) - g;
            let hi = t.p[0].max(t.p[1]).max(t.p[2]) + g;
            net.tris.push((f, t.p));
            net.sag.push(sag);
            net.boxes.push((lo, hi));
            net.hulls[f] = Some(net.hulls[f].map_or(Aabb::new(lo, hi), |b| {
                Aabb::new(b.min.min(lo), b.max.max(hi))
            }));
        }
        net.tree = Bvh::new(&net.boxes);
        net
    }

    /// Face `face` of `solid`, the one this was made of.
    fn patch(&self, solid: &Solid, face: usize) -> Option<&Patch> {
        let cell = &self.patches[face];
        if cell.get().is_none() {
            let patch = Patch::of_face(solid, face).map(|mut p| {
                p.hull = self.hulls[face];
                Box::new(p)
            });
            // What was cut short is not kept.
            if crate::interrupt::stopped() {
                return None;
            }
            // Another thread may have been first, with the same.
            let _ = cell.set(patch);
        }
        cell.get()?.as_deref()
    }
}

/// The closest points of the boundaries of `a` and `b` when they are at
/// most `reach` apart, else `None`. Boundaries that touch or cross give a
/// distance of (about) 0; one solid inside the other gives the distance of
/// their boundaries. `None` too when the operation was stopped
/// ([`crate::interrupt`]).
pub fn solids_within(a: &Solid, b: &Solid, reach: f64) -> Option<Closest> {
    nets_within((a, &Net::new(a)), (b, &Net::new(b)), reach)
}

/// [`solids_within`] of two solids, each with its own [`Net`].
pub fn nets_within(a: (&Solid, &Net), b: (&Solid, &Net), reach: f64) -> Option<Closest> {
    let ((a, na), (b, nb)) = (a, b);
    let mut best = Best {
        found: None,
        reach: Some(reach),
        enough: TOUCHING,
    };
    for pair in near_faces(na, nb, reach) {
        let (fa, fb) = pair.faces;
        if pair.lower > best.limit() || best.done() {
            break;
        }
        if let (Some(p), Some(q)) = (na.patch(a, fa), nb.patch(b, fb)) {
            patch_patch(p, q, &mut best, false, Some(&pair.near));
        }
    }
    if crate::interrupt::stopped() {
        return None;
    }
    best.found.filter(|c| c.distance <= reach)
}

/// Two faces that may be within reach.
struct Pair {
    faces: (usize, usize),
    /// A lower bound of their distance.
    lower: f64,
    /// How far apart their triangles are.
    apart: f64,
    near: NearBy,
}

/// The pairs of triangles two faces are searched from, at most.
const STARTS: usize = 16;

/// What the triangles of one pair of faces say.
struct Meeting {
    lower: f64,
    meet: Option<Aabb>,
    /// Per triangle of the first face: how far it is from the nearest one of
    /// the second, and where.
    nearest: Vec<(usize, f64, DVec3, DVec3)>,
}

impl Meeting {
    /// The points to start from: those of the nearest triangles, and some
    /// spread over the rest (the triangles tell the distance of two faces
    /// lying along each other only to their sag).
    fn starts(mut self) -> (Vec<DVec3>, Vec<DVec3>) {
        if self.nearest.len() > STARTS {
            self.nearest
                .sort_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
            let mut rest = self.nearest.split_off(STARTS / 2);
            rest.sort_by_key(|x| x.0);
            let n = STARTS - STARTS / 2;
            self.nearest
                .extend((0..n).map(|k| rest[(2 * k + 1) * rest.len() / (2 * n)]));
        }
        self.nearest.iter().map(|x| (x.2, x.3)).unzip()
    }
}

/// How far apart the faces of `a` and `b` are at most, as far as their
/// triangles tell: from the triangle of `a` nearest to the box of `b` to the
/// nearest one of `b`, from there back, and so on until it gets no shorter.
fn at_most(a: &Net, b: &Net) -> f64 {
    let whole = |n: &Net| {
        n.boxes
            .iter()
            .copied()
            .reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)))
    };
    let Some((lo, hi)) = whole(b) else {
        return f64::INFINITY;
    };
    let gap = |(l, h): &(DVec3, DVec3)| (lo - *h).max(*l - hi).max(DVec3::ZERO).length();
    let first = (0..a.boxes.len()).min_by(|&i, &j| {
        let mid = |k: usize| ((a.boxes[k].0 + a.boxes[k].1) - (lo + hi)).length();
        let by_box = gap(&a.boxes[i]).total_cmp(&gap(&a.boxes[j]));
        by_box.then(mid(i).total_cmp(&mid(j)))
    });
    let Some(mut from) = first else {
        return f64::INFINITY;
    };
    let mut best = f64::INFINITY;
    let (mut x, mut y) = (a, b);
    for _ in 0..8 {
        let (_, t) = &x.tris[from];
        let near = y.tris.iter().enumerate().map(|(j, (_, u))| {
            // Every point of a triangle is within its sag of the face.
            (triangle_distance(t, u).0 + x.sag[from] + y.sag[j], j)
        });
        let Some((d, j)) = near.min_by(|p, q| p.0.total_cmp(&q.0)) else {
            break;
        };
        if d >= best {
            break;
        }
        (best, from) = (d, j);
        std::mem::swap(&mut x, &mut y);
    }
    best
}

/// The pairs of faces that may be within `reach` and may be the nearest,
/// nearest bound first.
// Of the many pairs whose bound is 0 those come first whose triangles are
// nearest: where two parts touch these are the faces that do, and the search
// is over with the first of them. In the order of the faces a ring of blades
// in its casing had all its blades measured before the two rounds that touch.
fn near_faces(a: &Net, b: &Net, reach: f64) -> Vec<Pair> {
    // A pair of triangles farther than some pair of faces surely is does not
    // tell the least distance. A little more, so that rounding leaves none out.
    let reach = reach.min(at_most(a, b) * (1.0 + 1e-9) + 1e-6);
    let mut met: BTreeMap<(usize, usize), Meeting> = BTreeMap::new();
    let r = DVec3::splat(reach);
    for (i, (fa, ta)) in a.tris.iter().enumerate() {
        if i % 64 == 0 && crate::interrupt::stopped() {
            return Vec::new();
        }
        let (al, ah) = a.boxes[i];
        for j in b.tree.overlapping(al - r, ah + r) {
            let (bl, bh) = b.boxes[j];
            let gap = (bl - ah).max(al - bh).max(DVec3::ZERO).length();
            if gap > reach {
                continue;
            }
            let (fb, tb) = &b.tris[j];
            let (apart, p, q) = triangle_distance(ta, tb);
            let d = (apart - a.sag[i] - b.sag[j]).max(0.0);
            if d > reach {
                continue;
            }
            let m = met.entry((*fa, *fb)).or_insert(Meeting {
                lower: d,
                meet: None,
                nearest: Vec::new(),
            });
            m.lower = m.lower.min(d);
            if d == 0.0 && gap == 0.0 {
                let (lo, hi) = (al.max(bl), ah.min(bh));
                m.meet = Some(m.meet.map_or(Aabb::new(lo, hi), |x| {
                    Aabb::new(x.min.min(lo), x.max.max(hi))
                }));
            }
            match m.nearest.last_mut() {
                Some(l) if l.0 == i => {
                    if apart < l.1 {
                        *l = (i, apart, p, q);
                    }
                }
                _ => m.nearest.push((i, apart, p, q)),
            }
        }
    }
    let mut out: Vec<Pair> = met
        .into_iter()
        .map(|(faces, m)| Pair {
            faces,
            lower: m.lower,
            apart: m.nearest.iter().fold(f64::INFINITY, |d, x| d.min(x.1)),
            near: NearBy {
                meet: m.meet,
                starts: m.starts(),
            },
        })
        .collect();
    out.sort_by(|x, y| {
        let nearer = x
            .lower
            .total_cmp(&y.lower)
            .then(x.apart.total_cmp(&y.apart));
        nearer.then(x.faces.cmp(&y.faces))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::measure::{closest, Target};
    use crate::primitive::{make_box, make_cylinder, make_sphere};
    use crate::transform::Transform;

    /// The least of the exact distances of every pair of faces.
    fn plain(a: &Solid, b: &Solid) -> f64 {
        let faces = |s: &Solid| 0..s.faces.len();
        faces(a)
            .flat_map(|i| faces(b).map(move |j| (i, j)))
            .filter_map(|(i, j)| {
                closest(
                    &Target::Face { solid: a, face: i },
                    &Target::Face { solid: b, face: j },
                )
            })
            .map(|c| c.distance)
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn a_finer_tessellation_lies_nearer_and_within_what_is_said() {
        let r = 130.0;
        let solid = make_cylinder(&Frame::WORLD, r, 10.0).unwrap();
        let mut before = f64::INFINITY;
        for segments in [64, 128, 256] {
            let mesh = crate::tess::tessellate_with(&solid, segments);
            let said = triangle_sags(&solid, &mesh, segments);
            let said = said.into_iter().fold(0.0, f64::max);
            let round = mesh.tris.iter().filter(|t| t.normal.z.abs() < 0.5);
            let middles = round.flat_map(|t| {
                let m = |k: usize| (t.p[k] + t.p[(k + 1) % 3]) / 2.0;
                [m(0), m(1), m(2)]
            });
            let off = middles.map(|m| r - m.x.hypot(m.y)).fold(0.0, f64::max);
            assert!(off > 0.0 && off <= said, "{segments}: {off} {said}");
            assert!(said < before / 3.0, "{segments}: {said} {before}");
            before = said;
        }
    }

    /// The reach asked for does not decide how many triangles are compared.
    #[test]
    fn a_reach_beyond_the_distance_costs_nothing() {
        let ball = |x: f64, r: f64| {
            let f = Frame {
                origin: DVec3::X * x,
                ..Frame::WORLD
            };
            make_sphere(&f, r).unwrap()
        };
        let (a, b) = (ball(0.0, 5.0), ball(12.0, 3.0));
        let (na, nb) = (Net::new(&a), Net::new(&b));
        let far = at_most(&na, &nb);
        assert!((4.0 - 1e-9..4.1).contains(&far), "{far}");
        for reach in [4.5, 12.17, 1e6] {
            let c = solids_within(&a, &b, reach).unwrap();
            assert!((c.distance - 4.0).abs() < 1e-7, "{reach}: {c:?}");
        }
        let pairs = near_faces(&na, &nb, 1e6);
        let starts: usize = pairs.iter().map(|p| p.near.starts.0.len()).sum();
        assert!(!pairs.is_empty() && starts <= STARTS * pairs.len());
    }

    /// A stepped disc in a ring: its larger round touches the hole, the other
    /// one is 0.1 off, which the triangles cannot tell from touching. The
    /// faces that touch come first all the same.
    #[test]
    fn the_faces_that_touch_are_measured_first() {
        let round = |r: f64, h: f64, z: f64| {
            let up = Transform::translation(DVec3::Z * z);
            make_cylinder(&Frame::WORLD, r, h).unwrap().transformed(&up)
        };
        let made = |r: Result<crate::boolean::BooleanResult, crate::boolean::BooleanError>| {
            r.unwrap().solid().unwrap().clone()
        };
        let hole = round(50.0, 30.0, -5.0);
        let ring = made(crate::boolean::subtract(&round(60.0, 20.0, 0.0), &hole));
        let step = round(49.9, 5.0, 10.0);
        let disc = made(crate::boolean::unite(&step, &round(50.0, 5.0, 5.0)));
        let (of_ring, of_disc) = (Net::new(&ring), Net::new(&disc));
        let pairs = near_faces(&of_ring, &of_disc, 0.4);
        let doubtful: Vec<f64> = pairs
            .iter()
            .filter(|p| p.lower == 0.0)
            .map(|p| p.apart)
            .collect();
        assert!(doubtful[0] < 1e-9, "{doubtful:?}");
        assert!(
            doubtful.is_sorted() && doubtful.iter().any(|d| *d > 0.05),
            "{doubtful:?}"
        );
        // The same nets serve again.
        for _ in 0..2 {
            let c = nets_within((&ring, &of_ring), (&disc, &of_disc), 0.4).unwrap();
            assert!(c.distance <= TOUCHING, "{c:?}");
        }
    }

    #[test]
    fn the_distance_is_that_of_the_nearest_faces() {
        let f = Frame::WORLD;
        let shapes = [
            make_box(&f, 20.0, 10.0, 5.0).unwrap(),
            make_cylinder(&f, 6.0, 12.0).unwrap(),
            make_sphere(&f, 7.0).unwrap(),
        ];
        for a in &shapes {
            for b in &shapes {
                for k in 0..4 {
                    let t = Transform::translation(DVec3::new(
                        27.0 + f64::from(k),
                        3.0 * f64::from(k),
                        4.0,
                    ))
                    .then(&Transform::rotation(DVec3::ZERO, DVec3::Y, 0.1 * f64::from(k)).unwrap());
                    let b = b.transformed(&t);
                    let want = plain(a, &b);
                    let got = solids_within(a, &b, want + 1.0).expect("within the reach");
                    assert!((got.distance - want).abs() < 1e-7, "{got:?} {want}");
                    assert!((got.a.distance(got.b) - got.distance).abs() < 1e-7);
                    assert!(solids_within(a, &b, want - 0.01).is_none());
                }
            }
        }
    }
}
