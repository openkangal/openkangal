// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps up to the merging distance closed before sewing (docs/design/join.md,
//! "Merging distance"). The kernel has no tolerant edges, so Join closes a
//! gap wider than [`tol::LINEAR`] and within the merging distance by moving
//! geometry, so that Join merges the elements within that distance:
//!
//! - A free edge is **flexible** when its face is an untrimmed clamped
//!   B-spline patch (every edge of the face runs along a side of its
//!   domain: Fill, Multi-sections Surface, Blend, Sweep, Rebuild...); any
//!   other free edge is **rigid** (analytic faces, trimmed faces).
//! - A flexible edge moves onto the free edges of the other elements it
//!   lies within the merging distance of, when those are rigid or come
//!   from an earlier element (between two flexible edges the first element
//!   stays, as the first vertex does when vertices merge).
//! - Its vertices move onto those edges (onto their vertices when one is
//!   within the distance), the face's side is snapped onto them
//!   ([`BsplineSurface::snap_side`]), and every edge of the face takes the
//!   new iso-curve. Other faces of the element at a moved vertex move their
//!   corner with it.
//!
//! Nothing moves more than the merging distance. When an element cannot be
//! moved this way the gap stays and Join reports it (Healing then).

use crate::brep::{Edge, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineSurface, PatchSide};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Samples per edge for the closeness test.
const SAMPLES: usize = 16;

/// A free edge of one of the elements.
struct Free {
    part: usize,
    edge: EdgeId,
    /// The side of its face it runs along, when it is flexible.
    side: Option<PatchSide>,
    samples: Vec<DVec3>,
    lo: DVec3,
    hi: DVec3,
}

/// The side of `b`'s domain that `edge` runs along.
fn side_of(b: &BsplineSurface, edge: &Edge) -> Option<PatchSide> {
    let dom = b.domain();
    let uvs: Vec<(DVec2, DVec3)> = (0..=8)
        .map(|k| {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0);
            (b.project(p), p)
        })
        .collect();
    if uvs
        .iter()
        .any(|(uv, p)| b.eval(*uv).distance(*p) > 10.0 * tol::LINEAR)
    {
        return None;
    }
    for dir in 0..2 {
        let width = dom[dir][1] - dom[dir][0];
        for end in [false, true] {
            let at = dom[dir][usize::from(end)];
            if uvs
                .iter()
                .all(|(uv, _)| (uv[dir] - at).abs() <= 1e-6 * width)
            {
                return Some(PatchSide { dir, end });
            }
        }
    }
    None
}

/// The sides of face `f` its edges run along, when it is an untrimmed
/// clamped B-spline patch.
pub(crate) fn patch_sides(s: &Solid, f: FaceId) -> Option<BTreeMap<EdgeId, PatchSide>> {
    let face = &s.faces[f];
    let Surface::Bspline(b) = &face.surface else {
        return None;
    };
    if b.periodic() != [false, false] || face.loops.len() != 1 {
        return None;
    }
    let mut sides = BTreeMap::new();
    for ce in face.loops.iter().flatten() {
        let edge = &s.edges[ce.edge];
        if edge.seam {
            return None;
        }
        sides.insert(ce.edge, side_of(b, edge)?);
    }
    Some(sides)
}

/// The corner of `b`'s domain at `p`.
fn corner_of(b: &BsplineSurface, p: DVec3) -> Option<[bool; 2]> {
    let dom = b.domain();
    for a in [false, true] {
        for c in [false, true] {
            let uv = DVec2::new(dom[0][usize::from(a)], dom[1][usize::from(c)]);
            if b.eval(uv).distance(p) <= 10.0 * tol::LINEAR {
                return Some([a, c]);
            }
        }
    }
    None
}

pub(crate) fn nearest_on(edge: &Edge, p: DVec3) -> DVec3 {
    edge.eval(edge.curve.project_in(p, edge.t0, edge.t1))
}

/// The elements with the gaps between them closed (see the module notes),
/// or `None` when there is nothing to close this way or an element cannot
/// be moved.
pub(crate) fn snapped(parts: &[&Solid], d: f64) -> Option<Vec<Solid>> {
    let mut sides: Vec<BTreeMap<FaceId, Option<BTreeMap<EdgeId, PatchSide>>>> =
        vec![BTreeMap::new(); parts.len()];
    let mut sides_of = |k: usize, f: FaceId| -> Option<BTreeMap<EdgeId, PatchSide>> {
        sides[k]
            .entry(f)
            .or_insert_with(|| patch_sides(parts[k], f))
            .clone()
    };
    let mut free = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        for e in p.free_edges() {
            let face = p.edge_faces(e)[0];
            let side = sides_of(k, face).and_then(|m| m.get(&e).copied());
            let edge = &p.edges[e];
            let samples: Vec<DVec3> = (0..=SAMPLES)
                .map(|i| edge.eval(edge.t0 + (edge.t1 - edge.t0) * i as f64 / SAMPLES as f64))
                .collect();
            let lo = samples.iter().fold(DVec3::INFINITY, |a, q| a.min(*q));
            let hi = samples.iter().fold(DVec3::NEG_INFINITY, |a, q| a.max(*q));
            free.push(Free {
                part: k,
                edge: e,
                side,
                samples,
                lo,
                hi,
            });
        }
    }
    let edge_of = |i: usize| &parts[free[i].part].edges[free[i].edge];
    // The nearest point to `p` on the edges `cands`, and its distance.
    let nearest = |p: DVec3, cands: &[usize]| -> Option<(DVec3, f64)> {
        cands
            .iter()
            .map(|&i| {
                let q = nearest_on(edge_of(i), p);
                (q, q.distance(p))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    // The edges each flexible edge moves onto.
    let mut onto: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, a) in free.iter().enumerate() {
        if a.side.is_none() {
            continue;
        }
        let cands: Vec<usize> = free
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.part != a.part
                    && (b.side.is_none() || b.part < a.part)
                    && (a.lo - DVec3::splat(d)).cmple(b.hi).all()
                    && (b.lo - DVec3::splat(d)).cmple(a.hi).all()
            })
            .map(|(j, _)| j)
            .collect();
        if cands.is_empty() {
            continue;
        }
        let mut widest: f64 = 0.0;
        let mut within = true;
        for p in &a.samples {
            match nearest(*p, &cands) {
                Some((_, gap)) if gap <= d => widest = widest.max(gap),
                _ => {
                    within = false;
                    break;
                }
            }
        }
        if within && widest > 0.1 * tol::LINEAR {
            onto.insert(i, cands);
        }
    }
    if onto.is_empty() {
        return None;
    }
    // New places of their vertices: a vertex of the edges moved onto when
    // one is within the distance, else the nearest point of those edges.
    let mut vertex_cands: BTreeMap<(usize, VertexId), BTreeSet<usize>> = BTreeMap::new();
    for (&i, cands) in &onto {
        let e = edge_of(i);
        for v in [e.start, e.end] {
            vertex_cands
                .entry((free[i].part, v))
                .or_default()
                .extend(cands.iter().copied());
        }
    }
    let mut moved: BTreeMap<(usize, VertexId), DVec3> = BTreeMap::new();
    for (&(k, v), cands) in &vertex_cands {
        let p = parts[k].vertices[v];
        let cands: Vec<usize> = cands.iter().copied().collect();
        let corner = cands
            .iter()
            .flat_map(|&i| {
                let e = edge_of(i);
                let pts = &parts[free[i].part].vertices;
                [pts[e.start], pts[e.end]]
            })
            .map(|q| (q, q.distance(p)))
            .filter(|(_, g)| *g <= d)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let to = match corner {
            Some((q, _)) => q,
            None => match nearest(p, &cands) {
                Some((q, g)) if g <= d => q,
                _ => return None,
            },
        };
        if to.distance(p) > tol::LINEAR * 1e-3 {
            moved.insert((k, v), to);
        }
    }
    let mut out: Vec<Solid> = parts.iter().map(|p| (*p).clone()).collect();
    for (k, part) in parts.iter().enumerate() {
        let slaves: Vec<usize> = onto
            .keys()
            .copied()
            .filter(|&i| free[i].part == k)
            .collect();
        let touched: BTreeSet<VertexId> = moved
            .keys()
            .filter(|(kk, _)| *kk == k)
            .map(|&(_, v)| v)
            .collect();
        if slaves.is_empty() && touched.is_empty() {
            continue;
        }
        let place = |v: VertexId| moved.get(&(k, v)).copied().unwrap_or(part.vertices[v]);
        // The faces that change: those along a moved edge or at a moved
        // vertex.
        let mut faces: BTreeSet<FaceId> = BTreeSet::new();
        for &i in &slaves {
            faces.insert(part.edge_faces(free[i].edge)[0]);
        }
        for (f, face) in part.faces.iter().enumerate() {
            let at = face.loops.iter().flatten().any(|ce| {
                let e = &part.edges[ce.edge];
                touched.contains(&e.start) || touched.contains(&e.end)
            });
            if at {
                faces.insert(f);
            }
        }
        let mut surfaces: BTreeMap<FaceId, BsplineSurface> = BTreeMap::new();
        for &f in &faces {
            let face_sides = sides_of(k, f)?;
            let Surface::Bspline(b) = &part.faces[f].surface else {
                return None;
            };
            let mut nb = (**b).clone();
            // Corners first: the sides then keep them.
            let mut corners: BTreeSet<VertexId> = BTreeSet::new();
            for &e in face_sides.keys() {
                let edge = &part.edges[e];
                corners.extend(
                    [edge.start, edge.end]
                        .into_iter()
                        .filter(|v| touched.contains(v)),
                );
            }
            for v in corners {
                let corner = corner_of(b, part.vertices[v])?;
                nb = nb.with_corner(corner, place(v))?;
            }
            // The sides holding moved edges, onto the edges they move onto.
            let mut side_cands: BTreeMap<(usize, bool), Vec<usize>> = BTreeMap::new();
            for &i in &slaves {
                if part.edge_faces(free[i].edge)[0] != f {
                    continue;
                }
                let side = free[i].side?;
                side_cands
                    .entry((side.dir, side.end))
                    .or_default()
                    .extend(onto[&i].iter().copied());
            }
            for ((dir, end), cands) in side_cands {
                let target = |p: DVec3| match nearest(p, &cands) {
                    Some((q, g)) if g <= d => q,
                    _ => p,
                };
                let snapped = nb.snap_side(PatchSide { dir, end }, &target)?;
                if snapped.moved > d + tol::LINEAR {
                    return None;
                }
                nb = snapped.surface;
            }
            surfaces.insert(f, nb);
        }
        // Every edge of a changed face: the new iso-curve between its
        // vertices' new places.
        let s = &mut out[k];
        let mut done: BTreeSet<EdgeId> = BTreeSet::new();
        for (&f, nb) in &surfaces {
            for (&e, side) in &sides_of(k, f)? {
                if !done.insert(e) {
                    continue;
                }
                let at = nb.domain()[side.dir][usize::from(side.end)];
                let iso = nb.iso(side.dir, at).ok()?;
                let edge = &part.edges[e];
                let (a, b) = (place(edge.start), place(edge.end));
                let mut curve = iso;
                let mut t0 = curve.closest(a).0;
                let mut t1 = curve.closest(b).0;
                if t1 < t0 {
                    curve = curve.reversed();
                    t0 = curve.closest(a).0;
                    t1 = curve.closest(b).0;
                }
                if curve.eval(t0).distance(a) > 0.1 * tol::LINEAR
                    || curve.eval(t1).distance(b) > 0.1 * tol::LINEAR
                    || t1 <= t0
                {
                    return None;
                }
                let new = &mut s.edges[e];
                new.curve = Curve::Bspline(Arc::new(curve));
                new.t0 = t0;
                new.t1 = t1;
            }
            s.faces[f].surface = Surface::Bspline(Arc::new(nb.clone()));
        }
        for &v in &touched {
            s.vertices[v] = place(v);
        }
    }
    Some(out)
}
