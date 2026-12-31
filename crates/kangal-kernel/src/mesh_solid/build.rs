// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-rep of a prepared working mesh: one face per exact piece (on its
//! region's surface) and per group of coplanar faceted triangles (a plane);
//! one edge per chain of mesh edges between the same two faces, on the
//! intersection of their surfaces.

use super::work::{edge_map, key, normal, Work, FREE};
use crate::brep::{CoEdge, Solid};
use crate::curve::{nearest_periodic, Curve, Line};
use crate::geom::Plane;
use crate::intersect::{refine_point, End, IsectGeom, MarchedCurve};
use crate::surface::Surface;
use crate::tol;
use crate::uv::{edge_samples, loop_uv, signed_area};
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// What a face of the result was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Piece(u32),
    /// Coplanar faceted triangles; the least input triangle among them.
    Facet(u32),
}

pub(crate) struct Built {
    pub solid: Solid,
    pub groups: Vec<Group>,
}

/// Why a build failed: the exact pieces next to chains no curve could be
/// made for. Nothing named: the triangles do not close round some vertex.
#[derive(Debug, Default)]
pub(crate) struct Unbuilt {
    pub pieces: BTreeSet<u32>,
    /// Input triangles of those pieces along the failed chains.
    pub along: BTreeSet<u32>,
}

struct Chain {
    verts: Vec<u32>,
    /// The group whose triangle holds `verts[0] → verts[1]`, and the other.
    g: usize,
    h: usize,
}

pub(crate) fn build(w: &Work<'_>) -> Result<Built, Unbuilt> {
    let edges = edge_map(&w.tris, &w.alive);
    let (group, groups, surfaces) = groups(w, &edges);
    let boundary = |a: u32, b: u32| -> Option<usize> {
        let t = *edges.get(&(a, b))? as usize;
        let o = *edges.get(&(b, a))? as usize;
        (group[t] != group[o] || w.seams.contains_key(&key(a, b))).then_some(group[o])
    };
    // Undirected border edges at every vertex, with their face pair.
    let mut at: Borders = HashMap::new();
    for (&(a, b), &t) in &edges {
        if a < b {
            if let Some(o) = boundary(a, b) {
                let g = group[t as usize];
                let pair = [g.min(o), g.max(o)];
                at.entry(a).or_default().push((b, pair));
                at.entry(b).or_default().push((a, pair));
            }
        }
    }
    // The map of the edges has no order of its own: the chains, and with
    // them the numbers of the solid's edges, are the same every time.
    for borders in at.values_mut() {
        borders.sort_unstable();
    }
    let is_break = |v: u32, at: &Borders| {
        let e = &at[&v];
        e.len() != 2 || e[0].1 != e[1].1
    };
    let mut breaks: BTreeSet<u32> = at.keys().copied().filter(|&v| is_break(v, &at)).collect();
    let mut chains: Vec<Chain> = Vec::new();
    let mut used: std::collections::HashSet<(u32, u32)> = Default::default();
    let add = |verts: Vec<u32>, chains: &mut Vec<Chain>| -> Result<(), Unbuilt> {
        let t = known(&edges, &(verts[0], verts[1]))? as usize;
        let g = group[t];
        let h = boundary(verts[0], verts[1]).ok_or_else(Unbuilt::default)?;
        chains.push(Chain { verts, g, h });
        Ok(())
    };
    let starts: Vec<u32> = breaks.iter().copied().collect();
    for &b in &starts {
        for (n, _) in at[&b].clone() {
            if !used.contains(&key(b, n)) {
                add(walk(b, n, &breaks, &at, &mut used), &mut chains)?;
            }
        }
    }
    // Closed chains without a break: split each at two of its vertices.
    let mut rest: Vec<u32> = at.keys().copied().collect();
    rest.sort_unstable();
    for v in rest {
        let Some(&(n, _)) = at[&v].iter().find(|(n, _)| !used.contains(&key(v, *n))) else {
            continue;
        };
        // The loop's vertices, to pick the one half way round.
        let mut ring = vec![v];
        let (mut prev, mut cur) = (v, n);
        while cur != v && ring.len() <= at.len() {
            ring.push(cur);
            let Some(&(m, _)) = at[&cur].iter().find(|(m, _)| *m != prev) else {
                break;
            };
            prev = cur;
            cur = m;
        }
        let mid = ring[ring.len() / 2];
        breaks.insert(v);
        breaks.insert(mid);
        let one = walk(v, n, &breaks, &at, &mut used);
        let back = one[one.len() - 1];
        add(one, &mut chains)?;
        if let Some(&(m, _)) = at[&back]
            .iter()
            .find(|(m, _)| !used.contains(&key(back, *m)))
        {
            add(walk(back, m, &breaks, &at, &mut used), &mut chains)?;
        }
    }

    // Vertices, edges and their curves.
    let mut solid = Solid::default();
    let mut vid: HashMap<u32, usize> = HashMap::new();
    for &b in &breaks {
        if at.contains_key(&b) {
            vid.insert(b, solid.add_vertex(w.pos[b as usize]));
        }
    }
    let mut failed = Unbuilt::default();
    // First directed mesh edge of a co-edge → (edge, reversed, last vertex).
    let mut first: HashMap<(u32, u32), (usize, bool, u32)> = HashMap::new();
    for c in &chains {
        let pts: Vec<DVec3> = c.verts.iter().map(|&v| w.pos[v as usize]).collect();
        let seam = c.g == c.h;
        let (sa, sb) = if seam {
            let cut = known(&w.seams, &key(c.verts[0], c.verts[1]))?;
            (&surfaces[c.g], &w.cut_planes[cut as usize])
        } else {
            (&surfaces[c.g], &surfaces[c.h])
        };
        let Some((curve, range, forward)) = edge_curve(sa, sb, &pts) else {
            for gi in [c.g, c.h] {
                if let Group::Piece(p) = groups[gi] {
                    failed.pieces.insert(p);
                }
            }
            for win in c.verts.windows(2) {
                for d in [(win[0], win[1]), (win[1], win[0])] {
                    let t = known(&edges, &d)? as usize;
                    if w.piece[t] != FREE {
                        failed.along.insert(w.origin[t]);
                    }
                }
            }
            continue;
        };
        let n = c.verts.len();
        let (v0, v1) = (known(&vid, &c.verts[0])?, known(&vid, &c.verts[n - 1])?);
        let (s, e) = if forward { (v0, v1) } else { (v1, v0) };
        let id = solid.add_edge(curve, range, s, e, seam);
        first.insert((c.verts[0], c.verts[1]), (id, !forward, c.verts[n - 1]));
        first.insert((c.verts[n - 1], c.verts[n - 2]), (id, forward, c.verts[0]));
    }
    if !failed.pieces.is_empty() || !failed.along.is_empty() {
        return Err(failed);
    }

    // Loops: from a co-edge's last mesh edge, turn about its end vertex
    // through the face's triangles to the next border edge.
    let mut last: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    for c in &chains {
        let n = c.verts.len();
        last.insert((c.verts[0], c.verts[1]), (c.verts[n - 2], c.verts[n - 1]));
        last.insert((c.verts[n - 1], c.verts[n - 2]), (c.verts[1], c.verts[0]));
    }
    let mut starts: Vec<(u32, u32)> = first.keys().copied().collect();
    starts.sort_unstable();
    let mut loops: Vec<Vec<Vec<CoEdge>>> = vec![Vec::new(); groups.len()];
    let mut done: std::collections::HashSet<(u32, u32)> = Default::default();
    for s in starts {
        if done.contains(&s) {
            continue;
        }
        let g = group[known(&edges, &s)? as usize];
        let mut lp = Vec::new();
        let mut cur = s;
        loop {
            if !done.insert(cur) {
                break;
            }
            let (edge, reversed, _) = known(&first, &cur)?;
            lp.push(CoEdge { edge, reversed });
            let (x, e) = known(&last, &cur)?;
            // Turn about `e` inside the face, at most once past every
            // triangle there is.
            let mut t = known(&edges, &(x, e))? as usize;
            let mut next = None;
            for _ in 0..w.tris.len() {
                let tri = w.tris[t];
                let at_e = tri.iter().position(|&q| q == e);
                let y = tri[(at_e.ok_or_else(Unbuilt::default)? + 1) % 3];
                if boundary(e, y).is_some() {
                    next = Some((e, y));
                    break;
                }
                t = known(&edges, &(y, e))? as usize;
            }
            cur = next.ok_or_else(Unbuilt::default)?;
            if cur == s {
                break;
            }
        }
        loops[g].push(lp);
    }
    let mut face_of_group = vec![0usize; groups.len()];
    for (gi, ls) in loops.into_iter().enumerate() {
        let reversed = match groups[gi] {
            Group::Piece(_) => piece_reversed(w, &group, gi, &surfaces[gi]),
            Group::Facet(_) => false,
        };
        face_of_group[gi] = solid.add_face(surfaces[gi].clone(), reversed, ls);
    }
    // Outer loop first: the one of largest area on the outer side.
    let samples = edge_samples(&solid, crate::CIRCLE_SEGMENTS);
    for f in 0..solid.faces.len() {
        if solid.faces[f].loops.len() < 2 {
            continue;
        }
        let face = &solid.faces[f];
        let sense = if face.reversed { -1.0 } else { 1.0 };
        let best = (0..face.loops.len())
            .map(|lp| {
                let a = loop_uv(face, &face.loops[lp], &samples)
                    .map(|q| sense * signed_area(&q))
                    .unwrap_or(f64::NEG_INFINITY);
                (lp, a)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(lp, _)| lp)
            .unwrap_or(0);
        solid.faces[f].loops.swap(0, best);
    }
    shells(w, &mut solid, &chains, &group, &face_of_group);
    Ok(Built { solid, groups })
}

type Borders = HashMap<u32, Vec<(u32, [usize; 2])>>;

/// The value of `k` in `map`; a mesh that is not closed lacks some.
fn known<K: std::hash::Hash + Eq, V: Copy>(map: &HashMap<K, V>, k: &K) -> Result<V, Unbuilt> {
    map.get(k).copied().ok_or_else(Unbuilt::default)
}

/// The vertices of the chain of border edges from `start` through `next`
/// to the next break.
fn walk(
    start: u32,
    next: u32,
    breaks: &BTreeSet<u32>,
    at: &Borders,
    used: &mut std::collections::HashSet<(u32, u32)>,
) -> Vec<u32> {
    let mut verts = vec![start, next];
    used.insert(key(start, next));
    let (mut prev, mut cur) = (start, next);
    while !breaks.contains(&cur) {
        let Some(&(n, _)) = at[&cur].iter().find(|(n, _)| *n != prev) else {
            break;
        };
        if !used.insert(key(cur, n)) {
            break;
        }
        verts.push(n);
        prev = cur;
        cur = n;
    }
    verts
}

/// Face groups: pieces first, then coplanar faceted triangles grown from
/// the least triangle. Returns each triangle's group, the groups and their
/// surfaces (facets' planes facing out).
/// Twice the area (mm²) below which a faceted triangle counts as having
/// none: well under the check's least face area.
const SLIVER: f64 = 1e-9;

fn groups(
    w: &Work<'_>,
    edges: &HashMap<(u32, u32), u32>,
) -> (Vec<usize>, Vec<Group>, Vec<Surface>) {
    let mut group = vec![usize::MAX; w.tris.len()];
    let mut groups: Vec<Group> = Vec::new();
    let mut surfaces: Vec<Surface> = Vec::new();
    for (p, piece) in w.pieces.iter().enumerate() {
        groups.push(Group::Piece(p as u32));
        surfaces.push(w.surface(piece.region).clone());
    }
    for (t, g) in group.iter_mut().enumerate() {
        if w.alive[t] && w.piece[t] != FREE {
            *g = w.piece[t] as usize;
        }
    }
    // A triangle of (almost) no area lies in the plane of the triangle
    // across its longest edge: it never seeds a facet and joins any facet
    // group it touches (alone it would make a face the check refuses).
    let flat_tri = |t: usize| {
        let [a, b, c] = w.tris[t].map(|i| w.pos[i as usize]);
        (b - a).cross(c - a).length() <= SLIVER
    };
    let mut order: Vec<usize> = (0..w.tris.len())
        .filter(|&t| w.alive[t] && w.piece[t] == FREE)
        .collect();
    order.sort_by_key(|&t| (flat_tri(t), w.origin[t], t));
    let mut lone = Vec::new();
    for seed in order {
        if group[seed] != usize::MAX {
            continue;
        }
        if flat_tri(seed) {
            lone.push(seed);
            continue;
        }
        let tri = w.tris[seed];
        let n = normal(&w.pos, tri);
        let o = w.pos[tri[0] as usize];
        let id = groups.len();
        groups.push(Group::Facet(w.origin[seed]));
        let x = (w.pos[tri[1] as usize] - o).normalize_or_zero();
        surfaces.push(Surface::Plane(Plane {
            origin: o,
            x,
            y: n.cross(x),
        }));
        group[seed] = id;
        let mut stack = vec![seed];
        while let Some(t) = stack.pop() {
            let tri = w.tris[t];
            for k in 0..3 {
                let Some(&m) = edges.get(&(tri[(k + 1) % 3], tri[k])) else {
                    continue;
                };
                let m = m as usize;
                if group[m] != usize::MAX || w.piece[m] != FREE {
                    continue;
                }
                let mt = w.tris[m];
                let flat = mt
                    .iter()
                    .all(|&v| n.dot(w.pos[v as usize] - o).abs() <= 0.25 * tol::LINEAR);
                if flat && (flat_tri(m) || normal(&w.pos, mt).dot(n) > 0.5) {
                    group[m] = id;
                    stack.push(m);
                }
            }
        }
    }
    // A triangle of no area that touched no facet: the group across its
    // longest edge, until none is left that can join.
    let mut changed = true;
    while changed {
        changed = false;
        lone.retain(|&t| {
            let tri = w.tris[t];
            let k = (0..3)
                .max_by(|&i, &j| {
                    let len = |k: usize| {
                        w.pos[tri[k] as usize].distance(w.pos[tri[(k + 1) % 3] as usize])
                    };
                    len(i).total_cmp(&len(j))
                })
                .unwrap_or(0);
            match edges.get(&(tri[(k + 1) % 3], tri[k])) {
                Some(&m) if group[m as usize] != usize::MAX => {
                    group[t] = group[m as usize];
                    changed = true;
                    false
                }
                _ => true,
            }
        });
    }
    for t in lone {
        // Nothing to join (no neighbour grouped): a facet of its own, which
        // the check reports.
        group[t] = groups.len();
        groups.push(Group::Facet(w.origin[t]));
        surfaces.push(Surface::Plane(Plane {
            origin: w.pos[w.tris[t][0] as usize],
            x: DVec3::X,
            y: DVec3::Y,
        }));
    }
    (group, groups, surfaces)
}

/// Whether the outward normal of a piece is against its surface's normal:
/// by the area-weighted vote of its triangles.
fn piece_reversed(w: &Work<'_>, group: &[usize], g: usize, s: &Surface) -> bool {
    let mut vote = 0.0;
    for (t, &gt) in group.iter().enumerate() {
        if !w.alive[t] || gt != g {
            continue;
        }
        let [a, b, c] = w.tris[t].map(|i| w.pos[i as usize]);
        let n = (b - a).cross(c - a);
        let m = (a + b + c) / 3.0;
        vote += n.dot(s.normal(s.project(m)));
    }
    vote < 0.0
}

/// A curve on `sa` and `sb` through `pts` (in order): a line for two
/// planes, a closed form where one passes through every point, else a
/// traced curve through them. With its range and whether it runs from the
/// first point to the last.
pub(crate) fn edge_curve(
    sa: &Surface,
    sb: &Surface,
    pts: &[DVec3],
) -> Option<(Curve, [f64; 2], bool)> {
    let (p0, p1) = (pts[0], *pts.last()?);
    if let (Surface::Plane(_), Surface::Plane(_)) = (sa, sb) {
        let len = p0.distance(p1);
        return (len > tol::LINEAR).then(|| (Curve::Line(Line::through(p0, p1)), [0.0, len], true));
    }
    for (x, y) in [(sa, sb), (sb, sa)] {
        let Some(an) = crate::intersect::analytic(x, y) else {
            continue;
        };
        for c in an.curves {
            let IsectGeom::Exact { curve, .. } = c.geom else {
                continue;
            };
            if !pts.iter().all(|&p| curve.distance(p) <= 0.01 * tol::LINEAR) {
                continue;
            }
            let mut ts = vec![curve.project(p0)];
            for &p in &pts[1..] {
                let mut t = curve.project(p);
                if let Some(period) = curve.period() {
                    t = nearest_periodic(t, *ts.last().unwrap(), period);
                }
                ts.push(t);
            }
            let (t0, t1) = (ts[0], *ts.last().unwrap());
            if (t1 - t0).abs() <= tol::PARAM {
                continue;
            }
            let (range, forward) = if t1 > t0 {
                ([t0, t1], true)
            } else {
                ([t1, t0], false)
            };
            if on_both(&curve, range, sa, sb) {
                return Some((curve, range, forward));
            }
        }
    }
    let mut points = vec![p0];
    for win in pts.windows(2) {
        if pts.len() <= 3 {
            let mid = 0.5 * (win[0] + win[1]);
            let chord = (win[1] - win[0]).normalize_or_zero();
            points.push(refine_point(sa, sb, mid, Some(chord))?);
        }
        points.push(win[1]);
    }
    let unwrap = |s: &Surface| -> Vec<DVec2> {
        let d = s.domain();
        let mut out: Vec<DVec2> = Vec::with_capacity(points.len());
        for &p in &points {
            let mut uv = s.project(p);
            if let Some(prev) = out.last() {
                if let Some(per) = d.u_period {
                    uv.x = nearest_periodic(uv.x, prev.x, per);
                }
                if let Some(per) = d.v_period {
                    uv.y = nearest_periodic(uv.y, prev.y, per);
                }
            }
            out.push(uv);
        }
        out
    };
    let mut params = vec![0.0];
    for win in points.windows(2) {
        params.push(params.last().unwrap() + win[0].distance(win[1]));
    }
    let len = *params.last().unwrap();
    if len <= tol::LINEAR {
        return None;
    }
    let m = MarchedCurve {
        a: sa.clone(),
        b: sb.clone(),
        uv_a: unwrap(sa),
        uv_b: unwrap(sb),
        points,
        params,
        start: End::Region,
        end: End::Region,
        deviation: 0.0,
    };
    let curve = Curve::Intersection(Arc::new(m));
    on_both(&curve, [0.0, len], sa, sb).then_some((curve, [0.0, len], true))
}

/// Whether `curve` over `range` stays on both surfaces.
fn on_both(curve: &Curve, [t0, t1]: [f64; 2], sa: &Surface, sb: &Surface) -> bool {
    (0..=16).all(|i| {
        let p = curve.eval(t0 + (t1 - t0) * i as f64 / 16.0);
        sa.distance(p) <= 0.5 * tol::LINEAR && sb.distance(p) <= 0.5 * tol::LINEAR
    })
}

/// Shells: faces connected through edges. A shell enclosing positive
/// volume bounds a lump; a negative one is a void of the lump around it.
fn shells(
    w: &Work<'_>,
    solid: &mut Solid,
    chains: &[Chain],
    group: &[usize],
    face_of_group: &[usize],
) {
    let n = face_of_group.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for c in chains {
        let (a, b) = (find(&mut parent, c.g), find(&mut parent, c.h));
        parent[a] = b;
    }
    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for g in 0..n {
        let r = find(&mut parent, g);
        comps.entry(r).or_default().push(g);
    }
    let mut roots: Vec<usize> = comps.keys().copied().collect();
    roots.sort_unstable();
    // Signed volume of every component from its triangles.
    let mut volume: HashMap<usize, f64> = HashMap::new();
    let mut tris_of: HashMap<usize, Vec<[DVec3; 3]>> = HashMap::new();
    for (t, &g) in group.iter().enumerate() {
        if !w.alive[t] {
            continue;
        }
        let r = find(&mut parent, g);
        let [a, b, c] = w.tris[t].map(|i| w.pos[i as usize]);
        *volume.entry(r).or_default() += a.dot(b.cross(c)) / 6.0;
        tris_of.entry(r).or_default().push([a, b, c]);
    }
    let faces = |r: usize| -> Vec<usize> { comps[&r].iter().map(|&g| face_of_group[g]).collect() };
    let mut lumps: Vec<(usize, usize)> = Vec::new();
    for &r in &roots {
        if volume.get(&r).copied().unwrap_or(0.0) > 0.0 {
            lumps.push((r, solid.add_lump(faces(r))));
        }
    }
    for &r in &roots {
        if volume.get(&r).copied().unwrap_or(0.0) > 0.0 {
            continue;
        }
        // A component left with no triangle has no side to be on; the
        // check names its faces (no shell) and they are faceted again.
        let Some(probe) = tris_of.get(&r).map(|t| t[0][0]) else {
            continue;
        };
        let host = lumps
            .iter()
            .find(|(o, _)| inside(&tris_of[o], probe))
            .or(lumps.first());
        if let Some(&(_, lump)) = host {
            solid.add_void(lump, faces(r));
        }
    }
}

/// Ray parity: whether `p` is inside the closed triangle set.
pub(crate) fn inside(tris: &[[DVec3; 3]], p: DVec3) -> bool {
    let d = DVec3::new(0.573_2, 0.311_7, 0.757_9).normalize();
    let mut hits = 0;
    for &[a, b, c] in tris {
        let (e1, e2) = (b - a, c - a);
        let h = d.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-14 {
            continue;
        }
        let s = p - a;
        let u = s.dot(h) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if e2.dot(q) / det > 1e-12 {
            hits += 1;
        }
    }
    hits % 2 == 1
}
