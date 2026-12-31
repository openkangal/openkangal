// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces from a set of half-edges in the parameter plane
//! (docs/design/booleans.md §5).
//!
//! The boundary co-edges of a face (one direction) and the cut edges inside
//! it (both directions) are mapped into one chart. At every node the
//! outgoing half-edges are ordered by angle; walking "next = first outgoing
//! clockwise from the reverse of the arrival" (counter-clockwise for reversed
//! faces) keeps the face on the left and gives every region's boundary
//! cycles. Cycles that meet across a seam are joined (a seam is never a real
//! boundary); positive cycles are outer loops, negative ones holes, assigned
//! to the smallest outer loop around them. Seams that an intersection runs
//! along are real boundaries: the caller passes only the true seams (`seams`).

use super::chart::{area, parity, period_shift, shifts, UvHalf};
use crate::brep::CoEdge;
use crate::surface::Surface;
use crate::tol;
use glam::DVec2;
use std::f64::consts::{PI, TAU};

/// The loops of every face built from `halves` (boundary in one direction,
/// cuts in both, pole segments with `ce = None`).
pub(crate) fn build_faces(
    surface: &Surface,
    reversed: bool,
    mut halves: Vec<UvHalf>,
    seams: &[usize],
) -> Result<Vec<Vec<Vec<CoEdge>>>, &'static str> {
    split_pole_segments(surface, &mut halves);
    let mut alive = vec![true; halves.len()];
    for _ in 0..halves.len() + 1 {
        let g = Graph::new(surface, &halves, &alive);
        let cycles = g.cycles(reversed, &alive)?;
        let cycles = join_seams(surface, &halves, cycles, seams);
        // A cut used in both directions by one cycle does not separate
        // anything (a bridge, a tangent line through a wrapped face): drop it
        // and walk again.
        let mut dropped = false;
        for c in &cycles {
            for &(h, _) in c {
                let Some(ce) = halves[h].ce else { continue };
                if !halves[h].cut || seams.contains(&ce.edge) {
                    continue;
                }
                let twin = c.iter().any(|&(k, _)| {
                    k != h
                        && halves[k]
                            .ce
                            .is_some_and(|o| o.edge == ce.edge && o.reversed != ce.reversed)
                });
                if twin {
                    alive[h] = false;
                    dropped = true;
                }
            }
        }
        if dropped {
            continue;
        }
        return assemble(surface, reversed, &halves, cycles);
    }
    Err("face walk did not settle")
}

/// Split pole segments at the nodes where cut edges reach the pole.
fn split_pole_segments(surface: &Surface, halves: &mut Vec<UvHalf>) {
    let poles: Vec<(usize, DVec2)> = halves
        .iter()
        .filter(|h| h.ce.is_some())
        .flat_map(|h| [(h.start, h.uv[0]), (h.end, *h.uv.last().unwrap())])
        .filter(|(_, uv)| surface.poles().iter().any(|p| (p.v - uv.y).abs() < 1e-9))
        .collect();
    let mut out = Vec::with_capacity(halves.len());
    for h in halves.drain(..) {
        if h.ce.is_some() {
            out.push(h);
            continue;
        }
        let (a, b) = (h.uv[0], h.uv[1]);
        let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
        let mut us: Vec<f64> = poles
            .iter()
            .filter(|(v, uv)| *v == h.start && (uv.y - a.y).abs() < 1e-9)
            .map(|(_, uv)| uv.x)
            .filter(|&u| u > lo + 1e-9 && u < hi - 1e-9)
            .collect();
        us.sort_by(f64::total_cmp);
        us.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
        if b.x < a.x {
            us.reverse();
        }
        let mut prev = a;
        for u in us.into_iter().chain(std::iter::once(b.x)) {
            let q = DVec2::new(u, a.y);
            out.push(UvHalf {
                ce: None,
                uv: vec![prev, q],
                added: Vec::new(),
                start: h.start,
                end: h.start,
                cut: false,
            });
            prev = q;
        }
    }
    *halves = out;
}

struct Graph {
    /// Node of the start / end of every half.
    start: Vec<usize>,
    end: Vec<usize>,
    /// Outgoing halves per node.
    out: Vec<Vec<usize>>,
    /// Angle of the first direction of every half / of the way back at its end.
    out_angle: Vec<f64>,
    back_angle: Vec<f64>,
}

/// How far from a node the walk compares the directions of the halves
/// leaving it (parameter units): the curves' angles there, from their
/// tangent and curvature at the node. Far enough that the bend of curves
/// tangent at the node outweighs the error of their estimated tangents (a
/// fillet running out tangent to a line), far below a sample's length.
const LOOK: f64 = 1e-2;

/// Points nearer to a node than this say nothing of where a curve goes from
/// it: a sample next to the point an edge was cut at, moved onto the seam it
/// is within the tolerance of, shows the seam's direction instead of the
/// curve's.
const BESIDE: f64 = 1e3 * tol::LINEAR;

/// Two chords that turn less than this (radians) are one straight way on.
const STRAIGHT_ON: f64 = 0.1;

/// The points of a half that tell its direction at its first point: without
/// those beside it, unless the whole half is that short.
fn telling(surface: &Surface, h: &UvHalf, from_end: bool) -> Vec<DVec2> {
    let own = |(k, &q): (usize, &DVec2)| h.added.binary_search(&k).is_err().then_some(q);
    let mut pts: Vec<DVec2> = h.uv.iter().enumerate().filter_map(own).collect();
    if from_end {
        pts.reverse();
    }
    // A pole segment has no length in space.
    if h.ce.is_none() || pts.len() < 3 {
        return pts;
    }
    let node = surface.eval(pts[0]);
    let away = |q: DVec2| surface.eval(q).distance(node);
    let reach = away(pts[pts.len() / 2]).max(away(pts[pts.len() - 1]));
    let beside = BESIDE.min(0.1 * reach);
    let first = (1..pts.len() - 1).find(|&k| away(pts[k]) > beside);
    pts.drain(1..first.unwrap_or(pts.len() - 1));
    pts
}

/// The direction in which `pts` leave their first point, as an angle, seen at a
/// distance [`LOOK`] from it. Curves tangent at a node leave it with one
/// tangent: what tells them apart is how they bend (a hole's circle tangent to
/// the boundary circle of the face it is cut in). The tangent and the curvature
/// come from the circle through the first three points, which is exact for a
/// sampled circle; the angle of the first chord alone depends on how finely
/// each curve was sampled.
fn direction(pts: &[DVec2]) -> f64 {
    let p0 = pts.first().copied().unwrap_or(DVec2::ZERO);
    let mut rest = pts
        .iter()
        .copied()
        .filter(|q| q.distance(p0) > 1e-12)
        .peekable();
    let mut p1 = rest.next().unwrap_or(p0 + DVec2::X);
    // A split point next to a sample, straight on: the sample after it says
    // more.
    while let Some(q) = rest.next_if(|&q| {
        let (d1, d2) = (p1 - p0, q - p1);
        d2.length() > 5.0 * d1.length() && d1.angle_to(d2).abs() < STRAIGHT_ON
    }) {
        p1 = q;
    }
    let d1 = p1 - p0;
    let chord = d1.y.atan2(d1.x);
    let Some(p2) = rest.find(|q| q.distance(p1) > 1e-12) else {
        return chord;
    };
    let d2 = p2 - p0;
    let (l1, l2, l12) = (d1.length(), d2.length(), (p2 - p1).length());
    // Two chords of very different lengths or turning sharply do not lie on
    // one smooth arc: the chord it is.
    if !(0.2..=5.0).contains(&(l12 / l1)) {
        return chord;
    }
    // Signed curvature, positive when the curve turns left.
    let kappa = 2.0 * d1.perp_dot(d2) / (l1 * l2 * l12);
    if (kappa * l1).abs() > 0.5 {
        return chord;
    }
    // A chord of length l turns from the tangent by asin(κ l / 2).
    let tangent = chord - (kappa * l1 / 2.0).clamp(-1.0, 1.0).asin();
    // Seen no farther than the points reach: past them the circle is a guess,
    // and on a short, tightly bent cut edge (two nearly equal crossing
    // cylinders, R = 100) it turns the angle by more than a full turn.
    tangent + kappa * LOOK.min(l2) / 2.0
}

impl Graph {
    fn new(surface: &Surface, halves: &[UvHalf], alive: &[bool]) -> Graph {
        let dom = surface.domain();
        let pole_vs: Vec<f64> = surface.poles().iter().map(|p| p.v).collect();
        let mut nodes: Vec<(usize, DVec2)> = Vec::new();
        let mut node = |v: usize, uv: DVec2| -> usize {
            let at_pole = pole_vs.iter().any(|&pv| (pv - uv.y).abs() < 1e-9);
            for (i, &(w, q)) in nodes.iter().enumerate() {
                if w != v {
                    continue;
                }
                let same = if at_pole {
                    (q.x - uv.x).abs() < 1e-7
                } else {
                    (dom.u_period.is_none() || (q.x - uv.x).abs() < PI)
                        && (dom.v_period.is_none() || (q.y - uv.y).abs() < PI)
                };
                if same {
                    return i;
                }
            }
            nodes.push((v, uv));
            nodes.len() - 1
        };
        let n = halves.len();
        let mut start = vec![usize::MAX; n];
        let mut end = vec![usize::MAX; n];
        for (i, h) in halves.iter().enumerate() {
            if alive[i] {
                start[i] = node(h.start, h.uv[0]);
                end[i] = node(h.end, *h.uv.last().unwrap());
            }
        }
        let mut out = vec![Vec::new(); nodes.len()];
        for i in 0..n {
            if alive[i] {
                out[start[i]].push(i);
            }
        }
        let angles = |from_end: bool| {
            let angle = |h: &UvHalf| direction(&telling(surface, h, from_end));
            halves.iter().map(angle).collect()
        };
        Graph {
            start,
            end,
            out,
            out_angle: angles(false),
            back_angle: angles(true),
        }
    }

    /// The boundary cycles (indices of halves, with no shift yet), after
    /// removing dangling cut edges.
    fn cycles(
        &self,
        reversed: bool,
        alive: &[bool],
    ) -> Result<Vec<Vec<(usize, DVec2)>>, &'static str> {
        let s = if reversed { -1.0 } else { 1.0 };
        let n = alive.len();
        let mut seen: Vec<bool> = alive.iter().map(|a| !a).collect();
        let mut cycles = Vec::new();
        for h0 in 0..n {
            if seen[h0] {
                continue;
            }
            let mut cycle = Vec::new();
            let mut h = h0;
            loop {
                if seen[h] {
                    if h != h0 {
                        return Err("face walk entered a cycle twice");
                    }
                    break;
                }
                seen[h] = true;
                cycle.push((h, DVec2::ZERO));
                let candidates = &self.out[self.end[h]];
                let back = self.back_angle[h];
                let next = candidates
                    .iter()
                    .map(|&o| {
                        let mut r = (s * (back - self.out_angle[o])).rem_euclid(TAU);
                        if r < 1e-12 {
                            r = TAU;
                        }
                        (r, o)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                match next {
                    Some((_, o)) => h = o,
                    None => return Err("face walk reached a dead end"),
                }
                if cycle.len() > n {
                    return Err("face walk does not close");
                }
            }
            cycles.push(cycle);
        }
        let _ = &self.start;
        Ok(cycles)
    }
}

/// Join cycles that use one seam edge in opposite directions.
fn join_seams(
    surface: &Surface,
    halves: &[UvHalf],
    mut cycles: Vec<Vec<(usize, DVec2)>>,
    seams: &[usize],
) -> Vec<Vec<(usize, DVec2)>> {
    'outer: loop {
        for i in 0..cycles.len() {
            for (pi, &(h1, s1)) in cycles[i].iter().enumerate() {
                let Some(ce) = halves[h1].ce else { continue };
                if !seams.contains(&ce.edge) {
                    continue;
                }
                for j in 0..cycles.len() {
                    if j == i {
                        continue;
                    }
                    let found = cycles[j].iter().position(|&(k, _)| {
                        halves[k]
                            .ce
                            .is_some_and(|o| o.edge == ce.edge && o.reversed != ce.reversed)
                    });
                    let Some(pj) = found else { continue };
                    let (h2, s2) = cycles[j][pj];
                    // Shift cycle j so that h2 ends where h1 starts.
                    let a = halves[h1].uv[0] + s1;
                    let b = *halves[h2].uv.last().unwrap() + s2;
                    let d = period_shift(surface, b, a);
                    let cj = cycles[j].clone();
                    let mut joined: Vec<(usize, DVec2)> = cycles[i][..pi].to_vec();
                    joined.extend(
                        cj[pj + 1..]
                            .iter()
                            .chain(cj[..pj].iter())
                            .map(|&(k, s)| (k, s + d)),
                    );
                    joined.extend_from_slice(&cycles[i][pi + 1..]);
                    let (lo, hi) = (i.min(j), i.max(j));
                    cycles.remove(hi);
                    cycles.remove(lo);
                    cycles.push(joined);
                    continue 'outer;
                }
            }
        }
        return cycles;
    }
}

fn cycle_polygon(halves: &[UvHalf], c: &[(usize, DVec2)]) -> Vec<DVec2> {
    let mut poly = Vec::new();
    for &(h, s) in c {
        let uv = &halves[h].uv;
        poly.extend(uv[..uv.len() - 1].iter().map(|&q| q + s));
    }
    poly
}

fn assemble(
    surface: &Surface,
    reversed: bool,
    halves: &[UvHalf],
    cycles: Vec<Vec<(usize, DVec2)>>,
) -> Result<Vec<Vec<Vec<CoEdge>>>, &'static str> {
    let sense = if reversed { -1.0 } else { 1.0 };
    let mut outers = Vec::new();
    let mut holes = Vec::new();
    for c in cycles {
        if c.iter().all(|&(h, _)| halves[h].ce.is_none()) {
            continue;
        }
        let poly = cycle_polygon(halves, &c);
        let a = sense * area(&poly);
        if a.abs() <= 1e-14 {
            return Err("face piece of zero area");
        }
        if a > 0.0 {
            outers.push((c, poly, a));
        } else {
            holes.push((c, poly));
        }
    }
    let mut faces: Vec<Vec<Vec<CoEdge>>> = outers
        .iter()
        .map(|(c, _, _)| vec![coedges(halves, c)])
        .collect();
    for (c, poly) in holes {
        // A point just outside the hole, in the region around it.
        let (a, b) = (poly[0], poly[1 % poly.len()]);
        let d = b - a;
        let probe = (a + b) / 2.0 + DVec2::new(-d.y, d.x) * (sense * 1e-6);
        let mut best: Option<(f64, usize)> = None;
        for (k, (_, op, oa)) in outers.iter().enumerate() {
            let (lo, hi) = super::chart::bounds(std::slice::from_ref(op));
            let inside = shifts(surface, probe, lo, hi)
                .into_iter()
                .any(|q| parity(std::slice::from_ref(op), q));
            if inside && best.is_none_or(|x| *oa < x.0) {
                best = Some((*oa, k));
            }
        }
        match best {
            Some((_, k)) => faces[k].push(coedges(halves, &c)),
            None => return Err("hole loop outside every outer loop"),
        }
    }
    Ok(faces)
}

fn coedges(halves: &[UvHalf], c: &[(usize, DVec2)]) -> Vec<CoEdge> {
    c.iter().filter_map(|&(h, _)| halves[h].ce).collect()
}
