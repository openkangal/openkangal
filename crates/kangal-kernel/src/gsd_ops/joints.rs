// SPDX-License-Identifier: AGPL-3.0-or-later
//! How faces meet along their edges (docs/design/gsd-offset-extrapolate-blend.md
//! §5, "Connect Checker"): the edges two faces share, and free edges that lie
//! beside each other.
//!
//! What tells a smooth joint from a sheet folded back on its neighbour is not
//! the normals, which are the same line in both, but the way the faces leave
//! the edge: across a smooth joint they leave it in opposite directions, a
//! folded one leaves it where its neighbour does.

use crate::brep::{Edge, EdgeId, FaceId, Solid};
use crate::golden::highest;
use crate::wireframe::length;
use glam::DVec3;

/// One reading: a point of an edge and the nearest point of the edge across
/// (the same one on an edge two faces share).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub at: DVec3,
    pub other: DVec3,
    /// The distance between the two points (G0).
    pub distance: f64,
    /// By how much the surface turns on its way across, radians (G1): 0 where
    /// it goes straight on, a right angle at the edge of a box, half a turn
    /// where the second face lies back on the first.
    pub angle: f64,
    /// The relative deviation of the normal curvatures across the edges
    /// (G2), `|κ1 − κ2| / max(|κ1|, |κ2|)`; 0 below a curvature floor.
    pub curvature: f64,
}

/// A stretch along which the edges run beside each other out of reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    /// Points along the first edge, from one end of the stretch to the other.
    pub points: Vec<DVec3>,
    /// The length of the stretch along the first edge.
    pub length: f64,
    /// Where it is widest: a point of the first edge and the nearest one of
    /// the second.
    pub widest: [DVec3; 2],
}

impl Open {
    /// The widest gap.
    pub fn width(&self) -> f64 {
        self.widest[0].distance(self.widest[1])
    }
}

/// A pair of free edges beside each other, or an edge two faces share (twice
/// the same).
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    /// The edge of the first sheet, the edge of the second.
    pub edges: [EdgeId; 2],
    /// The readings along the first edge, a list for each stretch in reach.
    /// The largest one of each kind is among them.
    pub stretches: Vec<Vec<Gap>>,
    /// What lies between them.
    pub open: Vec<Open>,
}

/// A face that turns by more than this lies back on its neighbour.
const FOLDED: f64 = 175.0 * std::f64::consts::PI / 180.0;

impl Connection {
    pub fn gaps(&self) -> impl Iterator<Item = &Gap> {
        self.stretches.iter().flatten()
    }

    /// The largest reading of each kind: distance, angle, curvature.
    pub fn worst(&self) -> (f64, f64, f64) {
        self.gaps().fold((0.0, 0.0, 0.0), |w, g| {
            (w.0.max(g.distance), w.1.max(g.angle), w.2.max(g.curvature))
        })
    }

    /// Does the second face lie back on the first somewhere?
    pub fn is_folded(&self) -> bool {
        self.gaps().any(|g| g.angle > FOLDED)
    }
}

/// Curvatures below this (1/mm) compare absolutely: a flat neighbour has
/// no relative deviation from a flat face.
const CURVATURE_FLOOR: f64 = 1e-6;

/// Edges that cross at a steeper angle than this say nothing of the way the
/// second face leaves the first one's edge (the part of its way out that is
/// square to it).
const LEAST_ACROSS: f64 = 0.1;

/// A face at one of its edges.
#[derive(Clone, Copy)]
struct Side<'a> {
    solid: &'a Solid,
    face: FaceId,
    edge: &'a Edge,
    /// The loop runs against the edge.
    reversed: bool,
}

/// What a face is like at a point of its edge.
struct There {
    tangent: DVec3,
    normal: DVec3,
    /// The unit direction out of the face, square to the edge.
    out: DVec3,
    /// The normal curvature that way.
    bend: f64,
}

impl Side<'_> {
    fn at(&self, t: f64, p: DVec3) -> Option<There> {
        let tangent = self.edge.curve.d1(t).normalize_or_zero();
        let face = &self.solid.faces[self.face];
        let uv = face.surface.project(p);
        let normal = face.normal(uv);
        // The face lies on the left of its loop, seen against its normal.
        let along = if self.reversed { -tangent } else { tangent };
        let out = along.cross(normal).normalize_or_zero();
        let bend = super::normal_curvature(&face.surface, uv, normal, out)?;
        Some(There {
            tangent,
            normal,
            out,
            bend,
        })
    }
}

/// The faces at every edge, each as often as it uses the edge.
fn uses(solid: &Solid) -> Vec<Vec<(FaceId, bool)>> {
    let mut out = vec![Vec::new(); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            out[ce.edge].push((f, ce.reversed));
        }
    }
    out
}

/// The angle between two directions; exact near 0 and half a turn, where the
/// arc cosine is not.
fn between(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

/// How two faces meet at the points `p` and `q` of their edges.
fn reading((a, p): (&There, DVec3), (b, q): (&There, DVec3)) -> Gap {
    let t = a.tangent;
    // Into the first face reversed: the way a surface takes across the edge.
    // The second edge need not run exactly beside the first one; only the part
    // square to that counts.
    let (from, to) = (a.out, -(b.out - t * b.out.dot(t)));
    let (angle, is_same_side) = if to.length() < LEAST_ACROSS {
        let angle = between(a.normal, b.normal);
        let dot = a.normal.dot(b.normal);
        (angle.min(std::f64::consts::PI - angle), dot >= 0.0)
    } else {
        // Do both normals stand on the same side of the way across?
        let side = |n: DVec3, way: DVec3| n.dot(t.cross(way));
        let to = to.normalize();
        let same = side(a.normal, from) * side(b.normal, to) >= 0.0;
        (between(from, to), same)
    };
    // The curvatures of the joined surface: one side's against the same side.
    let bend = if is_same_side { b.bend } else { -b.bend };
    let scale = a.bend.abs().max(bend.abs());
    let curvature = if scale < CURVATURE_FLOOR {
        0.0
    } else {
        (a.bend - bend).abs() / scale
    };
    Gap {
        at: p,
        other: q,
        distance: p.distance(q),
        angle,
        curvature,
    }
}

/// What lies across a point of the first edge.
enum Across {
    Near(Gap),
    /// The second edge runs beside this point, out of reach.
    Apart([DVec3; 2]),
    /// The second edge has ended.
    Past,
}

impl Across {
    fn is_like(&self, other: &Across) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Where a face has no direction at the end of its edge (a pole), it is read
/// this part of the edge further in.
const BESIDE_END: f64 = 1e-3;

/// Reads along `edge` at `samples` places, its ends among them, closes in on
/// the places where the edges come out of reach, and on the largest reading of
/// each kind.
fn read(edge: &Edge, samples: usize, across: &dyn Fn(f64) -> Option<Across>) -> Read {
    let (t0, range) = (edge.t0, edge.t1 - edge.t0);
    let last = samples.max(3) - 1;
    let mut found: Vec<(f64, Across)> = Vec::new();
    for k in 0..=last {
        let share = k as f64 / last as f64;
        let inside = share.clamp(BESIDE_END, 1.0 - BESIDE_END);
        let place = |share: f64| {
            let t = t0 + range * share;
            across(t).map(|a| (t, a))
        };
        let Some(next) = place(share).or_else(|| place(inside)) else {
            continue;
        };
        if let Some((t, before)) = found.last() {
            if !before.is_like(&next.1) {
                let ends = border((*t, before), next.0, across);
                found.extend(ends);
            }
        }
        found.push(next);
    }
    let mut out = Read::default();
    let mut rest = found.into_iter().peekable();
    while let Some((t, first)) = rest.next() {
        let mut run = vec![(t, first)];
        while let Some(next) = rest.next_if(|n| n.1.is_like(&run[0].1)) {
            run.push(next);
        }
        let end = run[run.len() - 1].0;
        let long = length(&edge.curve, t, end);
        match run[0].1 {
            Across::Near(_) => {
                out.near += long;
                let near = |(t, a)| match a {
                    Across::Near(g) => Some((t, g)),
                    _ => None,
                };
                out.stretches
                    .push(run.into_iter().filter_map(near).collect());
            }
            Across::Apart(first) => {
                let mut widest = first;
                let wide = |w: &[DVec3; 2]| w[0].distance(w[1]);
                let mut points = Vec::new();
                for (_, a) in &run {
                    if let Across::Apart(w) = a {
                        points.push(w[0]);
                        if wide(w) > wide(&widest) {
                            widest = *w;
                        }
                    }
                }
                out.open.push(Open {
                    points,
                    length: long,
                    widest,
                });
            }
            Across::Past => {}
        }
    }
    peaks(&mut out.stretches, across);
    out
}

#[derive(Default)]
struct Read {
    stretches: Vec<Vec<(f64, Gap)>>,
    open: Vec<Open>,
    /// The length in reach.
    near: f64,
}

impl Read {
    fn connection(self, edges: [EdgeId; 2]) -> Connection {
        let plain = |s: Vec<(f64, Gap)>| s.into_iter().map(|(_, g)| g).collect();
        Connection {
            edges,
            stretches: self.stretches.into_iter().map(plain).collect(),
            open: self.open,
        }
    }
}

/// The places on both sides of the border between what is found at `from` and
/// something else at `to`.
fn border(
    (from, kind): (f64, &Across),
    to: f64,
    across: &dyn Fn(f64) -> Option<Across>,
) -> Vec<(f64, Across)> {
    let (mut a, mut b) = (from, to);
    let (mut before, mut after) = (None, None);
    for _ in 0..40 {
        let t = 0.5 * (a + b);
        match across(t) {
            Some(x) if x.is_like(kind) => (a, before) = (t, Some((t, x))),
            Some(x) => (b, after) = (t, Some((t, x))),
            None => break,
        }
    }
    before.into_iter().chain(after).collect()
}

/// Adds the largest reading of each kind, found between the samples beside
/// the largest one (golden section).
fn peaks(stretches: &mut [Vec<(f64, Gap)>], across: &dyn Fn(f64) -> Option<Across>) {
    let kinds: [fn(&Gap) -> f64; 3] = [|g| g.distance, |g| g.angle, |g| g.curvature];
    for of in kinds {
        let places = (stretches.iter().enumerate())
            .flat_map(|(s, list)| list.iter().enumerate().map(move |(k, g)| (s, k, of(&g.1))));
        let Some((s, k, most)) = places.max_by(|a, b| a.2.total_cmp(&b.2)) else {
            return;
        };
        let list = &stretches[s];
        let at = |k: usize| (list[k].0, of(&list[k].1));
        let (low, high) = (at(k.saturating_sub(1)), at((k + 1).min(list.len() - 1)));
        // Level all round: only rounding is left to find.
        if most - low.1.min(high.1) <= 1e-12 {
            continue;
        }
        let near = |t: f64| match across(t) {
            Some(Across::Near(g)) => Some(g),
            _ => None,
        };
        let value = |t: f64| near(t).map_or(f64::NEG_INFINITY, |g| of(&g));
        let (t, found) = highest(low.0, high.0, value);
        if let Some(gap) = near(t).filter(|_| found > most) {
            let list = &mut stretches[s];
            let place = list.partition_point(|x| x.0 < t);
            list.insert(place, (t, gap));
        }
    }
}

/// Every edge two different faces of `solid` share, with at least `samples`
/// readings along each: how faces already joined continue each other.
pub fn joints(solid: &Solid, samples: usize) -> Vec<Connection> {
    let mut out = Vec::new();
    for (e, uses) in uses(solid).iter().enumerate() {
        let &[(fa, ra), (fb, rb)] = uses.as_slice() else {
            continue;
        };
        if fa == fb {
            continue;
        }
        let edge = &solid.edges[e];
        let side = |face, reversed| Side {
            solid,
            face,
            edge,
            reversed,
        };
        let (a, b) = (side(fa, ra), side(fb, rb));
        let read = read(edge, samples, &|t| {
            let p = edge.eval(t);
            let (a, b) = (a.at(t, p)?, b.at(t, p)?);
            Some(Across::Near(reading((&a, p), (&b, p))))
        });
        if !read.stretches.is_empty() {
            out.push(read.connection([e, e]));
        }
    }
    out
}

/// A pair in reach along so many times the reach is a joint, however long the
/// edges are: two edges that only meet at a corner are not, they come apart
/// sooner.
const LONG: f64 = 10.0;

/// Every pair of free edges, one of `a` and one of `b` (of `a` alone when
/// `b` is `None`: two different edges), that run within `max_gap` of each
/// other along half of the shorter one or along a stretch that is long beside
/// the gap, with at least `samples` readings along the edge of `a`.
pub fn connections(a: &Solid, b: Option<&Solid>, max_gap: f64, samples: usize) -> Vec<Connection> {
    let other = b.unwrap_or(a);
    let free = |solid: &Solid| -> Vec<(EdgeId, FaceId, bool, f64)> {
        let uses = uses(solid);
        (solid.free_edges().into_iter())
            .filter_map(|e| {
                let (face, reversed) = *uses[e].first()?;
                let edge = &solid.edges[e];
                let long = length(&edge.curve, edge.t0, edge.t1);
                Some((e, face, reversed, long))
            })
            .collect()
    };
    let (free_a, free_b) = (free(a), free(other));
    let mut out = Vec::new();
    for &(ea, fa, ra, long_a) in &free_a {
        let edge = &a.edges[ea];
        let side_a = Side {
            solid: a,
            face: fa,
            edge,
            reversed: ra,
        };
        for &(eb, fb, rb, long_b) in &free_b {
            if b.is_none() && eb <= ea {
                continue;
            }
            let across = &other.edges[eb];
            let side_b = Side {
                solid: other,
                face: fb,
                edge: across,
                reversed: rb,
            };
            let read = read(edge, samples, &|t| {
                let p = edge.eval(t);
                let s = across.curve.project_in(p, across.t0, across.t1);
                let q = across.eval(s);
                let d = p.distance(q);
                if d <= max_gap {
                    let (a, b) = (side_a.at(t, p)?, side_b.at(s, q)?);
                    return Some(Across::Near(reading((&a, p), (&b, q))));
                }
                // The nearest point is the end of the edge, and that lies
                // rather behind than beside.
                let along = across.curve.d1(s).normalize_or_zero();
                Some(match (p - q).dot(along).abs() > 0.5 * d {
                    true => Across::Past,
                    false => Across::Apart([p, q]),
                })
            });
            let is_joint = read.near > 0.5 * long_a.min(long_b) || read.near > LONG * max_gap;
            if is_joint && !read.stretches.is_empty() {
                out.push(read.connection([ea, eb]));
            }
        }
    }
    out
}
