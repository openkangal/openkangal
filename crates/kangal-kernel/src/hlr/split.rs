// SPDX-License-Identifier: AGPL-3.0-or-later
//! Visibility along the pieces: split at their crossings in the view
//! plane (where the visibility of a piece can change), each interval
//! classified by the occluders, and the result turned into primitives.

use super::model::Model;
use super::outline::Path;
use super::paths::Piece;
use super::{ProjectedEdge, ViewFrame};
use crate::curve::Curve;
use crate::draw2d::Prim;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Where the pieces cross or touch each other in the view plane: for every
/// piece, the parameters of those points and of its turns (sorted, without
/// its ends).
pub(super) fn crossings(pieces: &[Piece], frame: &ViewFrame, tol: f64) -> Vec<Vec<f64>> {
    struct Seg {
        piece: usize,
        k: usize,
        a: DVec2,
        b: DVec2,
    }
    let mut segs = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        for (k, w) in p.samples.windows(2).enumerate() {
            segs.push(Seg {
                piece: i,
                k,
                a: frame.to_plane(w[0].1),
                b: frame.to_plane(w[1].1),
            });
        }
    }
    let mut out = vec![Vec::new(); pieces.len()];
    if segs.is_empty() {
        return out;
    }
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for s in &segs {
        lo = lo.min(s.a.min(s.b));
        hi = hi.max(s.a.max(s.b));
    }
    lo -= DVec2::splat(tol);
    hi += DVec2::splat(tol);
    let n = ((segs.len() as f64).sqrt() / 2.0).clamp(1.0, 512.0) as usize;
    let size = (hi - lo) / n as f64;
    let size = size.max(DVec2::splat(1e-9));
    let cell = |p: DVec2| {
        let c = ((p - lo) / size).floor();
        (
            (c.x.max(0.0) as usize).min(n - 1),
            (c.y.max(0.0) as usize).min(n - 1),
        )
    };
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); n * n];
    for (si, s) in segs.iter().enumerate() {
        let (x0, y0) = cell(s.a.min(s.b) - DVec2::splat(tol));
        let (x1, y1) = cell(s.a.max(s.b) + DVec2::splat(tol));
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid[x * n + y].push(si);
            }
        }
    }
    let param = |s: &Seg, f: f64| {
        let w = &pieces[s.piece].samples;
        w[s.k].0 + (w[s.k + 1].0 - w[s.k].0) * f
    };
    // On the chord it was found on or one beside it.
    let near_seg = |s: &Seg, t: f64| {
        let w = &pieces[s.piece].samples;
        let (a, b) = (s.k.saturating_sub(1), (s.k + 2).min(w.len() - 1));
        (w[a].0..=w[b].0).contains(&t)
    };
    // Every pair once: in the cell holding the low corner of the overlap of
    // their boxes (no set of seen pairs to keep).
    for (c, bucket) in grid.iter().enumerate() {
        for (x, &i) in bucket.iter().enumerate() {
            let s = &segs[i];
            let (slo, shi) = (s.a.min(s.b), s.a.max(s.b));
            for &j in &bucket[x + 1..] {
                let t = &segs[j];
                if s.piece == t.piece {
                    continue;
                }
                let (tlo, thi) = (t.a.min(t.b), t.a.max(t.b));
                let lo = slo.max(tlo) - DVec2::splat(tol);
                let hi = shi.min(thi) + DVec2::splat(tol);
                if lo.x > hi.x || lo.y > hi.y {
                    continue;
                }
                let (cx, cy) = cell(lo);
                if cx * n + cy != c {
                    continue;
                }
                for (f, g) in meet(s.a, s.b, t.a, t.b, tol) {
                    let (u, v) = (param(s, f), param(t, g));
                    let (u, v) = on_curves([&pieces[s.piece], &pieces[t.piece]], frame, [u, v])
                        .filter(|w| near_seg(s, w[0]) && near_seg(t, w[1]))
                        .map_or((u, v), |w| (w[0], w[1]));
                    out[s.piece].push(u);
                    out[t.piece].push(v);
                }
            }
        }
    }
    for (i, ts) in out.iter_mut().enumerate() {
        let (t0, t1) = (pieces[i].t0, pieces[i].t1);
        ts.extend_from_slice(&pieces[i].turns);
        let gap = 1e-9 * (t1 - t0).abs().max(1e-12);
        ts.retain(|&t| t > t0 + gap && t < t1 - gap);
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < gap);
    }
    out
}

/// Where the two paths cross in the view plane, from the parameters `at` where
/// their chords do: a chord lies up to the chord tolerance beside its curve,
/// and two that cross at a small angle cross far from where the curves do.
/// `None` where the search does not settle (paths that only touch).
fn on_curves(pieces: [&Piece; 2], frame: &ViewFrame, at: [f64; 2]) -> Option<[f64; 2]> {
    let [p, q] = pieces.map(|x| match &x.path {
        Path::Curve(c) => Some(c),
        Path::Poly(_) => None,
    });
    // Two lines are their chords.
    if matches!((p?, q?), (Curve::Line(_), Curve::Line(_))) {
        return None;
    }
    let (p, q) = (p?, q?);
    let flat = |v: DVec3| DVec2::new(v.dot(frame.x), v.dot(frame.y));
    let [mut t, mut u] = at;
    for _ in 0..12 {
        let (dp, dq) = (flat(p.d1(t)), flat(q.d1(u)));
        let den = dp.perp_dot(dq);
        if den.abs() <= 1e-6 * dp.length() * dq.length() {
            return None;
        }
        let (a, b) = (p.eval(t), q.eval(u));
        let off = flat(b - a);
        let (dt, du) = (off.perp_dot(dq) / den, off.perp_dot(dp) / den);
        (t, u) = (t + dt, u + du);
        if !(t.is_finite() && u.is_finite()) {
            return None;
        }
        if (dp * dt).length().max((dq * du).length()) <= 1e-10 * (1.0 + a.length()) {
            return Some([t, u]);
        }
    }
    None
}

/// Where segments `ab` and `cd` meet: fractions along each. A crossing, or
/// an end of one lying on the other within `tol` (a T-junction, or the end
/// of an overlap).
fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2, tol: f64) -> Vec<(f64, f64)> {
    let r = b - a;
    let s = d - c;
    let den = r.perp_dot(s);
    let mut out = Vec::new();
    if den.abs() > 1e-12 * r.length() * s.length() {
        let f = (c - a).perp_dot(s) / den;
        let g = (c - a).perp_dot(r) / den;
        let (ef, eg) = (tol / r.length().max(1e-300), tol / s.length().max(1e-300));
        if (-ef..=1.0 + ef).contains(&f) && (-eg..=1.0 + eg).contains(&g) {
            out.push((f.clamp(0.0, 1.0), g.clamp(0.0, 1.0)));
            return out;
        }
    }
    // Ends on the other segment (parallel overlaps, or touching).
    let on = |p: DVec2, a: DVec2, b: DVec2| -> Option<f64> {
        let ab = b - a;
        let l = ab.length_squared();
        if l < 1e-300 {
            return None;
        }
        let f = ((p - a).dot(ab) / l).clamp(0.0, 1.0);
        ((a + ab * f).distance(p) <= tol).then_some(f)
    };
    for (p, g) in [(c, 0.0), (d, 1.0)] {
        if let Some(f) = on(p, a, b) {
            out.push((f, g));
        }
    }
    for (p, f) in [(a, 0.0), (b, 1.0)] {
        if let Some(g) = on(p, c, d) {
            out.push((f, g));
        }
    }
    out
}

/// How many points of an interval are tested: a line changes only where it
/// crosses something; a curve that runs on without a cut, as a circle does,
/// is looked at more often the more of it there is.
fn probes(piece: &Piece, share: f64) -> usize {
    match &piece.path {
        Path::Curve(Curve::Line(_)) => 3,
        _ => ((9.0 * share).ceil() as usize).clamp(3, 9),
    }
}

/// The piece's intervals of constant visibility, `(ta, tb, visible)`, in
/// order, neighbours of equal visibility joined.
pub(super) fn intervals(m: &Model, piece: &Piece, cuts: &[f64]) -> Vec<(f64, f64, bool)> {
    let hidden = |t: f64| m.hidden(test_point(m, piece, t));
    let mut ts = vec![piece.t0];
    ts.extend_from_slice(cuts);
    ts.push(piece.t1);
    let mut out: Vec<(f64, f64, bool)> = Vec::new();
    let push = |a: f64, b: f64, vis: bool, out: &mut Vec<(f64, f64, bool)>| match out.last_mut() {
        Some(last) if last.2 == vis => last.1 = b,
        _ => out.push((a, b, vis)),
    };
    for w in ts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a <= 0.0 {
            continue;
        }
        let looks = probes(piece, (b - a) / (piece.t1 - piece.t0));
        let probe: Vec<bool> = (1..=looks)
            .map(|k| hidden(a + (b - a) * k as f64 / (looks + 1) as f64))
            .collect();
        if probe.iter().all(|&h| h == probe[0]) {
            push(a, b, !probe[0], &mut out);
            continue;
        }
        // The occluders change inside: find where, by bisection between
        // probes of different visibility.
        // The points tested are among these.
        let n = 3 * (looks + 1);
        let fs: Vec<f64> = (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect();
        let hs: Vec<bool> = fs.iter().map(|&t| hidden(t)).collect();
        let mut start = a;
        for k in 1..=n {
            if hs[k] != hs[k - 1] {
                let (mut lo, mut hi) = (fs[k - 1], fs[k]);
                for _ in 0..40 {
                    let mid = 0.5 * (lo + hi);
                    if hidden(mid) == hs[k - 1] {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let at = 0.5 * (lo + hi);
                push(start, at, !hs[k - 1], &mut out);
                start = at;
            }
        }
        push(start, b, !hs[n], &mut out);
    }
    // A closed periodic path: the intervals at both ends are one.
    if piece.closed && piece.path.periodic() && out.len() > 1 && out[0].2 == out[out.len() - 1].2 {
        let last = out.pop().unwrap();
        out[0] = (last.0, out[0].1 + (piece.t1 - piece.t0), last.2);
    }
    out
}

/// The point tested for parameter `t`: on the path, and for a silhouette
/// moved off its face to the outside by a few chord tolerances, so a ray
/// grazing the face does not hit it again where the samples cut a chord.
fn test_point(m: &Model, piece: &Piece, t: f64) -> DVec3 {
    let p = piece.path.eval(t) + piece.lift;
    match piece.face {
        Some((si, fi)) => {
            let f = &m.solids[si].faces[fi];
            p + f.normal(f.surface.project(p)) * (4.0 * m.chord)
        }
        None => p,
    }
}

/// The primitive of the piece over `[ta, tb]`.
pub(super) fn prim(m: &Model, piece: &Piece, ta: f64, tb: f64, frame: &ViewFrame) -> Option<Prim> {
    let to = |p: DVec3| frame.to_plane(p);
    let whole = piece.closed && tb - ta >= (piece.t1 - piece.t0) - 1e-9;
    match &piece.path {
        Path::Curve(Curve::Line(_)) => {
            let (a, b) = (to(piece.path.eval(ta)), to(piece.path.eval(tb)));
            (a.distance(b) > 1e-9).then_some(Prim::Line { a, b })
        }
        Path::Curve(Curve::Circle(c)) if c.normal().dot(m.toward).abs() > 1.0 - 1e-9 => {
            let center = to(c.center);
            if whole {
                return Some(Prim::Circle {
                    center,
                    radius: c.radius,
                });
            }
            let ang = |t: f64| {
                let v = to(c.eval(t)) - center;
                v.y.atan2(v.x).rem_euclid(TAU)
            };
            let (a, b) = (ang(ta), ang(tb));
            let (start, end) = if c.normal().dot(m.toward) > 0.0 {
                (a, b)
            } else {
                (b, a)
            };
            Some(Prim::Arc {
                center,
                radius: c.radius,
                start,
                end,
            })
        }
        _ => {
            let period = piece.t1 - piece.t0;
            let mut pts = vec![to(piece.path.eval(ta))];
            // The samples inside the interval (once more round for an
            // interval over the start of a closed path).
            for lap in [0.0, period] {
                for &(t, p) in &piece.samples {
                    let t = t + lap;
                    if t > ta && t < tb {
                        pts.push(to(if lap == 0.0 { p } else { piece.path.eval(t) }));
                    }
                }
                if !piece.path.periodic() {
                    break;
                }
            }
            pts.push(to(piece.path.eval(tb)));
            pts.dedup_by(|a, b| a.distance(*b) < 1e-9);
            if whole && pts.len() > 2 && pts[0].distance(pts[pts.len() - 1]) < 1e-6 {
                pts.pop();
            }
            if pts.len() < 2 {
                return None;
            }
            let extent = pts.iter().map(|p| p.distance(pts[0])).fold(0.0, f64::max);
            if extent <= 1e-9 {
                return None;
            }
            if let Some(line) = straight(&pts, 1e-7 * m.diag.max(1.0)) {
                return Some(line);
            }
            Some(Prim::Polyline {
                points: pts,
                closed: whole,
            })
        }
    }
}

/// The line `pts` lie on within `tol`, from the first to the last of them along
/// it, if they do: a circle or any planar curve seen edge-on, an outline that
/// comes out straight. Drawn, dimensioned and merged as the line it is, not as
/// a polyline.
fn straight(pts: &[DVec2], tol: f64) -> Option<Prim> {
    let p0 = pts[0];
    let far = pts
        .iter()
        .copied()
        .max_by(|a, b| a.distance(p0).total_cmp(&b.distance(p0)))?;
    let u = (far - p0).try_normalize()?;
    if pts.iter().any(|p| (*p - p0).perp_dot(u).abs() > tol) {
        return None;
    }
    let along = |p: &DVec2| (*p - p0).dot(u);
    let lo = pts.iter().map(along).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
    Some(Prim::Line {
        a: p0 + u * lo,
        b: p0 + u * hi,
    })
}

/// All visible (and with `hidden`, hidden) pieces of the model, coincident
/// duplicates merged (see [`super::merge`]).
pub(super) fn run(
    m: &Model,
    pieces: &[Piece],
    frame: &ViewFrame,
    hidden: bool,
) -> Vec<ProjectedEdge> {
    let tol = 1e-6 * m.diag.max(1.0);
    let cuts = crossings(pieces, frame, tol);
    let one = |k: usize| -> Vec<ProjectedEdge> {
        let piece = &pieces[k];
        let first = frame.to_plane(piece.samples[0].1);
        if piece
            .samples
            .iter()
            .all(|(_, p)| frame.to_plane(*p).distance(first) < 1e-9)
        {
            // Seen end-on: a point.
            return Vec::new();
        }
        let mut out = Vec::new();
        for (ta, tb, visible) in intervals(m, piece, &cuts[k]) {
            if !visible && !hidden {
                continue;
            }
            if let Some(prim) = prim(m, piece, ta, tb, frame) {
                out.push(ProjectedEdge {
                    prim,
                    visible,
                    kind: piece.kind,
                    source: piece.source,
                });
            }
        }
        out
    };
    let out = crate::parallel::map(pieces.len(), one);
    super::merge::merge(out.into_iter().flatten().collect(), 1e-5 * m.diag.max(1.0))
}
