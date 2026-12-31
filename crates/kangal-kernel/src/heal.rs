// SPDX-License-Identifier: AGPL-3.0-or-later
//! Healing (docs/design/join.md): sheets that come within a merging distance of
//! each other but not within the kernel tolerance ([`tol::LINEAR`]) are moved
//! onto each other and sewn into one, as Surface Design's Healing
//! does.
//!
//! The kernel has no tolerant edges: a healed result is exact. The gaps
//! are closed by moving geometry, in five steps:
//!
//! 0. **Cuts.** A free edge that another face's edge runs along only in part
//!    is cut at that one's corners ([`splits`]).
//! 1. **Vertices.** The vertices of free edges closer than the merging
//!    distance become one, at the mean of their places.
//! 2. **Edges.** Two free edges with the same ends (after step 1) whose
//!    samples lie within the merging distance of each other become one
//!    curve, the mean of the two (a line between the ends when both are
//!    straight). Any other edge with a moved end is moved with it: a line is
//!    rebuilt through its ends, another curve is bent by the displacement of
//!    its ends, blended along it.
//! 3. **Faces.** A face that no longer holds all its edges takes a new
//!    surface through them: the plane through them when it was planar and
//!    they still lie in one, else the surface of a Fill of its boundary
//!    ([`crate::gsd_surface::fill`], shared, not copied), with the edges of
//!    its holes laid onto it ([`holes`]). No face may move by more than the merging
//!    distance ([`JoinError::Unhealable`]).
//! 4. **Sewing.** The healed sheets are joined ([`crate::sew::join`]).
//!
//! [`heal_with`] adds frozen elements, tangency and a report
//! (docs/design/gsd-depth.md §4).

mod clean;
pub mod faults;
mod holes;
mod report;
mod smooth;
mod splits;
#[cfg(test)]
mod tests_faults;
#[cfg(test)]
mod tests_parts;
#[cfg(test)]
mod tests_smooth;

pub use clean::{heal_clean, needless};
pub use report::{heal_with, Crease, Gap, HealReport, HealSpec, Healed};

use crate::brep::{BodyKind, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::sew::{join, JoinError, JoinOptions, Joined, MAX_MERGE_DISTANCE};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::collections::VecDeque;
use std::sync::Arc;

/// Samples per edge for matching, bending and the containment test.
const SAMPLES: usize = 24;

/// How often one face may be made anew while the holes of others move.
const MOST_VISITS: usize = 4;

/// Which faces of a sheet must keep their shape.
struct Freedom {
    frozen: Vec<bool>,
}

/// Heals the sheets `parts` with the merging distance of `options` and
/// sews them into one sheet (see the module notes); the parts `frozen` stay
/// as they are and the others move onto them. Faces and edges are traced to
/// their part as by [`join`].
pub fn heal(
    parts: &[&Solid],
    options: &JoinOptions,
    frozen: &[usize],
) -> Result<Joined, JoinError> {
    heal_in(parts, options, frozen, true)
}

/// [`heal`]; without `partial` the gaps along part of an edge are closed only
/// where the sheets cannot be healed with those gaps left.
fn heal_in(
    parts: &[&Solid],
    options: &JoinOptions,
    frozen: &[usize],
    partial: bool,
) -> Result<Joined, JoinError> {
    if !partial {
        let whole = moved_and_sewn(parts, options, frozen, false);
        // What is wrong with the input stays wrong with cuts.
        if !matches!(
            whole,
            Err(JoinError::Gap { .. }
                | JoinError::Inexact { .. }
                | JoinError::Unhealable { .. }
                | JoinError::Invalid(_))
        ) {
            return whole;
        }
    }
    moved_and_sewn(parts, options, frozen, true)
}

fn moved_and_sewn(
    parts: &[&Solid],
    options: &JoinOptions,
    frozen: &[usize],
    partial: bool,
) -> Result<Joined, JoinError> {
    if parts.is_empty() {
        return Err(JoinError::Empty);
    }
    let d = options.distance;
    if !(d > 0.0 && d <= MAX_MERGE_DISTANCE) {
        return Err(JoinError::BadDistance);
    }
    for (index, p) in parts.iter().enumerate() {
        if p.kind() != Some(BodyKind::Sheet) {
            return Err(JoinError::NotJoinable { index });
        }
    }
    // Free-form elements move onto their neighbours within the distance
    // (as Join does): no face is refitted, round rims included.
    if let Ok(joined) = join(parts, options) {
        let kept = joined.faces.iter().enumerate().all(|(f, &(k, g))| {
            !frozen.contains(&k) || joined.body.faces[f].surface == parts[k].faces[g].surface
        });
        if kept {
            return Ok(joined);
        }
    }
    let mut origin_faces = Vec::new();
    let mut origin_edges = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        origin_faces.extend((0..p.faces.len()).map(|f| (k, f)));
        origin_edges.extend((0..p.edges.len()).map(|e| (k, e)));
    }
    let mut before = Solid::side_by_side(parts);
    // 0. Cuts.
    if partial {
        splits::split(&mut before, &mut origin_edges, d);
    }
    let before = before;
    // Which edges and vertices belong to a frozen part.
    let still: Vec<bool> = origin_edges
        .iter()
        .map(|(k, _)| frozen.contains(k))
        .collect();
    let mut pinned = vec![false; before.vertices.len()];
    for (e, edge) in before.edges.iter().enumerate() {
        if still[e] {
            pinned[edge.start] = true;
            pinned[edge.end] = true;
        }
    }
    let mut s = before.clone();
    // 1. Vertices.
    let free = s.free_edges();
    let mut ends: Vec<VertexId> = free
        .iter()
        .flat_map(|&e| [s.edges[e].start, s.edges[e].end])
        .collect();
    ends.sort_unstable();
    ends.dedup();
    let mut parent: Vec<usize> = (0..s.vertices.len()).collect();
    for (i, &a) in ends.iter().enumerate() {
        for &b in &ends[i + 1..] {
            if s.vertices[a].distance(s.vertices[b]) <= d {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut sum = vec![(DVec3::ZERO, 0usize); s.vertices.len()];
    let mut anchored = vec![false; s.vertices.len()];
    for v in 0..s.vertices.len() {
        let r = find(&mut parent, v);
        anchored[r] |= pinned[v];
    }
    for v in 0..s.vertices.len() {
        let r = find(&mut parent, v);
        // Beside a frozen vertex the others do not count.
        if anchored[r] && !pinned[v] {
            continue;
        }
        sum[r].0 += s.vertices[v];
        sum[r].1 += 1;
    }
    for v in 0..s.vertices.len() {
        let r = find(&mut parent, v);
        s.vertices[v] = sum[r].0 / sum[r].1 as f64;
    }
    for e in &mut s.edges {
        e.start = find(&mut parent, e.start);
        e.end = find(&mut parent, e.end);
    }
    // 2. Edges: pairs of free edges made one curve, then the rest moved
    // with their ends.
    let mut changed = vec![false; s.edges.len()];
    let mut paired = vec![false; s.edges.len()];
    // The edge each paired edge runs along, and whether the other way.
    let mut twin: Vec<Option<(EdgeId, bool)>> = vec![None; s.edges.len()];
    for (i, &a) in free.iter().enumerate() {
        if paired[a] {
            continue;
        }
        for &b in &free[i + 1..] {
            if paired[b] {
                continue;
            }
            let (ea, eb) = (&before.edges[a], &before.edges[b]);
            let (sa, ta) = (s.edges[a].start, s.edges[a].end);
            let (sb, tb) = (s.edges[b].start, s.edges[b].end);
            let closed = sa == ta;
            let mut along = sa == sb && ta == tb;
            let against = sa == tb && ta == sb;
            if !(along || against) {
                continue;
            }
            let pa = samples(ea);
            let fits = |q: &[DVec3]| pa.iter().zip(q).all(|(p, q)| p.distance(*q) <= d);
            let forward = samples(eb);
            let mut backward = forward.clone();
            backward.reverse();
            // Between the same ends the places beside each other count, not
            // the pace of the two curves.
            let beside = || -> Vec<DVec3> {
                pa.iter()
                    .map(|p| crate::sew::snap::nearest_on(eb, *p))
                    .collect()
            };
            // A closed edge (a round rim) may run either way round.
            let pb = if closed {
                if fits(&forward) {
                    forward
                } else if fits(&backward) {
                    along = false;
                    backward
                } else {
                    continue;
                }
            } else if fits(if along { &forward } else { &backward }) {
                if along {
                    forward
                } else {
                    backward
                }
            } else if !partial {
                continue;
            } else {
                // Both ways: a curve may turn away from the middle of the
                // other one.
                let back = |q: &DVec3| crate::sew::snap::nearest_on(ea, *q).distance(*q) <= d;
                if !forward.iter().all(back) {
                    continue;
                }
                beside()
            };
            if !fits(&pb) {
                continue;
            }
            paired[a] = true;
            paired[b] = true;
            twin[a] = Some((b, !along));
            twin[b] = Some((a, !along));
            if pa
                .iter()
                .zip(&pb)
                .all(|(p, q)| p.distance(*q) <= tol::LINEAR)
            {
                // Already one curve, but for the ends.
                if s.vertices[sa].distance(before.vertices[ea.start]) <= tol::LINEAR
                    && s.vertices[ta].distance(before.vertices[ea.end]) <= tol::LINEAR
                {
                    break;
                }
            }
            let (p0, p1) = (s.vertices[sa], s.vertices[ta]);
            let straight = matches!(ea.curve, Curve::Line(_)) && matches!(eb.curve, Curve::Line(_));
            let (curve, range) = if still[a] {
                (ea.curve.clone(), [ea.t0, ea.t1])
            } else if still[b] && along {
                (eb.curve.clone(), [eb.t0, eb.t1])
            } else if still[b] {
                eb.curve.reversed_over([eb.t0, eb.t1])
            } else {
                let mean: Vec<DVec3> = pa.iter().zip(&pb).map(|(p, q)| 0.5 * (*p + *q)).collect();
                through(&mean, p0, p1, straight)?
            };
            for (e, rev) in [(a, false), (b, !along)] {
                let (c, r) = if rev {
                    curve.reversed_over(range)
                } else {
                    (curve.clone(), range)
                };
                let edge = &mut s.edges[e];
                edge.curve = c;
                edge.t0 = r[0];
                edge.t1 = r[1];
                changed[e] = true;
            }
            break;
        }
    }
    for e in 0..s.edges.len() {
        if changed[e] {
            continue;
        }
        let old = &before.edges[e];
        let (p0, p1) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
        let (d0, d1) = (
            p0 - before.vertices[old.start],
            p1 - before.vertices[old.end],
        );
        if d0.length() <= tol::LINEAR && d1.length() <= tol::LINEAR {
            continue;
        }
        let (curve, range) = bent(old, d0, d1)?;
        let edge = &mut s.edges[e];
        edge.curve = curve;
        edge.t0 = range[0];
        edge.t1 = range[1];
        changed[e] = true;
    }
    // 3. Faces.
    let mut todo: VecDeque<FaceId> = (0..s.faces.len())
        .filter(|&f| s.faces[f].loops.iter().flatten().any(|ce| changed[ce.edge]))
        .collect();
    let mut visits = vec![0usize; s.faces.len()];
    while let Some(f) = todo.pop_front() {
        if holds(&s, f, &s.faces[f].surface) {
            continue;
        }
        visits[f] += 1;
        if visits[f] > MOST_VISITS {
            return Err(JoinError::Unhealable { gap: 0.0 });
        }
        if frozen.contains(&origin_faces[f].0) {
            return Err(JoinError::Frozen {
                index: origin_faces[f].0,
            });
        }
        let surface = refit(&s, f)?;
        let next = holes::follow(&mut s, f, &surface, &twin, &still, &origin_edges)?;
        todo.extend(next);
        if !holds(&s, f, &surface) {
            return Err(JoinError::Unhealable { gap: d });
        }
        // The new surface faces the way the old face did, and keeps within
        // the merging distance of it.
        let old = &before.faces[f];
        let probe = edge_points(&s, f);
        let mut moved: f64 = 0.0;
        for p in edge_points(&before, f) {
            moved = moved.max(surface.distance(p));
        }
        let inner = inner_points(&surface);
        for p in &inner {
            moved = moved.max(old.surface.distance(*p));
        }
        if moved > d + tol::LINEAR {
            return Err(JoinError::Unhealable { gap: moved });
        }
        let at = inner.first().copied().unwrap_or(probe[0]);
        let want = old.normal(old.surface.project(at));
        let got = surface.normal(surface.project(at));
        s.faces[f].reversed = got.dot(want) < 0.0;
        s.faces[f].surface = surface;
    }
    // 4. Sewing.
    let mut joined = join(&[&s], options)?;
    joined.faces = joined.faces.iter().map(|&(_, g)| origin_faces[g]).collect();
    joined.edges = joined.edges.iter().map(|&(_, g)| origin_edges[g]).collect();
    Ok(joined)
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Points along an edge from its start to its end, evenly in parameter.
fn samples(e: &crate::brep::Edge) -> Vec<DVec3> {
    (0..=SAMPLES)
        .map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / SAMPLES as f64))
        .collect()
}

/// `edge` with its ends moved by `d0` and `d1`: what lies between goes with
/// them in proportion.
fn bent(edge: &crate::brep::Edge, d0: DVec3, d1: DVec3) -> Result<(Curve, [f64; 2]), JoinError> {
    let mut points = samples(edge);
    let (p0, p1) = (points[0] + d0, points[SAMPLES] + d1);
    for (k, p) in points.iter_mut().enumerate() {
        let f = k as f64 / SAMPLES as f64;
        *p += d0 * (1.0 - f) + d1 * f;
    }
    through(&points, p0, p1, matches!(edge.curve, Curve::Line(_)))
}

/// The curve through `points` from `p0` to `p1` exactly: the line between
/// the ends when `straight`, else the cubic through the points.
fn through(
    points: &[DVec3],
    p0: DVec3,
    p1: DVec3,
    straight: bool,
) -> Result<(Curve, [f64; 2]), JoinError> {
    if straight {
        let l = Line::through(p0, p1);
        return Ok((Curve::Line(l), [0.0, p0.distance(p1)]));
    }
    let mut pts = points.to_vec();
    let n = pts.len();
    pts[0] = p0;
    pts[n - 1] = p1;
    let c = BsplineCurve::interpolate(&pts, &Interpolation::default())
        .map_err(|_| JoinError::Unhealable { gap: 0.0 })?;
    let dom = c.domain();
    Ok((Curve::Bspline(Arc::new(c)), dom))
}

/// Points along every edge of face `f`.
fn edge_points(s: &Solid, f: FaceId) -> Vec<DVec3> {
    loop_points(s, &s.faces[f].loops)
}

/// Points of the edges of `loops`, each edge once.
fn loop_points(s: &Solid, loops: &[Vec<crate::brep::CoEdge>]) -> Vec<DVec3> {
    let mut edges: Vec<EdgeId> = loops.iter().flatten().map(|c| c.edge).collect();
    edges.sort_unstable();
    edges.dedup();
    edges.iter().flat_map(|&e| samples(&s.edges[e])).collect()
}

/// Does `surface` hold every edge of face `f` within the tolerance?
fn holds(s: &Solid, f: FaceId, surface: &Surface) -> bool {
    edge_points(s, f)
        .iter()
        .all(|p| surface.distance(*p) <= tol::LINEAR)
}

/// Points spread over the parameter rectangle of a bounded surface (none
/// for an unbounded one).
fn inner_points(surface: &Surface) -> Vec<DVec3> {
    let Surface::Bspline(b) = surface else {
        return Vec::new();
    };
    let [du, dv] = b.domain();
    let mut out = Vec::new();
    for i in 1..8 {
        for j in 1..8 {
            let u = du[0] + (du[1] - du[0]) * i as f64 / 8.0;
            let v = dv[0] + (dv[1] - dv[0]) * j as f64 / 8.0;
            out.push(b.eval(glam::DVec2::new(u, v)));
        }
    }
    out
}

/// A surface through the edges of face `f`: the plane through them when
/// the face is planar and they lie in one, else Fill's surface of its
/// outline (the holes follow, [`holes`]).
fn refit(s: &Solid, f: FaceId) -> Result<Surface, JoinError> {
    let face = &s.faces[f];
    let flat = |loops: &[Vec<crate::brep::CoEdge>], old: &Plane| {
        let pts = loop_points(s, loops);
        let c = pts.iter().copied().sum::<DVec3>() / pts.len() as f64;
        let mut a = DVec3::ZERO;
        for lp in loops {
            let ring: Vec<DVec3> = lp
                .iter()
                .map(|ce| s.vertices[s.coedge_start(*ce)])
                .collect();
            for k in 0..ring.len() {
                a += (ring[k] - c).cross(ring[(k + 1) % ring.len()] - c);
            }
        }
        let n = if a.dot(old.normal()) < 0.0 { -a } else { a };
        let n = n.try_normalize()?;
        let level = |p: &DVec3| (*p - c).dot(n).abs() <= 0.5 * tol::LINEAR;
        pts.iter().all(level).then(|| {
            let x = (old.x - n * old.x.dot(n)).normalize();
            Surface::Plane(Plane {
                origin: c,
                x,
                y: n.cross(x),
            })
        })
    };
    if let Surface::Plane(old) = &face.surface {
        // With its holes, else the plane of the outline: the holes follow.
        let made = flat(&face.loops, old).or_else(|| flat(face.loops.get(..1)?, old));
        if let Some(plane) = made {
            return Ok(plane);
        }
    }
    let lp = face
        .loops
        .first()
        .ok_or(JoinError::Unhealable { gap: 0.0 })?;
    let pieces: Vec<crate::wireframe::Piece> = lp
        .iter()
        .map(|ce| {
            let e = &s.edges[ce.edge];
            let range = if ce.reversed {
                [e.t1, e.t0]
            } else {
                [e.t0, e.t1]
            };
            (e.curve.clone(), range)
        })
        .collect();
    let unhealable = |_| JoinError::Unhealable { gap: 0.0 };
    let chain = crate::gsd_surface::chain(&pieces).map_err(unhealable)?;
    let filled = crate::gsd_surface::fill(&chain).map_err(unhealable)?;
    match &filled.faces[..] {
        [one] => Ok(one.surface.clone()),
        _ => Err(JoinError::Unhealable { gap: 0.0 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::planar_sheet;
    use crate::profile::{Loop, Region};
    use glam::DVec2;

    /// A square plate in the plane z = 0 from x0 to x0 + 10.
    fn plate(x0: f64) -> Solid {
        let plane = Plane {
            origin: DVec3::new(x0, 0.0, 0.0),
            x: DVec3::X,
            y: DVec3::Y,
        };
        let rect = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
        ];
        let region = Region {
            outer: Loop::polygon(rect, vec![0, 1, 2, 3]),
            holes: Vec::new(),
        };
        planar_sheet(&plane, &[region]).unwrap()
    }

    /// Two plates 0.01 apart: Join refuses them, Healing at 0.02 sews them
    /// into one sheet of two faces.
    #[test]
    fn plates_a_hundredth_apart_are_healed_into_one() {
        let (a, b) = (plate(0.0), plate(10.01));
        let opts = JoinOptions {
            distance: 0.02,
            ..JoinOptions::default()
        };
        assert!(matches!(
            join(&[&a, &b], &opts),
            Err(JoinError::Inexact { .. })
        ));
        let healed = heal(&[&a, &b], &opts, &[]).unwrap();
        assert_eq!(healed.body.faces.len(), 2);
        assert_eq!(healed.body.free_edges().len(), 6);
        assert_eq!(healed.faces, vec![(0, 0), (1, 0)]);
    }

    /// A gap wider than the merging distance is left open.
    #[test]
    fn a_wide_gap_is_not_healed() {
        let (a, b) = (plate(0.0), plate(10.5));
        assert!(heal(&[&a, &b], &JoinOptions::default(), &[]).is_err());
    }
}
