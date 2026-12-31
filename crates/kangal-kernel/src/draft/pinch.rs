// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tangent contacts that the draft opens (docs/design/draft_angle.md §1.4).
//!
//! A face `P` that is not drafted may reach a tangent edge between a
//! drafted face `D` and a face `R` tangent to it (a round on the drafted
//! hub) without crossing it: it touches the tangent edge over a short stretch
//! and cuts `R` there along an edge `X` from `v_in` to `v_out`. (The top of
//! a passage in a pump cover reaches the contact circle of the fillet on the
//! hub so.) Drafting `D` moves it away from `P`, so
//! `P` no longer reaches `R`: the touching stretch is gone and `D` closes
//! between them. The same-topology rebuild cannot place `v_in` and `v_out`
//! (on three surfaces, two of them tangent), so the topology is changed first
//! and the draft runs again:
//!
//! ```text
//!   before:  D: … b_in → a_in … a_out → b_out …    P: … X(v_out→v_in) …
//!            R: … X(v_in→v_out) …
//!   after:   D: … b_in → BG(v_in'→v_out') → b_out …   and   a_in … a_out → G(v_out→v_in)
//!            P: … BG(v_out'→v_in') …                    R: … G(v_in→v_out) …
//! ```
//!
//! `G` runs along the tangent edge's carrier over the gap; `BG` (between `P`
//! and `D`) is intersected again by the draft; `b_in` and `b_out` end on new
//! vertices `v_in'` and `v_out'`. Faces keep their indices; `D` gets one more
//! loop. Whether `P` really separates from `R` is decided by the checks of the
//! rebuilt solid (faces that would cross are still refused).
//!
//! When `P` touches the tangent edge at one point only, the booleans leave
//! one vertex `v` with four edges (two between `R` and `D`, two between `P`
//! and `D`) that `D`'s loop passes twice. There the `P` edges get a new
//! vertex `v'` and `D`'s loop splits into the run of `R` edges closed at `v`
//! and the run of `P` edges closed at `v'`.
//!
//! On a periodic `D` (the hub's cone) two loops that both run round it are
//! joined across a seam edge on the line `u = 0`, as every band face is
//! bounded by one loop.

use super::tangent_at;
use crate::brep::{CoEdge, Edge, EdgeId, FaceId, Solid, VertexId};
use crate::curve::{Curve, Line};
use crate::shell::offset::range_on;
use glam::DVec3;

/// One touching stretch: the edge `x` between `p` and `r`, with the
/// tangent edge's pieces `a_*` (between `r` and `d`) and the edges `b_*`
/// (between `p` and `d`) at its ends.
struct Pinch {
    x: EdgeId,
    p: FaceId,
    r: FaceId,
    d: FaceId,
    v_in: VertexId,
    v_out: VertexId,
}

/// `solid` with every touching stretch on a drafted face opened, or `None`
/// when there is none.
pub(super) fn open_pinches(solid: &Solid, chosen: &[bool]) -> Option<Solid> {
    let pinches = find(solid, chosen);
    let points = find_points(solid, chosen);
    if pinches.is_empty() && points.is_empty() {
        return None;
    }
    let mut s = solid.clone();
    for pc in pinches {
        open(&mut s, &pc)?;
    }
    for pt in points {
        open_point(&mut s, &pt)?;
    }
    Some(s)
}

/// A touch at one point: vertex `v` where `P` meets the tangent edge
/// between `R` and the drafted `D`; `D`'s loop passes `v` twice.
struct PointTouch {
    v: VertexId,
    r: FaceId,
    d: FaceId,
}

fn find_points(s: &Solid, chosen: &[bool]) -> Vec<PointTouch> {
    let mut out = Vec::new();
    for v in 0..s.vertices.len() {
        let es = at_vertex(s, v);
        if es.len() != 4 {
            continue;
        }
        let Some(pairs) = es
            .iter()
            .map(|&e| two_faces(s, e))
            .collect::<Option<Vec<[FaceId; 2]>>>()
        else {
            continue;
        };
        // D: the face on all four edges.
        let Some(d) = pairs[0]
            .iter()
            .copied()
            .find(|f| pairs.iter().all(|p| p.contains(f)))
        else {
            continue;
        };
        if !chosen[d] {
            continue;
        }
        let mut others: Vec<FaceId> = pairs
            .iter()
            .map(|p| if p[0] == d { p[1] } else { p[0] })
            .collect();
        others.sort_unstable();
        // Two edges with R, two with P.
        if others[0] != others[1] || others[2] != others[3] || others[0] == others[2] {
            continue;
        }
        let (f0, f1) = (others[0], others[2]);
        let t0 = tangent_at(s, f0, d, s.vertices[v]);
        let t1 = tangent_at(s, f1, d, s.vertices[v]);
        // Exactly one of them is tangent to D there: that is R.
        let r = match (t0, t1) {
            (true, false) => f0,
            (false, true) => f1,
            _ => continue,
        };
        out.push(PointTouch { v, r, d });
    }
    out
}

/// Opens a touch at one point: `D`'s loop `… a → v → b … b → v → a …`
/// becomes the run of `a` edges closed at `v` and the run of `b` edges
/// closed at a new vertex `w`.
fn open_point(s: &mut Solid, pt: &PointTouch) -> Option<()> {
    let (l, lp) = s.faces[pt.d]
        .loops
        .iter()
        .enumerate()
        .find(|(_, lp)| lp.iter().filter(|ce| s.coedge_start(**ce) == pt.v).count() == 2)
        .map(|(l, lp)| (l, lp.clone()))?;
    let n = lp.len();
    let starts: Vec<usize> = (0..n).filter(|&k| s.coedge_start(lp[k]) == pt.v).collect();
    let seg = |from: usize, to: usize| -> Vec<CoEdge> {
        (0..(to + n - from) % n)
            .map(|j| lp[(from + j) % n])
            .collect()
    };
    let (s0, s1) = (seg(starts[0], starts[1]), seg(starts[1], starts[0]));
    let on_r = |ce: &CoEdge| s.edge_faces(ce.edge).contains(&pt.r);
    // Each run starts and ends on the same side.
    let (run, rest) = match (on_r(&s0[0]), on_r(&s1[0])) {
        (true, false) => (s0, s1),
        (false, true) => (s1, s0),
        _ => return None,
    };
    if !on_r(run.last()?) || on_r(rest.last()?) {
        return None;
    }
    let w = s.vertices.len();
    s.vertices.push(s.vertices[pt.v]);
    for ce in [rest[0], *rest.last()?] {
        let e = &mut s.edges[ce.edge];
        if e.start == pt.v {
            e.start = w;
        }
        if e.end == pt.v {
            e.end = w;
        }
    }
    s.faces[pt.d].loops[l] = rest;
    s.faces[pt.d].loops.push(run);
    let k = s.faces[pt.d].loops.len() - 1;
    join_wrapped(s, pt.d, l, k)
}

/// The edges at vertex `v`.
fn at_vertex(s: &Solid, v: VertexId) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| s.edges[e].start == v || s.edges[e].end == v)
        .collect()
}

/// The two faces of edge `e`, when it has two different ones.
fn two_faces(s: &Solid, e: EdgeId) -> Option<[FaceId; 2]> {
    let f = s.edge_faces(e);
    (f.len() == 2 && f[0] != f[1] && !s.edges[e].seam).then(|| [f[0], f[1]])
}

fn find(s: &Solid, chosen: &[bool]) -> Vec<Pinch> {
    let mut out: Vec<Pinch> = Vec::new();
    for x in 0..s.edges.len() {
        let Some(faces) = two_faces(s, x) else {
            continue;
        };
        let (v0, v1) = (s.edges[x].start, s.edges[x].end);
        if v0 == v1 {
            continue;
        }
        for (p, r) in [(faces[0], faces[1]), (faces[1], faces[0])] {
            // At each end: X, one edge R–D and one edge P–D, D drafted and
            // tangent to R there.
            let ends: Option<Vec<FaceId>> = [v0, v1]
                .iter()
                .map(|&v| {
                    let es = at_vertex(s, v);
                    if es.len() != 3 {
                        return None;
                    }
                    let others: Vec<[FaceId; 2]> = es
                        .iter()
                        .filter(|&&e| e != x)
                        .map(|&e| two_faces(s, e))
                        .collect::<Option<_>>()?;
                    let d_of = |pair: [FaceId; 2], with: FaceId| {
                        pair.contains(&with)
                            .then(|| if pair[0] == with { pair[1] } else { pair[0] })
                    };
                    let (da, db) = match (others[0], others[1]) {
                        (a, b) if d_of(a, r).is_some() && d_of(b, p).is_some() => {
                            (d_of(a, r)?, d_of(b, p)?)
                        }
                        (b, a) if d_of(a, r).is_some() && d_of(b, p).is_some() => {
                            (d_of(a, r)?, d_of(b, p)?)
                        }
                        _ => return None,
                    };
                    (da == db
                        && da != p
                        && da != r
                        && chosen[da]
                        && tangent_at(s, r, da, s.vertices[v]))
                    .then_some(da)
                })
                .collect();
            let Some(ends) = ends else {
                continue;
            };
            if ends[0] != ends[1] {
                continue;
            }
            let d = ends[0];
            // R runs along X from v_in to v_out.
            let Some(rx) = s.faces[r].loops.iter().flatten().find(|ce| ce.edge == x) else {
                continue;
            };
            let (v_in, v_out) = (s.coedge_start(*rx), s.coedge_end(*rx));
            if out.iter().any(|q| q.x == x) {
                continue;
            }
            out.push(Pinch {
                x,
                p,
                r,
                d,
                v_in,
                v_out,
            });
        }
    }
    out
}

/// The position of the co-edge of `e` in face `f`: (loop, index).
fn position(s: &Solid, f: FaceId, e: EdgeId) -> Option<(usize, usize)> {
    s.faces[f]
        .loops
        .iter()
        .enumerate()
        .find_map(|(l, lp)| lp.iter().position(|ce| ce.edge == e).map(|k| (l, k)))
}

fn open(s: &mut Solid, pc: &Pinch) -> Option<()> {
    // D's loop through both ends: b_in → a_in … a_out → b_out.
    let (l, _) = s.faces[pc.d].loops.iter().enumerate().find_map(|(l, lp)| {
        lp.iter()
            .position(|ce| s.coedge_end(*ce) == pc.v_in)
            .map(|k| (l, k))
    })?;
    let lp = s.faces[pc.d].loops[l].clone();
    let n = lp.len();
    let i_in = lp.iter().position(|ce| s.coedge_start(*ce) == pc.v_in)?;
    let i_out = lp.iter().position(|ce| s.coedge_end(*ce) == pc.v_out)?;
    let (a_in, b_in) = (lp[i_in], lp[(i_in + n - 1) % n]);
    let b_out = lp[(i_out + 1) % n];
    if two_faces(s, a_in.edge)?.contains(&pc.p) || !two_faces(s, b_in.edge)?.contains(&pc.p) {
        return None;
    }
    if !two_faces(s, b_out.edge)?.contains(&pc.p) {
        return None;
    }
    // The run a_in … a_out, and the rest from b_out round to b_in.
    let run: Vec<CoEdge> = (0..n)
        .map(|j| lp[(i_in + j) % n])
        .take((i_out + n - i_in) % n + 1)
        .collect();
    let rest: Vec<CoEdge> = (0..n)
        .map(|j| lp[(i_out + 1 + j) % n])
        .take(n - run.len())
        .collect();
    let (pin, pout) = (s.vertices[pc.v_in], s.vertices[pc.v_out]);
    // G on the tangent edge's carrier, in D from v_out to v_in.
    let carrier = s.edges[a_in.edge].curve.clone();
    let g_edge = if a_in.reversed {
        // The carrier runs against D's direction: from v_in to v_out.
        let range = range_on(&carrier, pin, pout, false)?;
        Edge {
            curve: carrier,
            t0: range[0],
            t1: range[1],
            start: pc.v_in,
            end: pc.v_out,
            seam: false,
            gap: 0.0,
        }
    } else {
        let range = range_on(&carrier, pout, pin, false)?;
        Edge {
            curve: carrier,
            t0: range[0],
            t1: range[1],
            start: pc.v_out,
            end: pc.v_in,
            seam: false,
            gap: 0.0,
        }
    };
    let g_fwd_in_d = g_edge.start == pc.v_out;
    // New ends of b_in and b_out (on P and D only).
    let (w_in, w_out) = (s.vertices.len(), s.vertices.len() + 1);
    s.vertices.push(pin);
    s.vertices.push(pout);
    for (ce, v, w) in [(b_in, pc.v_in, w_in), (b_out, pc.v_out, w_out)] {
        let e = &mut s.edges[ce.edge];
        if e.start == v {
            e.start = w;
        }
        if e.end == v {
            e.end = w;
        }
    }
    // BG takes X's place, from v_in' to v_out' (D's direction); its curve
    // is found again by the draft.
    let dir = (pout - pin).try_normalize()?;
    s.edges[pc.x] = Edge {
        curve: Curve::Line(Line { origin: pin, dir }),
        t0: 0.0,
        t1: (pout - pin).length(),
        start: w_in,
        end: w_out,
        seam: false,
        gap: 0.0,
    };
    let g = s.edges.len();
    s.edges.push(g_edge);
    // R: X → G (R ran from v_in to v_out); P: X → BG reversed.
    let (rl, rk) = position(s, pc.r, pc.x)?;
    s.faces[pc.r].loops[rl][rk] = CoEdge {
        edge: g,
        reversed: g_fwd_in_d,
    };
    let (pl, pk) = position(s, pc.p, pc.x)?;
    s.faces[pc.p].loops[pl][pk] = CoEdge {
        edge: pc.x,
        reversed: true,
    };
    // D: the rest closed by BG, the run closed by G.
    let mut outer = rest;
    outer.push(CoEdge {
        edge: pc.x,
        reversed: false,
    });
    let mut inner = run;
    inner.push(CoEdge {
        edge: g,
        reversed: !g_fwd_in_d,
    });
    s.faces[pc.d].loops[l] = outer;
    s.faces[pc.d].loops.push(inner);
    let k = s.faces[pc.d].loops.len() - 1;
    join_wrapped(s, pc.d, l, k)
}

/// The parameter `u` of `p` on face `f`'s surface, wrapped into
/// `[−period/2, period/2)` about the seam line `u = 0`.
fn wrapped_u(s: &Solid, f: FaceId, period: f64, p: DVec3) -> f64 {
    let u = s.faces[f].surface.project(p).x;
    (u + 0.5 * period).rem_euclid(period) - 0.5 * period
}

/// How many times loop `l` of face `f` runs round the period in `u`.
fn winding(s: &Solid, f: FaceId, l: usize, period: f64) -> i64 {
    let mut total = 0.0;
    for ce in &s.faces[f].loops[l] {
        let e = &s.edges[ce.edge];
        let n = 32;
        let pts: Vec<DVec3> = (0..=n)
            .map(|k| {
                let t = e.t0 + (e.t1 - e.t0) * k as f64 / n as f64;
                e.eval(if ce.reversed { e.t0 + e.t1 - t } else { t })
            })
            .collect();
        for w in pts.windows(2) {
            let (a, b) = (
                s.faces[f].surface.project(w[0]).x,
                s.faces[f].surface.project(w[1]).x,
            );
            total += (b - a + 0.5 * period).rem_euclid(period) - 0.5 * period;
        }
    }
    (total / period).round() as i64
}

/// A vertex of loop `l` of face `f` on the seam line `u = 0`, splitting
/// the edge that crosses it when no vertex lies there.
fn seam_vertex(s: &mut Solid, f: FaceId, l: usize, period: f64) -> Option<VertexId> {
    let eps = 1e-9 * period;
    let lp = s.faces[f].loops[l].clone();
    for ce in &lp {
        let v = s.coedge_start(*ce);
        if wrapped_u(s, f, period, s.vertices[v]).abs() <= eps {
            return Some(v);
        }
    }
    for ce in &lp {
        let e = s.edges[ce.edge].clone();
        let h = |t: f64| wrapped_u(s, f, period, e.eval(t));
        let n = 64;
        for k in 0..n {
            let (mut a, mut b) = (
                e.t0 + (e.t1 - e.t0) * k as f64 / n as f64,
                e.t0 + (e.t1 - e.t0) * (k + 1) as f64 / n as f64,
            );
            let (ha, hb) = (h(a), h(b));
            // A crossing of u = 0, not of the opposite line.
            if ha * hb > 0.0 || (ha - hb).abs() > 0.25 * period {
                continue;
            }
            for _ in 0..100 {
                let m = 0.5 * (a + b);
                if h(m) * ha > 0.0 {
                    a = m;
                } else {
                    b = m;
                }
            }
            let t = 0.5 * (a + b);
            if t <= e.t0 || t >= e.t1 {
                continue;
            }
            return Some(split(s, ce.edge, t));
        }
    }
    None
}

/// Splits edge `e` at parameter `t`: the second part is a new edge, put
/// after (before, when reversed) the first in every loop using it.
fn split(s: &mut Solid, e: EdgeId, t: f64) -> VertexId {
    let w = s.vertices.len();
    s.vertices.push(s.edges[e].eval(t));
    let mut second = s.edges[e].clone();
    second.t0 = t;
    second.start = w;
    s.edges[e].t1 = t;
    s.edges[e].end = w;
    let e2 = s.edges.len();
    s.edges.push(second);
    for face in &mut s.faces {
        for lp in &mut face.loops {
            if let Some(k) = lp.iter().position(|ce| ce.edge == e) {
                let rev = lp[k].reversed;
                let at = if rev { k } else { k + 1 };
                lp.insert(
                    at,
                    CoEdge {
                        edge: e2,
                        reversed: rev,
                    },
                );
            }
        }
    }
    w
}

/// When loops `a` and `b` of face `f` both run round a periodic surface (a
/// band), joins them into one loop across a seam edge on the line `u = 0`,
/// as every band face is bounded (a loop that is closed in the chart).
fn join_wrapped(s: &mut Solid, f: FaceId, a: usize, b: usize) -> Option<()> {
    let Some(period) = s.faces[f].surface.domain().u_period else {
        return Some(());
    };
    if winding(s, f, b, period) == 0 {
        return Some(());
    }
    let wa = seam_vertex(s, f, a, period)?;
    let wb = seam_vertex(s, f, b, period)?;
    let (pa, pb) = (s.vertices[wa], s.vertices[wb]);
    let dir = (pb - pa).try_normalize()?;
    let seam = s.edges.len();
    s.edges.push(Edge {
        curve: Curve::Line(Line { origin: pa, dir }),
        t0: 0.0,
        t1: (pb - pa).length(),
        start: wa,
        end: wb,
        seam: true,
        gap: 0.0,
    });
    let rotated = |s: &Solid, l: usize, v: VertexId| -> Option<Vec<CoEdge>> {
        let lp = &s.faces[f].loops[l];
        let k = lp.iter().position(|ce| s.coedge_start(*ce) == v)?;
        Some((0..lp.len()).map(|j| lp[(k + j) % lp.len()]).collect())
    };
    let mut joined = rotated(s, a, wa)?;
    joined.push(CoEdge {
        edge: seam,
        reversed: false,
    });
    joined.extend(rotated(s, b, wb)?);
    joined.push(CoEdge {
        edge: seam,
        reversed: true,
    });
    let loops = &mut s.faces[f].loops;
    loops[a] = joined;
    loops.remove(b);
    Some(())
}
