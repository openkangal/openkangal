// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines and arcs through a chain of points (docs/design/mesh-fit.md,
//! *Section*): as few as the tolerance allows, each beginning where the one
//! before ends.

use super::Chain;
use glam::DVec2;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line([DVec2; 2]),
    /// From one end round `center` to the other, `turn` radians, positive to
    /// the left; a whole circle ends where it begins.
    Arc {
        center: DVec2,
        ends: [DVec2; 2],
        turn: f64,
    },
}

/// An arc longer than this has its ends too near each other to be fitted.
const MOST_TURN: f64 = 1.8 * PI;
/// An arc is taken when it goes this much farther than a line.
const FARTHER: f64 = 1.3;

/// The pieces through `chain`, no point farther from them than `tolerance`.
pub fn outline(chain: &Chain, tolerance: f64) -> Vec<Piece> {
    let mut points = chain.points.clone();
    if points.len() < 2 {
        return Vec::new();
    }
    if chain.closed {
        if let Some(circle) = circle(&points, tolerance) {
            return vec![circle];
        }
        // Begin at a corner: what lies farthest from the middle.
        let middle = points.iter().sum::<DVec2>() / points.len() as f64;
        let far = |p: &DVec2| p.distance_squared(middle);
        let first = (0..points.len())
            .max_by(|a, b| far(&points[*a]).total_cmp(&far(&points[*b])))
            .unwrap_or(0);
        points.rotate_left(first);
        points.push(points[0]);
    }
    let mut breaks = cut(&points, tolerance);
    if chain.closed && breaks.len() > 2 {
        // Again from a place where two pieces meet: the first one may have
        // been the middle of an arc.
        points.pop();
        points.rotate_left(breaks[1]);
        points.push(points[0]);
        breaks = cut(&points, tolerance);
    }
    let piece = |w: &[usize]| best(&points[w[0]..=w[1]], tolerance).map(|b| b.0);
    breaks.windows(2).filter_map(piece).collect()
}

/// Where the pieces through `points` begin and end.
fn cut(points: &[DVec2], tolerance: f64) -> Vec<usize> {
    let mut breaks = vec![0];
    while let Some(&from) = breaks.last().filter(|b| **b + 1 < points.len()) {
        breaks.push(farthest(points, from, tolerance));
    }
    settle(points, &mut breaks, tolerance);
    breaks
}

/// How far one piece from `from` goes.
fn farthest(points: &[DVec2], from: usize, tolerance: f64) -> usize {
    let reach = |fits: &dyn Fn(&[DVec2]) -> bool| {
        let most = points.len() - 1 - from;
        let on = |n: usize| fits(&points[from..=from + n]);
        let mut good = 1;
        let mut step = 1;
        while good + step <= most && on(good + step) {
            good += step;
            step *= 2;
        }
        while step > 0 {
            if good + step <= most && on(good + step) {
                good += step;
            }
            step /= 2;
        }
        good
    };
    let line = reach(&|p| line(p, tolerance).is_some());
    let arc = reach(&|p| line_or_arc(p, tolerance));
    from + if arc as f64 > FARTHER * line as f64 {
        arc
    } else {
        line
    }
}

fn line_or_arc(points: &[DVec2], tolerance: f64) -> bool {
    line(points, tolerance).is_some() || arc(points, tolerance).is_some()
}

/// Moves each break to where the pieces on both sides fit best.
fn settle(points: &[DVec2], breaks: &mut [usize], tolerance: f64) {
    let cost = |a: usize, b: usize| best(&points[a..=b], tolerance).map(|b| b.1);
    for _ in 0..4 {
        let mut moved = false;
        for k in 1..breaks.len().saturating_sub(1) {
            let (before, after) = (breaks[k - 1], breaks[k + 1]);
            let both = |at: usize| Some(cost(before, at)? + cost(at, after)?);
            let mut least = both(breaks[k]).unwrap_or(f64::INFINITY);
            for step in [32usize, 16, 8, 4, 2, 1] {
                loop {
                    let own = breaks[k];
                    let left = own.checked_sub(step).filter(|a| *a > before);
                    let right = Some(own + step).filter(|a| *a < after);
                    let better = [left, right].into_iter().flatten().find_map(|at| {
                        let c = both(at)?;
                        (c < least * (1.0 - 1e-9) - 1e-18).then_some((at, c))
                    });
                    let Some((at, c)) = better else { break };
                    (breaks[k], least) = (at, c);
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// The line through the ends of `points` if it fits, else the arc; with the
/// sum of the squares of what is left.
fn best(points: &[DVec2], tolerance: f64) -> Option<(Piece, f64)> {
    line(points, tolerance).or_else(|| arc(points, tolerance))
}

fn line(points: &[DVec2], tolerance: f64) -> Option<(Piece, f64)> {
    let (a, b) = (points[0], *points.last()?);
    let along = (b - a).try_normalize()?;
    let mut sum = 0.0;
    let long = a.distance(b);
    for p in points {
        let q = *p - a;
        let (off, at) = (along.perp_dot(q), along.dot(q));
        if off.abs() > tolerance || at < -tolerance || at > long + tolerance {
            return None;
        }
        sum += off * off;
    }
    Some((Piece::Line([a, b]), sum))
}

fn arc(points: &[DVec2], tolerance: f64) -> Option<(Piece, f64)> {
    if points.len() < 4 {
        return None;
    }
    let (a, b) = (points[0], *points.last()?);
    let half = 0.5 * (b - a);
    let middle = 0.5 * (a + b);
    let h = half.length();
    let along = half.try_normalize()?;
    let up = along.perp();
    // x^2 + y^2 - 2 s y = h^2 for a circle through both ends.
    let (mut over, mut under) = (0.0, 0.0);
    for p in points {
        let q = *p - middle;
        let y = q.dot(up);
        over += y * (q.length_squared() - h * h);
        under += 2.0 * y * y;
    }
    if under <= 1e-18 {
        return None;
    }
    let center = middle + over / under * up;
    let r = center.distance(a);
    let mut sum = 0.0;
    let mut turn = 0.0;
    let mut before = a - center;
    let (mut most, mut least) = (0.0f64, 0.0f64);
    for p in points {
        let q = *p - center;
        let off = q.length() - r;
        if off.abs() > tolerance {
            return None;
        }
        sum += off * off;
        turn += before.perp_dot(q).atan2(before.dot(q));
        (most, least) = (most.max(turn), least.min(turn));
        before = q;
    }
    // It must run one way, but for the noise at its ends.
    let slack = tolerance / r;
    let one_way = if turn > 0.0 {
        least > -slack && most < turn + slack
    } else {
        most < slack && least > turn - slack
    };
    (one_way && turn.abs() > 1e-9 && turn.abs() < MOST_TURN).then_some((
        Piece::Arc {
            center,
            ends: [a, b],
            turn,
        },
        sum,
    ))
}

/// The whole circle through a closed chain.
fn circle(points: &[DVec2], tolerance: f64) -> Option<Piece> {
    if points.len() < 6 {
        return None;
    }
    let n = points.len() as f64;
    let middle = points.iter().sum::<DVec2>() / n;
    // Least squares of x^2 + y^2 = 2 c p + k about the middle.
    let (mut xx, mut xy, mut yy, mut xr, mut yr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let q = *p - middle;
        let r = q.length_squared();
        xx += q.x * q.x;
        xy += q.x * q.y;
        yy += q.y * q.y;
        xr += q.x * r;
        yr += q.y * r;
    }
    let det = xx * yy - xy * xy;
    if det <= 1e-12 * xx * yy {
        return None;
    }
    let center = middle + 0.5 * DVec2::new(xr * yy - yr * xy, yr * xx - xr * xy) / det;
    let r = points.iter().map(|p| p.distance(center)).sum::<f64>() / n;
    let mut turn = 0.0;
    for k in 0..points.len() {
        let (p, q) = (points[k] - center, points[(k + 1) % points.len()] - center);
        if (p.length() - r).abs() > tolerance {
            return None;
        }
        turn += p.perp_dot(q).atan2(p.dot(q));
    }
    let start = center + r * (points[0] - center).normalize_or_zero();
    (turn.abs() > 6.0).then_some(Piece::Arc {
        center,
        ends: [start, start],
        turn: TAU.copysign(turn),
    })
}
