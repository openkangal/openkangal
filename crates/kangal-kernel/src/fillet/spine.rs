// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path of the rolling ball's centre where the planes square to the
//! edge fold over (docs/design/fillet-general.md §9).
//!
//! A section is found in the plane square to the edge at a chain point. On
//! the inner side of a tight bend of the edge those planes meet: past the
//! edge's centre of curvature the ball's centre runs backwards while the
//! chain point goes on, although the ball itself still fits between the
//! faces. There the centre's own path is followed instead, and the chain
//! parameter runs along it by length.

use super::general::{centre, roll, Ctx, Kind};
use glam::DVec3;

/// Places of an edge where the bend of the planes is looked at.
const LOOKS: usize = 1024;
/// How fast the centre may at least go on, as a share of the chain point's
/// speed, before its own path is followed.
const SLOWEST: f64 = 0.2;
/// The largest turn of the path in one step (cosine).
const TURN: f64 = 0.98;

/// The centre's path along one edge of the chain.
pub(super) struct Spine {
    points: Vec<DVec3>,
    /// The share of the edge nearest to each point.
    shares: Vec<f64>,
    /// The length of the path up to each point.
    along: Vec<f64>,
}

impl Spine {
    fn new(points: Vec<DVec3>, shares: Vec<f64>) -> Spine {
        let mut along = vec![0.0];
        for w in points.windows(2) {
            along.push(along[along.len() - 1] + w[0].distance(w[1]));
        }
        Spine {
            points,
            shares,
            along,
        }
    }

    /// The point at share `f` of the path's length, the way it runs, and the
    /// share of the edge beside it.
    pub fn at(&self, f: f64) -> (DVec3, DVec3, f64) {
        let n = self.points.len();
        let x = f.clamp(0.0, 1.0) * self.along[n - 1];
        let i = self.along.partition_point(|&a| a <= x).clamp(1, n - 1) - 1;
        let (a, b) = (self.points[i], self.points[i + 1]);
        let t = (x - self.along[i]) / (self.along[i + 1] - self.along[i]);
        let share = self.shares[i] + t * (self.shares[i + 1] - self.shares[i]);
        (a.lerp(b, t), (b - a).normalize(), share)
    }
}

/// The paths of the edges of `ctx`'s chain whose sections would fold over;
/// `None` for the other edges. An error: the ball does not get along one of
/// them.
pub(super) fn spines(ctx: &Ctx) -> Result<Vec<Option<Spine>>, ()> {
    let Kind::Fillet(r) = ctx.kind() else {
        return Ok(Vec::new());
    };
    (0..ctx.edges())
        .map(|i| match folds(ctx, i, r) {
            true => follow(ctx, i, r).map(Some).ok_or(()),
            false => Ok(None),
        })
        .collect()
}

/// Whether the centre stops or turns back somewhere along edge `i`: with
/// `q` the chain point, `t` its direction and `σ` its length, the centre
/// `c` goes on at the rate `1 − (c − q)·dt/dσ`.
fn folds(ctx: &Ctx, i: usize, r: f64) -> bool {
    let at: Vec<_> = (0..=LOOKS)
        .map(|j| ctx.at_edge(i, j as f64 / LOOKS as f64))
        .collect();
    (0..LOOKS).any(|j| {
        let ((qa, ta), (qb, tb)) = (at[j], at[j + 1]);
        let step = qa.distance(qb);
        if step <= 1e-9 {
            return false;
        }
        let bend = (tb - ta) / step;
        // Faces that meet sharply put the centre far from the edge.
        if bend.length() * 6.0 * r < 1.0 - SLOWEST {
            return false;
        }
        let s = i as f64 + (j as f64 + 0.5) / LOOKS as f64;
        ctx.section(s).is_some_and(|sec| {
            let c = centre(&sec, ctx.radius(s, r));
            1.0 - (c - sec.q).dot(bend) < SLOWEST
        })
    })
}

/// Follows the centre along edge `i`, from its place at the edge's start to
/// the one at its end.
fn follow(ctx: &Ctx, i: usize, r: f64) -> Option<Spine> {
    let place = |f: f64| -> Option<(DVec3, DVec3)> {
        let (q, t) = ctx.at_edge(i, f);
        let sec = ctx.section_square(i as f64 + f, q, t)?;
        Some((centre(&sec, r), t))
    };
    let ((start, t0), (end, _)) = (place(0.0)?, place(1.0 - 1e-12)?);
    let feet = |s: f64| {
        (
            move |p: DVec3| ctx.foot(0, s, p),
            move |p: DVec3| ctx.foot(1, s, p),
        )
    };
    let length: f64 = (0..LOOKS)
        .map(|j| {
            let q = |j: usize| ctx.at_edge(i, j as f64 / LOOKS as f64).0;
            q(j).distance(q(j + 1))
        })
        .sum();
    let longest = (r / 8.0).min(length / 32.0);
    let way = |c: DVec3, s: f64, before: DVec3| -> Option<DVec3> {
        let (_, na) = ctx.foot(0, s, c);
        let (_, nb) = ctx.foot(1, s, c);
        let d = na.cross(nb).normalize_or_zero();
        (d != DVec3::ZERO).then(|| if d.dot(before) < 0.0 { -d } else { d })
    };
    let mut points = vec![start];
    let mut shares = vec![0.0];
    let mut c = start;
    let mut d = way(c, i as f64, t0)?;
    let mut h = longest;
    // The path is no longer than a few times the edge.
    while points.len() < 100_000 {
        let share = ctx.share(i, c);
        let left = end - c;
        if points.len() > 4 && share > 0.5 && left.length() <= 1.5 * h && left.dot(d) > 0.0 {
            // A last crumb is not a step of its own.
            if left.length() < 0.1 * h {
                points.pop();
                shares.pop();
            }
            points.push(end);
            shares.push(1.0);
            return Some(Spine::new(points, shares));
        }
        let s = i as f64 + share.clamp(0.0, 1.0 - 1e-9);
        let (fa, fb) = feet(s);
        let on = c + d * h;
        let next = roll(&fa, &fb, on, on, d, r, ctx.sign())
            .and_then(|(p, _, _)| Some((p, way(p, s, d)?)))
            .filter(|&(p, e)| e.dot(d) >= TURN && (p - c).dot(d) > 0.0);
        match next {
            Some((p, e)) => {
                points.push(p);
                shares.push(ctx.share(i, p).max(shares[shares.len() - 1]));
                (c, d) = (p, e);
                h = (h * 1.5).min(longest);
            }
            None => {
                h *= 0.5;
                if h < longest * 1e-3 {
                    return None;
                }
            }
        }
    }
    None
}
