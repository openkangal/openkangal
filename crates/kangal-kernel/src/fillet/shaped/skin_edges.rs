// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges of a sheet rounded without a solid (docs/design/fillet-options.md
//! §12). A sheet has no inside: the ball lies where the two faces make the
//! smaller angle.
//!
//! The work is that of a solid. What a solid has and a sheet lacks is a face
//! for a round to end on at the border. Where every border lies in a plane the
//! sheet is closed with planar caps, rounded as a solid and opened again: the
//! caps are where the rounds' ends lie anyway. Else a narrow flat flange
//! stands for a while at each end of a rounded edge on the border, on the
//! side away from the ball.

use super::super::earlier::{edge_through, middle};
use super::super::general::{chain_through, drop_edges, foot};
use super::super::{FilletError, FilletFace, Filleted};
use super::{fillet_spec, swept, FilletSpec};
use crate::body::{assign_shells, extract_faces};
use crate::brep::{CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineCurve, Interpolation};
use crate::check::check_sheet;
use crate::curve::Curve;
use crate::dressup::{local, propagate, unique};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::surface_solid::close_flat;
use crate::tol;
use glam::DVec3;
use std::sync::Arc;

/// A flange's width as a share of the shorter border edge beside it, and at
/// most (mm).
const WIDE: f64 = 0.02;
const WIDEST: f64 = 1.0;
/// Places a flange's outer edge is laid through.
const PLACES: usize = 16;
/// The two borders at an end lie in one plane this well (mm).
const FLAT: f64 = 10.0 * tol::LINEAR;
/// The sine of the least angle between a skin and its flange.
const STEEP: f64 = 0.05;

const BORDER: &str = "it lies on the border of the surface, with one face beside it only";
const NOT_FLAT: &str = "it ends where the border of the surface does not lie in one plane, so nothing tells how the round ends there (stop the round before the border, or cut the border flat)";
const SMOOTH: &str = "the two faces beside it go on into each other smoothly";
const GOES_ON: &str = "it goes on smoothly into the border of the surface";

fn unsupported(sheet: &Solid, edge: EdgeId, what: &'static str) -> FilletError {
    FilletError::Unsupported {
        edge,
        faces: sheet.edge_faces(edge),
        what,
    }
}

/// `edges` of `sheet` rounded as `spec` says.
pub(super) fn fillet_skin(
    sheet: &Solid,
    edges: &[EdgeId],
    spec: &FilletSpec,
) -> Result<Filleted, FilletError> {
    if edges.is_empty() {
        return Err(FilletError::NoEdges);
    }
    check_sheet(sheet).map_err(FilletError::InvalidInput)?;
    let ids = (edges.iter())
        .chain(&spec.keep)
        .chain(spec.own_size.iter().map(|o| &o.0))
        .chain(spec.corners.own.iter().map(|o| &o.edge));
    if let Some(&e) = ids.into_iter().find(|&&e| e >= sheet.edges.len()) {
        return Err(FilletError::UnknownEdge(e));
    }
    let free = sheet.free_edges();
    if let Some(&e) = edges.iter().find(|e| free.contains(e)) {
        return Err(unsupported(sheet, e, BORDER));
    }
    let made = match capped(sheet, edges, spec) {
        Some(Ok(made)) => made,
        // A cap may lie in the way where a flange does not.
        Some(Err(first)) => flanged(sheet, edges, spec).map_err(|_| first)?,
        None => flanged(sheet, edges, spec)?,
    };
    match made.edges.iter().find(|e| free.contains(e)) {
        Some(_) => Err(unsupported(sheet, edges[0], GOES_ON)),
        None => Ok(made),
    }
}

/// The sheet closed with planar caps, rounded and opened again; `None` when
/// they do not close it.
fn capped(
    sheet: &Solid,
    edges: &[EdgeId],
    spec: &FilletSpec,
) -> Option<Result<Filleted, FilletError>> {
    let closed = close_flat(sheet).ok()?.solid;
    // Closing may have turned the faces over.
    let turned = closed.faces[0].reversed != sheet.faces[0].reversed;
    let made = fillet_spec(&closed, edges, spec);
    Some(made.and_then(|made| opened(made, sheet.faces.len(), turned)))
}

/// `made` without what comes from faces after the first `own`, as a sheet,
/// turned over if it was before.
fn opened(made: Filleted, own: usize, turned: bool) -> Result<Filleted, FilletError> {
    let stays = |f: &FilletFace| !matches!(f, FilletFace::Input { face, .. } if *face >= own);
    let keep: Vec<FaceId> = (0..made.faces.len())
        .filter(|&f| stays(&made.faces[f]))
        .collect();
    let lost = || FilletError::DoesNotFit { faces: Vec::new() };
    let mut sheet = extract_faces(&made.solid, &keep).map_err(|_| lost())?.sheet;
    if turned {
        sheet.invert_faces();
    }
    check_sheet(&sheet).map_err(FilletError::InvalidResult)?;
    Ok(Filleted {
        solid: sheet,
        faces: keep.iter().map(|&f| made.faces[f].clone()).collect(),
        edges: made.edges,
    })
}

/// The edges sorted by the side of the faces' normals the ball lies on, first
/// those where it lies in front.
fn by_side(sheet: &Solid, edges: &[EdgeId]) -> Result<[Vec<EdgeId>; 2], FilletError> {
    let mut out = [Vec::new(), Vec::new()];
    for &e in edges {
        let used = sheet.edge_faces(e);
        let [f, g] = used[..] else {
            return Err(unsupported(sheet, e, BORDER));
        };
        let reversed = |f: FaceId| {
            let mut around = sheet.faces[f].loops.iter().flatten();
            around.any(|ce| ce.edge == e && ce.reversed)
        };
        let edge = &sheet.edges[e];
        let t = 0.5 * (edge.t0 + edge.t1);
        let (p, d) = (edge.eval(t), edge.curve.d1(t).normalize_or_zero());
        let (_, into) = local(sheet, f, reversed(f), p, d);
        let (normal, _) = local(sheet, g, reversed(g), p, d);
        let k = into.dot(normal);
        if k.abs() <= 1e-6 {
            return Err(unsupported(sheet, e, SMOOTH));
        }
        out[usize::from(k < 0.0)].push(e);
    }
    Ok(out)
}

/// The rounds of both sides, one side after the other.
fn flanged(sheet: &Solid, edges: &[EdgeId], spec: &FilletSpec) -> Result<Filleted, FilletError> {
    let list = if spec.options.minimal {
        unique(edges)
    } else {
        propagate(sheet, edges)
    };
    let free = sheet.free_edges();
    if list.iter().any(|e| free.contains(e)) {
        return Err(unsupported(sheet, edges[0], GOES_ON));
    }
    let [front, behind] = by_side(sheet, &list)?;
    if behind.is_empty() {
        return one_side(sheet, &front, spec, false);
    }
    if front.is_empty() {
        return one_side(sheet, &behind, spec, true);
    }
    let first = one_side(sheet, &front, spec, false)?;
    // The other edges, found where they were.
    let now = |e: EdgeId| edge_through(&first.solid, middle(sheet, e));
    let here = |e: EdgeId| {
        now(e).ok_or_else(|| FilletError::DoesNotFit {
            faces: sheet.edge_faces(e),
        })
    };
    let back: Vec<(EdgeId, EdgeId)> = (behind.iter())
        .map(|&e| Ok((here(e)?, e)))
        .collect::<Result<_, FilletError>>()?;
    let mut own = spec.clone();
    own.keep = spec.keep.iter().filter_map(|&e| now(e)).collect();
    own.own_size = (spec.own_size.iter())
        .filter_map(|&(e, x)| Some((now(e)?, x)))
        .collect();
    own.corners.own = (spec.corners.own.iter())
        .filter_map(|s| {
            Some(super::Setback {
                edge: now(s.edge)?,
                ..*s
            })
        })
        .collect();
    let picked: Vec<EdgeId> = back.iter().map(|x| x.0).collect();
    let second = one_side(&first.solid, &picked, &own, true)?;
    let was = |e: EdgeId| back.iter().find(|x| x.0 == e).map_or(e, |x| x.1);
    let faces = (second.faces.into_iter())
        .map(|f| match f {
            FilletFace::Input { face, modified } => match first.faces[face].clone() {
                FilletFace::Input {
                    face,
                    modified: before,
                } => FilletFace::Input {
                    face,
                    modified: before || modified,
                },
                other => other,
            },
            FilletFace::Fillet { edge, merged } => FilletFace::Fillet {
                edge: was(edge),
                merged: merged.into_iter().map(was).collect(),
            },
            FilletFace::Stop { edge, limit, side } => FilletFace::Stop {
                edge: was(edge),
                limit,
                side,
            },
            FilletFace::End { edge, vertex } => FilletFace::End {
                edge: was(edge),
                vertex,
            },
            corner => corner,
        })
        .collect();
    let mut all = first.edges;
    all.extend(second.edges.into_iter().map(was));
    // In the order they were asked for, whichever side went first.
    all.sort_by_key(|e| list.iter().position(|x| x == e).unwrap_or(usize::MAX));
    Ok(Filleted {
        solid: second.solid,
        faces,
        edges: all,
    })
}

/// The rounds of edges that are all hollow to the same side of the sheet, to
/// its back when `turned`.
fn one_side(
    sheet: &Solid,
    edges: &[EdgeId],
    spec: &FilletSpec,
    turned: bool,
) -> Result<Filleted, FilletError> {
    let mut work = sheet.clone();
    if turned {
        work.invert_faces();
    }
    let free = work.free_edges();
    let on_border =
        |v: VertexId| (free.iter()).any(|&e| work.edges[e].start == v || work.edges[e].end == v);
    // Every end of a chain on the border, with an edge of the chain.
    let mut ends: Vec<(VertexId, EdgeId)> = Vec::new();
    for &e in edges {
        let chain = chain_through(&work, e, true).map_err(|what| unsupported(sheet, e, what))?;
        if chain.closed {
            continue;
        }
        for i in [0, chain.edges.len()] {
            let v = chain.vertex(&work, i);
            if on_border(v) && !ends.iter().any(|x| x.0 == v) {
                ends.push((v, e));
            }
        }
    }
    let at: Vec<VertexId> = ends.iter().map(|x| x.0).collect();
    let cuts = part_borders(&mut work, &free, &at);
    for &(v, e) in &ends {
        if flange(&mut work, v).is_none() && spec.limits.is_empty() {
            return Err(unsupported(sheet, e, NOT_FLAT));
        }
    }
    assign_shells(&mut work);
    let made = swept(&work, edges, spec, &|_| None)?;
    let mut made = opened(made, sheet.faces.len(), turned)?;
    for p in cuts {
        mend(&mut made.solid, p);
    }
    check_sheet(&made.solid).map_err(FilletError::InvalidResult)?;
    Ok(made)
}

/// Parts border edges between two of the vertices `at`, so that each has a
/// piece of its own; where.
fn part_borders(work: &mut Solid, free: &[EdgeId], at: &[VertexId]) -> Vec<DVec3> {
    let mut out = Vec::new();
    for &e in free {
        let edge = &work.edges[e];
        let (closed, [t0, t1]) = (edge.is_closed(), [edge.t0, edge.t1]);
        if !(at.contains(&edge.start) && at.contains(&edge.end)) {
            continue;
        }
        let parts = if closed { 3 } else { 2 };
        // From the end, so that `e` keeps the first piece.
        for k in (1..parts).rev() {
            let t = t0 + (t1 - t0) * f64::from(k) / f64::from(parts);
            out.push(part(work, e, t));
        }
    }
    out
}

/// Parts border edge `e` at parameter `t`: it keeps the first piece.
fn part(work: &mut Solid, e: EdgeId, t: f64) -> DVec3 {
    let old = work.edges[e].clone();
    let p = old.eval(t);
    let v = work.add_vertex(p);
    let rest = work.add_edge(old.curve, [t, old.t1], v, old.end, false);
    let first = &mut work.edges[e];
    first.t1 = t;
    first.end = v;
    for lp in work.faces.iter_mut().flat_map(|f| f.loops.iter_mut()) {
        let Some(k) = lp.iter().position(|ce| ce.edge == e) else {
            continue;
        };
        if lp[k].reversed {
            lp.insert(k, CoEdge::rev(rest));
        } else {
            lp.insert(k + 1, CoEdge::fwd(rest));
        }
    }
    p
}

/// Joins the two pieces a border edge was parted into at `p`.
fn mend(sheet: &mut Solid, p: DVec3) {
    let uses = sheet.edge_use_counts();
    let here = |v: VertexId| sheet.vertices[v].distance(p) <= tol::LINEAR;
    let before = (0..sheet.edges.len()).find(|&e| uses[e] == 1 && here(sheet.edges[e].end));
    let after = (0..sheet.edges.len()).find(|&e| uses[e] == 1 && here(sheet.edges[e].start));
    let (Some(a), Some(b)) = (before, after) else {
        return;
    };
    let (first, rest) = (&sheet.edges[a], sheet.edges[b].clone());
    let touching = (sheet.edges.iter())
        .filter(|e| e.start == first.end || e.end == first.end)
        .count();
    if a == b || touching != 2 || first.t1 != rest.t0 || first.end != rest.start {
        return;
    }
    let first = &mut sheet.edges[a];
    first.t1 = rest.t1;
    first.end = rest.end;
    for lp in sheet.faces.iter_mut().flat_map(|f| f.loops.iter_mut()) {
        lp.retain(|ce| ce.edge != b);
    }
    drop_edges(sheet, &[b]);
}

/// The border's co-edge that comes to `v` and the one that leaves it, with
/// their faces.
fn borders_at(work: &Solid, v: VertexId) -> Option<[(CoEdge, FaceId); 2]> {
    let uses = work.edge_use_counts();
    let mut comes = Vec::new();
    let mut leaves = Vec::new();
    for (f, face) in work.faces.iter().enumerate() {
        for &ce in face.loops.iter().flatten().filter(|ce| uses[ce.edge] == 1) {
            if work.coedge_end(ce) == v {
                comes.push((ce, f));
            }
            if work.coedge_start(ce) == v {
                leaves.push((ce, f));
            }
        }
    }
    let ([a], [b]) = (&comes[..], &leaves[..]) else {
        return None;
    };
    (a.0.edge != b.0.edge).then_some([*a, *b])
}

/// Puts a flat flange along both borders at `v`, away from the front of the
/// sheet. `None`: they lie in no plane across the skin.
fn flange(work: &mut Solid, v: VertexId) -> Option<()> {
    let [comes, leaves] = borders_at(work, v)?;
    // Both borders from `v` outwards.
    let run = |(ce, _): (CoEdge, FaceId), back: bool| -> Vec<DVec3> {
        let e = &work.edges[ce.edge];
        (0..=PLACES)
            .map(|k| {
                let x = k as f64 / PLACES as f64;
                let x = if ce.reversed != back { 1.0 - x } else { x };
                e.eval(e.t0 + (e.t1 - e.t0) * x)
            })
            .collect()
    };
    let rims = [run(comes, true), run(leaves, false)];
    let p = work.vertices[v];
    let way = |rim: &[DVec3]| (rim[1] - p).normalize_or_zero();
    // The plane both lie in, from where they are farthest from one line.
    let far = |rim: &[DVec3]| rim[PLACES] - p;
    let n = (way(&rims[0]).cross(way(&rims[1])))
        .try_normalize()
        .or_else(|| far(&rims[0]).cross(far(&rims[1])).try_normalize())?;
    if (rims.iter().flatten()).any(|q| (*q - p).dot(n).abs() > FLAT) {
        return None;
    }
    let length = |rim: &[DVec3]| rim.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    let wide = (WIDE * length(&rims[0]).min(length(&rims[1]))).min(WIDEST);
    if wide <= 100.0 * tol::LINEAR {
        return None;
    }
    // The outer edges, `wide` behind the skin.
    let mut outer = Vec::new();
    for (rim, f) in rims.iter().zip([comes.1, leaves.1]) {
        let points = (rim.iter())
            .map(|&q| {
                let m = foot(&work.faces[f], q).1.reject_from_normalized(n);
                (m.length() > STEEP).then(|| q - m.normalize() * wide)
            })
            .collect::<Option<Vec<_>>>()?;
        outer.push(points);
    }
    if outer[0][0].distance(outer[1][0]) <= 100.0 * tol::LINEAR {
        return None;
    }
    let curve = |points: &[DVec3]| BsplineCurve::interpolate(points, &Interpolation::default());
    let curves = [curve(&outer[0]).ok()?, curve(&outer[1]).ok()?];
    // Round the flange with the borders run against the skin: in along the
    // one that leaves, out along the one that comes, and back outside.
    let around: Vec<DVec3> = (rims[1].iter().rev())
        .chain(&rims[0])
        .chain(outer[0].iter().rev())
        .chain(&outer[1])
        .copied()
        .collect();
    let area = (0..around.len())
        .map(|k| (around[k] - p).cross(around[(k + 1) % around.len()] - p))
        .sum::<DVec3>();
    let n = if area.dot(n) < 0.0 { -n } else { n };
    let mut ends = [[0; 2]; 2];
    let mut long = [0; 2];
    for (k, c) in curves.into_iter().enumerate() {
        ends[k] = [work.add_vertex(c.start()), work.add_vertex(c.end())];
        let range = c.domain();
        long[k] = work.add_edge(
            Curve::Bspline(Arc::new(c)),
            range,
            ends[k][0],
            ends[k][1],
            false,
        );
    }
    let far = [work.coedge_start(comes.0), work.coedge_end(leaves.0)];
    let mut line = |a: VertexId, b: VertexId| {
        let (p, q) = (work.vertices[a], work.vertices[b]);
        let curve = Curve::Line(crate::curve::Line::through(p, q));
        CoEdge::fwd(work.add_edge(curve, [0.0, p.distance(q)], a, b, false))
    };
    let out = line(far[0], ends[0][1]);
    let bevel = line(ends[0][0], ends[1][0]);
    let back = line(ends[1][1], far[1]);
    let against = |ce: CoEdge| CoEdge {
        edge: ce.edge,
        reversed: !ce.reversed,
    };
    let lp = vec![
        against(leaves.0),
        against(comes.0),
        out,
        CoEdge::rev(long[0]),
        bevel,
        CoEdge::fwd(long[1]),
        back,
    ];
    let x = way(&rims[0]);
    let plane = Plane {
        origin: p,
        x,
        y: n.cross(x),
    };
    work.add_face(Surface::Plane(plane), false, vec![lp]);
    Some(())
}
