// SPDX-License-Identifier: AGPL-3.0-or-later
//! From selected face pieces to a valid solid (docs/design/booleans.md §7–8).
//!
//! 1. **Non-manifold edges** (used by four or more faces, where results touch
//!    along an edge): the uses are sorted around the edge and paired across
//!    the material wedges; every further pair gets its own copy of the edge.
//! 2. **Non-manifold vertices** (results touching at a point): every fan of
//!    faces around a vertex gets its own copy of the vertex. So touching
//!    pieces become separate lumps, never a non-manifold solid.
//! 3. **Simplification:** adjacent faces on the same surface with the same
//!    orientation are merged (the face walk rebuilds their loops in one
//!    chart); then edges meeting at a vertex of degree two on the same curve
//!    are joined.
//! 4. **Shells and lumps:** connected components; positive volume = outer
//!    shell, negative = void, each void assigned to the smallest outer shell
//!    around it (ray casting).

use super::chart::{face_halves, period_shift, EdgePoints, FaceChart, UvHalf};
use super::classify::point_in;
use super::graph::build_faces;
use super::workspace::Workspace;
use super::{same_surface, BooleanError, EdgeOrigin, FaceOrigin, FaceRef, History, Merge, Operand};
use crate::brep::{CoEdge, Edge, Face, FaceId, Lump, Shell, Solid};
use crate::curve::Curve;
use crate::intersect::{Aabb, Coincidence};
use crate::surface::Surface;
use crate::tess::face_triangles;
use crate::tol;
use crate::uv::edge_samples;
use crate::CIRCLE_SEGMENTS;
use glam::DVec3;
use std::f64::consts::TAU;
use std::sync::Arc;

/// A face of the result before assembly.
pub(crate) struct OutFace {
    pub surface: Surface,
    pub reversed: bool,
    pub loops: Vec<Vec<CoEdge>>,
    pub origin: FaceOrigin,
}

fn err(what: &'static str) -> BooleanError {
    BooleanError::Assembly { what }
}

/// Every use of every edge: (face, loop, index, reversed).
fn uses(s: &Solid) -> Vec<Vec<(usize, usize, usize, bool)>> {
    let mut u = vec![Vec::new(); s.edges.len()];
    for (f, face) in s.faces.iter().enumerate() {
        for (l, lp) in face.loops.iter().enumerate() {
            for (k, ce) in lp.iter().enumerate() {
                u[ce.edge].push((f, l, k, ce.reversed));
            }
        }
    }
    u
}

/// The result solid from the selected faces; `merge` says whether adjacent
/// faces on one surface are joined (edges on one curve meeting at a vertex
/// of degree two are joined either way).
pub(crate) fn assemble(
    ws: &Workspace,
    faces: Vec<OutFace>,
    merge: Merge,
) -> Result<(Solid, History), BooleanError> {
    let mut s = Solid {
        vertices: ws.verts.clone(),
        edges: ws.edges.clone(),
        ..Solid::default()
    };
    let mut eh = ws.origins.clone();
    let mut fh = Vec::new();
    for f in faces {
        s.faces.push(Face {
            surface: f.surface,
            reversed: f.reversed,
            loops: f.loops,
        });
        fh.push(f.origin);
    }
    pair_edges(&mut s, &fh, &mut eh)?;
    split_vertices(&mut s);
    set_seams(&mut s);
    if merge == Merge::Yes {
        merge_faces(&mut s, &mut fh);
    }
    merge_edges(&mut s, &mut eh);
    compact(&mut s, &mut eh);
    set_seams(&mut s);
    shells_and_lumps(&mut s)?;
    Ok((
        s,
        History {
            faces: fh,
            edges: eh,
        },
    ))
}

fn any_perp(z: DVec3) -> DVec3 {
    let h = if z.x.abs() < 0.6 { DVec3::X } else { DVec3::Y };
    h.reject_from_normalized(z).normalize()
}

fn outward(face: &Face, p: DVec3) -> DVec3 {
    let n = face.surface.normal(face.surface.project(p));
    if face.reversed {
        -n
    } else {
        n
    }
}

/// How fast a face leaving point `p` of an edge (tangent `t`) along `w`
/// in its surface turns about `t`, towards `t × w`: the normal curvature
/// of the surface along `w`, signed by that side.
fn bend(surface: &Surface, p: DVec3, w: DVec3, t: DVec3) -> f64 {
    let uv = surface.project(p);
    let [su, sv] = surface.d1(uv);
    let [suu, suv, svv] = surface.d2(uv);
    let n = su.cross(sv).normalize_or_zero();
    // w = du·Su + dv·Sv (least squares).
    let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = a * c - b * b;
    if det.abs() <= 1e-300 {
        return 0.0;
    }
    let (gu, gv) = (su.dot(w), sv.dot(w));
    let du = (c * gu - b * gv) / det;
    let dv = (a * gv - b * gu) / det;
    let k = (suu * (du * du) + suv * (2.0 * du * dv) + svv * (dv * dv)).dot(n);
    k * n.dot(t.cross(w))
}

/// Pair the uses of edges used more than twice across the material wedges.
/// The faces of a split sheet (split.rs) assembled into a sheet: the same
/// simplification as [`assemble`] without the pairing of a closed solid's
/// edges (the cut is the sheet's free boundary); every connected piece is a
/// shell, there are no lumps.
pub(crate) fn assemble_sheet(
    ws: &Workspace,
    faces: Vec<OutFace>,
) -> Result<(Solid, History), BooleanError> {
    let mut s = Solid {
        vertices: ws.verts.clone(),
        edges: ws.edges.clone(),
        ..Solid::default()
    };
    let mut eh = ws.origins.clone();
    let mut fh = Vec::new();
    for f in faces {
        s.faces.push(Face {
            surface: f.surface,
            reversed: f.reversed,
            loops: f.loops,
        });
        fh.push(f.origin);
    }
    if uses(&s).iter().any(|u| u.len() > 2) {
        return Err(err(
            "an edge of the split sheet is used by more than two faces",
        ));
    }
    set_seams(&mut s);
    compact(&mut s, &mut eh);
    set_seams(&mut s);
    crate::body::assign_shells(&mut s);
    Ok((
        s,
        History {
            faces: fh,
            edges: eh,
        },
    ))
}

fn pair_edges(
    s: &mut Solid,
    fh: &[FaceOrigin],
    eh: &mut Vec<EdgeOrigin>,
) -> Result<(), BooleanError> {
    let all = uses(s);
    for (e, u) in all.into_iter().enumerate() {
        let rev = u.iter().filter(|x| x.3).count();
        if rev != u.len() - rev {
            return Err(err("an edge is used unevenly by the selected faces"));
        }
        if u.len() <= 2 {
            continue;
        }
        let edge = s.edges[e].clone();
        let tm = 0.5 * (edge.t0 + edge.t1);
        let p = edge.eval(tm);
        let t = edge.curve.d1(tm).normalize();
        let (e1, e2) = {
            let a = any_perp(t);
            (a, t.cross(a))
        };
        let mut around: Vec<(f64, usize, bool, f64)> = u
            .iter()
            .enumerate()
            .map(|(i, &(f, _, _, r))| {
                let n = outward(&s.faces[f], p);
                let dir = if r { -t } else { t };
                let w = n.cross(dir);
                let ang = w.dot(e2).atan2(w.dot(e1));
                let material_ahead = (-n).dot(t.cross(w)) > 0.0;
                (ang, i, material_ahead, bend(&s.faces[f].surface, p, w, t))
            })
            .collect();
        // Faces leaving the edge tangentially (a boss whose wall touches a wall
        // of the body along the wall's edge) have the same angle there: the one
        // that bends towards increasing angles comes later, as a little way
        // from the edge.
        around.sort_by(|a, b| {
            if (a.0 - b.0).abs() <= tol::ANGULAR {
                a.3.total_cmp(&b.3)
            } else {
                a.0.total_cmp(&b.0)
            }
        });
        let m = around.len();
        let mut pairs = Vec::new();
        for k in 0..m {
            if around[k].2 {
                pairs.push((around[k].1, around[(k + 1) % m].1));
            }
        }
        let mut seen = vec![false; m];
        for &(i, j) in &pairs {
            if seen[i] || seen[j] || u[i].3 == u[j].3 {
                return Err(unpaired(&around, &u, fh));
            }
            seen[i] = true;
            seen[j] = true;
        }
        if pairs.len() * 2 != m {
            return Err(unpaired(&around, &u, fh));
        }
        for &(i, j) in &pairs[1..] {
            s.edges.push(edge.clone());
            eh.push(eh[e].clone());
            let id = s.edges.len() - 1;
            for k in [i, j] {
                let (f, l, idx, _) = u[k];
                s.faces[f].loops[l][idx].edge = id;
            }
        }
    }
    Ok(())
}

/// Why the faces `around` an edge (angle, use) make no wedges: a face of each
/// input that leave it the same way have nothing or too little between them.
fn unpaired(
    around: &[(f64, usize, bool, f64)],
    uses: &[(FaceId, usize, usize, bool)],
    fh: &[FaceOrigin],
) -> BooleanError {
    let same_way = tol::ANGULAR.sqrt();
    for (k, x) in around.iter().enumerate() {
        for y in &around[k + 1..] {
            let apart = (x.0 - y.0).abs();
            if apart.min(TAU - apart) > same_way {
                continue;
            }
            let (f, g) = (fh[uses[x.1].0].source, fh[uses[y.1].0].source);
            let touching = |a: FaceRef, b: FaceRef| BooleanError::Touching {
                a: a.face,
                b: b.face,
            };
            match (f.operand, g.operand) {
                (Operand::A, Operand::B) => return touching(f, g),
                (Operand::B, Operand::A) => return touching(g, f),
                _ => {}
            }
        }
    }
    err("faces around a non-manifold edge cannot be paired")
}

/// Give every fan of faces around a vertex its own vertex.
fn split_vertices(s: &mut Solid) {
    let u = uses(s);
    let mut base = Vec::new();
    let mut n = 0;
    for face in &s.faces {
        let mut b = Vec::new();
        for l in &face.loops {
            b.push(n);
            n += l.len();
        }
        base.push(b);
    }
    let mut coedge = Vec::with_capacity(n);
    let mut next = vec![0; n];
    let mut mate = vec![0; n];
    for (f, face) in s.faces.iter().enumerate() {
        for (l, lp) in face.loops.iter().enumerate() {
            for (k, ce) in lp.iter().enumerate() {
                let c = base[f][l] + k;
                coedge.push(*ce);
                next[c] = base[f][l] + (k + 1) % lp.len();
                let uu = &u[ce.edge];
                let other = if (uu[0].0, uu[0].1, uu[0].2) == (f, l, k) {
                    uu[1]
                } else {
                    uu[0]
                };
                mate[c] = base[other.0][other.1] + other.2;
            }
        }
    }
    let mut seen = vec![false; n];
    let mut fans_at = vec![0usize; s.vertices.len()];
    for c0 in 0..n {
        if seen[c0] {
            continue;
        }
        let v = s.coedge_end(coedge[c0]);
        fans_at[v] += 1;
        let target = if fans_at[v] == 1 {
            v
        } else {
            s.vertices.push(s.vertices[v]);
            s.vertices.len() - 1
        };
        let mut c = c0;
        while !seen[c] {
            seen[c] = true;
            if target != v {
                let ce = coedge[c];
                let e = &mut s.edges[ce.edge];
                if ce.reversed {
                    e.start = target;
                } else {
                    e.end = target;
                }
                let nx = coedge[next[c]];
                let e = &mut s.edges[nx.edge];
                if nx.reversed {
                    e.end = target;
                } else {
                    e.start = target;
                }
            }
            c = mate[next[c]];
        }
    }
}

fn set_seams(s: &mut Solid) {
    let u = uses(s);
    for (e, uu) in u.iter().enumerate() {
        s.edges[e].seam = uu.len() == 2 && uu[0].0 == uu[1].0;
    }
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Merge adjacent faces on the same surface with the same orientation.
fn merge_faces(s: &mut Solid, fh: &mut Vec<FaceOrigin>) {
    let u = uses(s);
    let nf = s.faces.len();
    let mut parent: Vec<usize> = (0..nf).collect();
    let mut internal = vec![false; s.edges.len()];
    for (e, uu) in u.iter().enumerate() {
        if uu.len() != 2 || s.edges[e].seam || uu[0].0 == uu[1].0 {
            continue;
        }
        let (fa, fb) = (&s.faces[uu[0].0], &s.faces[uu[1].0]);
        let Some(c) = same_surface(&fa.surface, &fb.surface) else {
            continue;
        };
        if (c == Coincidence::Same) != (fa.reversed == fb.reversed) {
            continue;
        }
        internal[e] = true;
        let (a, b) = (find(&mut parent, uu[0].0), find(&mut parent, uu[1].0));
        parent[a] = b;
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); nf];
    for f in 0..nf {
        let r = find(&mut parent, f);
        groups[r].push(f);
    }
    let mut dead = vec![false; nf];
    for g in groups.into_iter().filter(|g| g.len() > 1) {
        if let Some((base, loops)) = merged_loops(s, fh, &g, &u, &internal) {
            for &f in &g {
                if f != base {
                    dead[f] = true;
                    let o = fh[f].clone();
                    fh[base].merged.push(o.source);
                    fh[base].merged.extend(o.merged);
                    fh[base].split |= o.split;
                }
            }
            fh[base].merged.sort();
            fh[base].merged.dedup();
            s.faces[base].loops = loops;
        }
    }
    let mut keep = dead.iter();
    s.faces.retain(|_| !*keep.next().unwrap());
    let mut keep = dead.iter();
    fh.retain(|_| !*keep.next().unwrap());
}

/// The loops of the union of the faces in `g` (one outer loop), or `None`
/// when they cannot be mapped into one chart consistently.
fn merged_loops(
    s: &Solid,
    fh: &[FaceOrigin],
    g: &[usize],
    u: &[Vec<(usize, usize, usize, bool)>],
    internal: &[bool],
) -> Option<(usize, Vec<Vec<CoEdge>>)> {
    let base = *g.iter().min_by_key(|&&f| (fh[f].source, f))?;
    let (surface, reversed) = (s.faces[base].surface.clone(), s.faces[base].reversed);
    let mut halves: Vec<Vec<UvHalf>> = Vec::new();
    for &f in g {
        let loops = &s.faces[f].loops;
        let of_loops = loops.iter().flatten().map(|ce| ce.edge);
        let points = EdgePoints::apart(&s.vertices, &s.edges, of_loops);
        let all = face_halves(&points, &s.edges, &surface, reversed, loops).ok()?;
        halves.push(all.into_iter().flatten().collect());
    }
    let pos = |f: usize| g.iter().position(|&x| x == f).unwrap();
    let half_of = |gi: usize, ce: CoEdge| halves[gi].iter().position(|h| h.ce == Some(ce));
    let mut shift: Vec<Option<glam::DVec2>> = vec![None; g.len()];
    shift[pos(base)] = Some(glam::DVec2::ZERO);
    let edges_in: Vec<usize> = (0..s.edges.len())
        .filter(|&e| internal[e] && g.contains(&u[e][0].0) && g.contains(&u[e][1].0))
        .collect();
    // An edge along a period line of the surface (where its seam lies) may
    // join two pieces a period apart: the merged face keeps it as a seam. The
    // charts are placed through the other edges first.
    let dom = surface.domain();
    let periods = [dom.u_period, dom.v_period];
    let lows = [dom.u[0], dom.v[0]];
    let on_line = |h: &UvHalf| -> Option<usize> {
        (0..2).find(|&d| {
            periods[d].is_some_and(|p| {
                h.uv.iter().all(|q| {
                    let x = q[d] - lows[d];
                    ((x / p).round() * p - x).abs() <= 1e-9 * p
                })
            })
        })
    };
    let line_dir = |e: usize| -> Option<usize> {
        let a = u[e][0];
        let ga = pos(a.0);
        let h = &halves[ga][half_of(
            ga,
            CoEdge {
                edge: e,
                reversed: a.3,
            },
        )?];
        on_line(h)
    };
    let ordinary: Vec<usize> = edges_in
        .iter()
        .copied()
        .filter(|&e| line_dir(e).is_none())
        .collect();
    for list in [&ordinary, &edges_in] {
        for _ in 0..g.len() {
            for &e in list {
                let (a, b) = (u[e][0], u[e][1]);
                let (ga, gb) = (pos(a.0), pos(b.0));
                let ca = CoEdge {
                    edge: e,
                    reversed: a.3,
                };
                let cb = CoEdge {
                    edge: e,
                    reversed: b.3,
                };
                let ha = &halves[ga][half_of(ga, ca)?];
                let hb = &halves[gb][half_of(gb, cb)?];
                match (shift[ga], shift[gb]) {
                    (Some(sa), None) => {
                        shift[gb] = Some(period_shift(
                            &surface,
                            *hb.uv.last().unwrap(),
                            ha.uv[0] + sa,
                        ));
                    }
                    (None, Some(sb)) => {
                        shift[ga] = Some(period_shift(
                            &surface,
                            *ha.uv.last().unwrap(),
                            hb.uv[0] + sb,
                        ));
                    }
                    _ => {}
                }
            }
        }
    }
    let mut kept = Vec::new();
    for &e in &edges_in {
        let (a, b) = (u[e][0], u[e][1]);
        let (ga, gb) = (pos(a.0), pos(b.0));
        let ha = &halves[ga][half_of(
            ga,
            CoEdge {
                edge: e,
                reversed: a.3,
            },
        )?];
        let hb = &halves[gb][half_of(
            gb,
            CoEdge {
                edge: e,
                reversed: b.3,
            },
        )?];
        let d = (ha.uv[0] + shift[ga]?) - (*hb.uv.last().unwrap() + shift[gb]?);
        if d.abs().max_element() <= 1e-6 {
            continue;
        }
        // A period apart across a period line: a seam of the merged face.
        let seam = line_dir(e).is_some_and(|k| {
            let p = periods[k].unwrap_or(0.0);
            let n = (d[k] / p).round();
            n != 0.0 && (d[k] - n * p).abs() <= 1e-6 && d[1 - k].abs() <= 1e-6
        });
        if !seam {
            return None;
        }
        kept.push(e);
    }
    let mut all = Vec::new();
    for (gi, hs) in halves.into_iter().enumerate() {
        let d = shift[gi]?;
        for mut h in hs {
            if h.ce
                .is_some_and(|ce| edges_in.contains(&ce.edge) && !kept.contains(&ce.edge))
            {
                continue;
            }
            for q in &mut h.uv {
                *q += d;
            }
            all.push(h);
        }
    }
    let seams: Vec<usize> = g
        .iter()
        .flat_map(|&f| s.faces[f].loops.iter().flatten().map(|ce| ce.edge))
        .filter(|&e| s.edges[e].seam || kept.contains(&e))
        .collect();
    let faces = build_faces(&surface, reversed, all, &seams).ok()?;
    if faces.len() != 1 {
        return None;
    }
    Some((base, faces.into_iter().next()?))
}

/// Whether two curves are the same carrier.
fn same_curve(a: &Curve, b: &Curve) -> bool {
    let lin = tol::LINEAR;
    let par = |x: DVec3, y: DVec3| x.cross(y).length() <= 1e-9;
    match (a, b) {
        (Curve::Line(p), Curve::Line(q)) => par(p.dir, q.dir) && a.distance(q.origin) <= lin,
        (Curve::Circle(p), Curve::Circle(q)) => {
            p.center.distance(q.center) <= lin
                && (p.radius - q.radius).abs() <= lin
                && par(p.normal(), q.normal())
        }
        (Curve::Ellipse(p), Curve::Ellipse(q)) => {
            p.center.distance(q.center) <= lin
                && (p.a - q.a).abs() <= lin
                && (p.b - q.b).abs() <= lin
                && par(p.x, q.x)
                && par(p.normal(), q.normal())
        }
        (Curve::Intersection(p), Curve::Intersection(q)) => std::sync::Arc::ptr_eq(p, q) || p == q,
        _ => false,
    }
}

fn flatten(h: EdgeOrigin, out: &mut Vec<EdgeOrigin>) {
    match h {
        EdgeOrigin::Merged(v) => v.into_iter().for_each(|x| flatten(x, out)),
        x => out.push(x),
    }
}

/// Join edges meeting at a vertex of degree two on the same curve. A pass
/// leaves the faces it has changed to the next one: the places in their
/// loops it knows are no longer right.
fn merge_edges(s: &mut Solid, eh: &mut [EdgeOrigin]) {
    let mut dead = vec![false; s.edges.len()];
    loop {
        let u = uses(s);
        let mut ends: Vec<Vec<usize>> = vec![Vec::new(); s.vertices.len()];
        for (e, edge) in s.edges.iter().enumerate() {
            if dead[e] || u[e].is_empty() {
                continue;
            }
            ends[edge.start].push(e);
            ends[edge.end].push(e);
        }
        let mut changed = vec![false; s.faces.len()];
        for (v, at) in ends.iter().enumerate() {
            let [e1, e2] = at[..] else { continue };
            let left = u[e1].iter().chain(&u[e2]).any(|x| changed[x.0]);
            if e1 == e2 || left {
                continue;
            }
            let (a, b) = (s.edges[e1].clone(), s.edges[e2].clone());
            if a.is_closed() || b.is_closed() || a.seam != b.seam || !same_curve(&a.curve, &b.curve)
            {
                continue;
            }
            if u[e1].len() != 2 || u[e2].len() != 2 {
                continue;
            }
            // A vertex at a pole of a face stays: an edge may end at a pole
            // but not run through one (the halves of a sphere cut through
            // both poles meet there).
            let p = s.vertices[v];
            if u[e1]
                .iter()
                .chain(&u[e2])
                .any(|&(f, ..)| s.faces[f].surface.pole_at(p, tol::LINEAR).is_some())
            {
                continue;
            }
            // Both uses of e1 must continue with e2 at v.
            let adjacent = u[e1].iter().all(|&(f, l, k, r)| {
                let lp = &s.faces[f].loops[l];
                let n = lp.len();
                let ce = lp[k];
                let at_end = s.coedge_end(ce) == v;
                let other = if at_end {
                    lp[(k + 1) % n]
                } else {
                    lp[(k + n - 1) % n]
                };
                let _ = r;
                other.edge == e2
            });
            if !adjacent {
                continue;
            }
            let far_a = if a.end == v { a.start } else { a.end };
            let far_b = if b.end == v { b.start } else { b.end };
            let span_b = b.t1 - b.t0;
            if let Some(m) = a.curve.marched() {
                // Pieces of one intersection curve share its parameter: b must
                // continue a's range at v (modulo the period when closed).
                let len = m.range()[1];
                let gap = if a.end == v { b.t0 - a.t1 } else { a.t0 - b.t1 };
                let gap = if m.is_closed() {
                    gap - len * (gap / len).round()
                } else {
                    gap
                };
                let along = if a.end == v { b.start == v } else { b.end == v };
                if !along || gap.abs() > 1e-9 * (1.0 + len) {
                    continue;
                }
            }
            let (t0, t1, start, end) = match a.curve {
                Curve::Line(l) => {
                    let tb = l.project(s.vertices[far_b]);
                    if a.end == v {
                        (a.t0, tb, far_a, far_b)
                    } else {
                        (tb, a.t1, far_b, far_a)
                    }
                }
                _ => {
                    if a.end == v {
                        (a.t0, a.t1 + span_b, far_a, far_b)
                    } else {
                        (a.t0 - span_b, a.t1, far_b, far_a)
                    }
                }
            };
            let span = t1 - t0;
            let closed = start == end;
            let ok = span > tol::PARAM
                && match a.curve.period() {
                    Some(p) => span <= p + tol::PARAM && (closed == ((span - p).abs() <= 1e-9)),
                    None => !closed,
                };
            if !ok {
                continue;
            }
            s.edges[e1] = Edge {
                curve: a.curve.clone(),
                t0,
                t1: if closed {
                    t0 + a.curve.period().unwrap_or(TAU)
                } else {
                    t1
                },
                start,
                end,
                seam: a.seam,
                gap: a.gap.max(b.gap),
            };
            dead[e2] = true;
            for &(f, l, ..) in &u[e2] {
                s.faces[f].loops[l].retain(|ce| ce.edge != e2);
                changed[f] = true;
            }
            let mut h = Vec::new();
            let first_a = a.end == v;
            let (ha, hb) = (eh[e1].clone(), eh[e2].clone());
            if first_a {
                flatten(ha, &mut h);
                flatten(hb, &mut h);
            } else {
                flatten(hb, &mut h);
                flatten(ha, &mut h);
            }
            eh[e1] = EdgeOrigin::Merged(h);
        }
        if !changed.contains(&true) {
            break;
        }
    }
}

/// Drop unused edges and vertices and renumber.
fn compact(s: &mut Solid, eh: &mut Vec<EdgeOrigin>) {
    let u = uses(s);
    let mut emap = vec![usize::MAX; s.edges.len()];
    let mut edges = Vec::new();
    let mut hist = Vec::new();
    for (e, edge) in s.edges.iter().enumerate() {
        if !u[e].is_empty() {
            emap[e] = edges.len();
            edges.push(edge.clone());
            hist.push(eh[e].clone());
        }
    }
    let mut vmap = vec![usize::MAX; s.vertices.len()];
    let mut verts = Vec::new();
    for e in &mut edges {
        for v in [&mut e.start, &mut e.end] {
            if vmap[*v] == usize::MAX {
                vmap[*v] = verts.len();
                verts.push(s.vertices[*v]);
            }
            *v = vmap[*v];
        }
    }
    for face in &mut s.faces {
        for ce in face.loops.iter_mut().flatten() {
            ce.edge = emap[ce.edge];
        }
    }
    s.edges = edges;
    s.vertices = verts;
    *eh = hist;
}

/// Every shell volume must decide its shell's role: a positive one is an
/// outer shell, a negative one a void. Zero, NaN or an infinite volume
/// decides nothing; a NaN would fail both `> 0` and `< 0` and the shell would
/// silently vanish from the result, so each of them is an error.
pub(super) fn shell_volumes_usable(vols: &[f64]) -> Result<(), BooleanError> {
    if vols.iter().any(|v| !v.is_finite()) {
        return Err(err("a shell whose volume is not finite"));
    }
    if vols.iter().any(|v| v.abs() <= 1e-15) {
        return Err(err("a shell of zero volume"));
    }
    Ok(())
}

/// Connected shells, their orientation by volume, voids to their lumps.
fn shells_and_lumps(s: &mut Solid) -> Result<(), BooleanError> {
    let u = uses(s);
    let nf = s.faces.len();
    let mut parent: Vec<usize> = (0..nf).collect();
    for uu in &u {
        for w in uu.windows(2) {
            let (a, b) = (find(&mut parent, w[0].0), find(&mut parent, w[1].0));
            parent[a] = b;
        }
    }
    let mut comp: Vec<Vec<usize>> = Vec::new();
    let mut idx = vec![usize::MAX; nf];
    for f in 0..nf {
        let r = find(&mut parent, f);
        if idx[r] == usize::MAX {
            idx[r] = comp.len();
            comp.push(Vec::new());
        }
        comp[idx[r]].push(f);
    }
    // The density of the checks: a face carried over unchanged (most of
    // them in a pattern of overlapping instances) is then a hit in the mesh
    // cache, and a new one is found there by the check of the result, the
    // next boolean and the display.
    let samples = edge_samples(s, CIRCLE_SEGMENTS);
    let tris = face_triangles(s, &samples, CIRCLE_SEGMENTS);
    let mut boxes = Vec::new();
    for t in &tris {
        let t = t
            .as_ref()
            .map_err(|_| err("a result face does not map to its parameter plane"))?;
        let (lo, hi) = t.iter().flatten().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        let m = 0.01 * (hi - lo).length() + 10.0 * tol::LINEAR;
        boxes.push(Aabb::new(lo - DVec3::splat(m), hi + DVec3::splat(m)));
    }
    let volume = |faces: &[usize]| -> f64 {
        faces
            .iter()
            .flat_map(|&f| tris[f].as_ref().unwrap().iter())
            .map(|t| t[0].dot(t[1].cross(t[2])) / 6.0)
            .sum()
    };
    let vols: Vec<f64> = comp.iter().map(|c| volume(c)).collect();
    shell_volumes_usable(&vols)?;
    // The charts only place voids in their lumps: a result without voids
    // (most of them) needs none.
    let voids = vols.iter().any(|&v| v < 0.0);
    let charts: Vec<Arc<FaceChart>> = if voids {
        s.faces
            .iter()
            .map(|f| FaceChart::shared(&s.vertices, &s.edges, f))
            .collect::<Result<_, _>>()
            .map_err(|_| err("a result face does not map to its parameter plane"))?
    } else {
        Vec::new()
    };
    let outers: Vec<usize> = (0..comp.len()).filter(|&i| vols[i] > 0.0).collect();
    let mut lumps: Vec<Vec<usize>> = outers.iter().map(|&i| vec![i]).collect();
    for i in (0..comp.len()).filter(|&i| vols[i] < 0.0) {
        let f = comp[i][0];
        let ch = &charts[f];
        let inside = ch.interior();
        let uv = (inside.first().copied()).ok_or(err("no interior point on a void shell"))?;
        let p = ch.surface.eval(uv);
        let mut best: Option<(f64, usize)> = None;
        for (k, &o) in outers.iter().enumerate() {
            let fs = &comp[o];
            let cs: Vec<&FaceChart> = fs.iter().map(|&f| &*charts[f]).collect();
            let bs: Vec<Aabb> = fs.iter().map(|&f| boxes[f]).collect();
            let bbox = bs
                .iter()
                .copied()
                .reduce(|a, b| Aabb::new(a.min.min(b.min), a.max.max(b.max)))
                .unwrap();
            let inside = point_in(&cs, &bs, &bbox, p).ok_or(err("void containment undecided"))?;
            if inside && best.is_none_or(|b| vols[o] < b.0) {
                best = Some((vols[o], k));
            }
        }
        let (_, k) = best.ok_or(err("a void shell outside every outer shell"))?;
        lumps[k].push(i);
    }
    s.shells = comp.into_iter().map(|faces| Shell { faces }).collect();
    s.lumps = lumps.into_iter().map(|shells| Lump { shells }).collect();
    Ok(())
}
