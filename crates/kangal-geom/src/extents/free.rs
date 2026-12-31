// SPDX-License-Identifier: AGPL-3.0-or-later
//! The farthest places inside a B-spline face.
//!
//! Each piece of the surface between knots lies within the hull of its own
//! control points. Only pieces whose hull reaches farther than what is known
//! already are looked at, the farthest hull first, so of a large face a few
//! pieces are; and a face that stays below the reach of its own edges costs
//! one look over its control points.

use super::{holds, OnFace, Search};
use crate::boolean::chart::FaceChart;
use crate::brep::FaceId;
use crate::bspline::BsplineSurface;
use glam::{DVec2, DVec3};

/// A piece of the surface between knots, and how far its hull reaches.
struct Piece {
    lo: DVec2,
    hi: DVec2,
    reach: f64,
}

pub(super) fn searched(s: &mut Search, b: &BsplineSurface, on: &mut OnFace) {
    for k in 0..s.dirs.len() {
        let d = s.dirs[k];
        let heights: Vec<f64> = b.points().iter().map(|p| p.dot(d)).collect();
        let whole = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !s.adds(k, whole) {
            continue;
        }
        let Some(chart) = on.chart(s) else {
            return;
        };
        let mut pieces = pieces(b, &chart, &heights);
        pieces.retain(|p| s.adds(k, p.reach));
        pieces.sort_by(|p, q| q.reach.total_cmp(&p.reach));
        for p in &pieces {
            if !s.adds(k, p.reach) {
                break;
            }
            look(s, k, b, (on.f, &chart), p);
        }
    }
}

/// The pieces of the surface that the face may lie on.
fn pieces(b: &BsplineSurface, chart: &FaceChart, heights: &[f64]) -> Vec<Piece> {
    let spans = |dir: usize| -> Vec<(usize, f64, f64)> {
        let (knots, p) = (b.knots(dir), b.degree()[dir]);
        let (lo, hi) = (chart.lo[dir], chart.hi[dir]);
        (p..b.count()[dir])
            .map(|i| (i, knots[i], knots[i + 1]))
            .filter(|(_, x, y)| x < y)
            .filter(|(_, x, y)| match b.period(dir) {
                None => *x <= hi && *y >= lo,
                Some(t) => x + ((lo - y) / t).ceil() * t <= hi,
            })
            .collect()
    };
    let (us, vs) = (spans(0), spans(1));
    let ([p, q], [_, across]) = (b.degree(), b.count());
    let mut out = Vec::with_capacity(us.len() * vs.len());
    for (i, u0, u1) in &us {
        for (j, v0, v1) in &vs {
            let rows = (i - p..=*i).flat_map(|r| &heights[r * across + j - q..=r * across + j]);
            out.push(Piece {
                lo: DVec2::new(*u0, *v0),
                hi: DVec2::new(*u1, *v1),
                reach: rows.copied().fold(f64::NEG_INFINITY, f64::max),
            });
        }
    }
    out
}

/// Looks for the farthest place of the face on one piece: from each top
/// between points spread over it.
fn look(
    s: &mut Search,
    k: usize,
    b: &BsplineSurface,
    (f, chart): (FaceId, &FaceChart),
    piece: &Piece,
) {
    let d = s.dirs[k];
    let [nu, nv] = b.degree().map(|p| p + 3);
    let share = |i: usize, n: usize| i as f64 / (n - 1) as f64;
    let at = |i: usize, j: usize| {
        piece.lo + (piece.hi - piece.lo) * DVec2::new(share(i, nu), share(j, nv))
    };
    let h: Vec<f64> = (0..nu * nv)
        .map(|n| b.eval(at(n / nv, n % nv)).dot(d))
        .collect();
    // The heights not farther than `by` points from one.
    let near = |i: usize, j: usize, by: usize| -> Vec<f64> {
        let rows = i.saturating_sub(by)..=(i + by).min(nu - 1);
        let across = j.saturating_sub(by)..=(j + by).min(nv - 1);
        rows.flat_map(|r| h[r * nv + across.start()..=r * nv + across.end()].iter())
            .copied()
            .collect()
    };
    let mut tops: Vec<(f64, DVec2)> = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let own = h[i * nv + j];
            if near(i, j, 1).into_iter().any(|x| x > own) {
                continue;
            }
            let lowest = near(i, j, 2).into_iter().fold(own, f64::min);
            tops.push((own + (own - lowest), at(i, j)));
        }
    }
    tops.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (most, from) in tops {
        if !s.adds(k, most) {
            break;
        }
        let (top, height) = climb(b, d, from, piece);
        // The top of the surface, if the face has it; else, where the face
        // ends on the way up, its edge has told how far it goes.
        for (uv, height) in [(top, height), (from, b.eval(from).dot(d))] {
            if s.adds(k, height) && holds(s.solid, f, chart, uv) {
                s.best[k] = height;
                break;
            }
        }
    }
}

/// From `uv` up to a place of the surface that is higher along `d` than all
/// around it, by Newton's steps on the slope. Not farther than a piece's
/// width from `piece`: beyond it other pieces are looked at.
fn climb(b: &BsplineSurface, d: DVec3, mut uv: DVec2, piece: &Piece) -> (DVec2, f64) {
    let size = piece.hi - piece.lo;
    let [u, v] = b.domain();
    let free = b.periodic();
    let limit = |x: f64, k: usize, [a, z]: [f64; 2]| {
        let x = x.clamp(piece.lo[k] - size[k], piece.hi[k] + size[k]);
        match free[k] {
            true => x,
            false => x.clamp(a, z),
        }
    };
    let held = |x: DVec2| DVec2::new(limit(x.x, 0, u), limit(x.y, 1, v));
    let mut height = b.eval(uv).dot(d);
    for _ in 0..60 {
        let Some(step) = step(b, d, uv, &held) else {
            break;
        };
        let mut share = 1.0;
        let mut higher = None;
        for _ in 0..30 {
            let to = held(uv + step * share);
            let there = b.eval(to).dot(d);
            if there > height {
                higher = Some((to, there));
                break;
            }
            share *= 0.5;
        }
        let Some(found) = higher else {
            break;
        };
        (uv, height) = found;
    }
    (uv, height)
}

/// The slope below which a place counts as level: on a radius of a metre
/// the top is 5e-14 mm higher.
const LEVEL: f64 = 1e-8;

/// The step towards the top seen from `uv`: Newton's where the surface bends
/// down on both sides, else one that surely goes up. `None`: it is level.
fn step(b: &BsplineSurface, d: DVec3, uv: DVec2, held: &impl Fn(DVec2) -> DVec2) -> Option<DVec2> {
    let ([su, sv], [suu, suv, svv]) = (b.d1(uv), b.d2(uv));
    // In lengths along the surface, so that both ways weigh the same.
    let per = DVec2::new(su.length(), sv.length());
    let mut slope = DVec2::ZERO;
    for (k, along) in [su, sv].into_iter().enumerate() {
        if per[k] <= 1e-9 {
            continue;
        }
        let mut one = DVec2::ZERO;
        slope[k] = along.dot(d) / per[k];
        // At the end of the surface it goes on no farther.
        one[k] = slope[k].signum() * 1e-6 / per[k];
        if held(uv + one)[k] == uv[k] {
            slope[k] = 0.0;
        }
    }
    if slope.length() <= LEVEL {
        return None;
    }
    let turns = |k: usize| slope[k] != 0.0;
    let bend = |s: DVec3, i: usize, j: usize| match turns(i) && turns(j) {
        true => s.dot(d) / (per[i] * per[j]),
        false => 0.0,
    };
    let (a, m, c) = (bend(suu, 0, 0), bend(suv, 0, 1), bend(svv, 1, 1));
    // The larger bend; made to go down where it does not.
    let most = 0.5 * (a + c) + (0.25 * (a - c) * (a - c) + m * m).sqrt();
    let flat = 1e-6 * (a.abs() + c.abs() + m.abs()) + 1e-12;
    let less = match most < -flat {
        true => 0.0,
        false => most + flat + slope.length() * (a.abs() + c.abs() + m.abs()).max(1e-6),
    };
    let (a, c) = (a - less, c - less);
    let det = a * c - m * m;
    if det.is_nan() || det <= 0.0 {
        return None;
    }
    let way = -DVec2::new(c * slope.x - m * slope.y, a * slope.y - m * slope.x) / det;
    let along = |k: usize| match turns(k) {
        true => way[k] / per[k],
        false => 0.0,
    };
    Some(DVec2::new(along(0), along(1)))
}
