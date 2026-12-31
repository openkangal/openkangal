// SPDX-License-Identifier: AGPL-3.0-or-later
//! The K factor of a bend from the rows around it. The mean of two
//! deductions is no deduction: the tangent bends them in the angle. So the
//! rows are taken as K factors over R/T and the angle, and only between
//! rows: never on beyond the last one.

use super::BendRow;
use serde::{Deserialize, Serialize};

/// Rows of a thickness this near (a part of it) are of this sheet.
const SHEET: f64 = 0.02;
/// Up to this R/T a bend is pressed shut: what counts is its length, and a
/// row of any such radius gives it.
const CLOSED: f64 = 0.05;
/// R/T or angles (radians) that agree so well are one.
const SAME: f64 = 1e-6;

/// What is taken between the rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Between {
    /// Evenly from row to row.
    #[default]
    Evenly,
    /// The nearest row.
    Nearest,
    /// Nothing: only what was measured.
    Refuse,
}

/// Why the rows say nothing of a bend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// None is of a sheet this thick.
    Sheet,
    /// The bend lies beyond the last row.
    Beyond,
    /// The rows around it are not all there, or it is between rows and that
    /// is not wanted.
    Between,
}

/// A K factor and the rows it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub k: f64,
    pub rows: Vec<String>,
}

/// A row as a point over R/T and the angle.
struct Point<'a> {
    x: f64,
    a: f64,
    k: f64,
    id: &'a str,
}

impl Point<'_> {
    fn is_at(&self, x: f64, a: f64) -> bool {
        (self.x - x).abs() < SAME && (self.a - a).abs() < SAME
    }
}

/// The values of one direction, each once, in order.
fn steps(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut all: Vec<f64> = values.collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < SAME);
    all
}

/// The pairs of `all` that hold `v` between them, the narrowest first; a
/// value that is `v` itself is a pair of its own.
fn pairs(all: &[f64], v: f64) -> Vec<[f64; 2]> {
    if let Some(own) = all.iter().find(|o| (*o - v).abs() < SAME) {
        // Beside it: rows may lack at this value what the next ones have.
        let mut out = vec![[*own, *own]];
        out.extend(wide(all, v));
        return out;
    }
    wide(all, v)
}

fn wide(all: &[f64], v: f64) -> Vec<[f64; 2]> {
    let below = all.iter().filter(|o| **o < v - SAME);
    let mut out: Vec<[f64; 2]> = below
        .flat_map(|lo| {
            let above = all.iter().filter(|o| **o > v + SAME);
            above.map(move |hi| [*lo, *hi])
        })
        .collect();
    out.sort_by(|p, q| (p[1] - p[0]).total_cmp(&(q[1] - q[0])));
    out
}

/// How far `v` is from the first to the second of a pair.
fn part(pair: [f64; 2], v: f64) -> f64 {
    match pair[1] - pair[0] {
        d if d < SAME => 0.0,
        d => (v - pair[0]) / d,
    }
}

fn evenly(points: &[Point<'_>], x: f64, a: f64) -> Option<Found> {
    let row = |x: f64, a: f64| points.iter().find(|p| p.is_at(x, a));
    let xs = steps(points.iter().map(|p| p.x));
    for px in pairs(&xs, x) {
        // The angles both sides have.
        let both = points
            .iter()
            .filter(|p| (p.x - px[0]).abs() < SAME && row(px[1], p.a).is_some());
        let angles = steps(both.map(|p| p.a));
        let Some(pa) = pairs(&angles, a).into_iter().next() else {
            continue;
        };
        let (u, v) = (part(px, x), part(pa, a));
        let mut found = Found {
            k: 0.0,
            rows: Vec::new(),
        };
        for (i, wx) in [1.0 - u, u].into_iter().enumerate() {
            for (j, wa) in [1.0 - v, v].into_iter().enumerate() {
                if wx * wa == 0.0 {
                    continue;
                }
                let p = row(px[i], pa[j])?;
                found.k += wx * wa * p.k;
                found.rows.push(p.id.to_owned());
            }
        }
        return Some(found);
    }
    None
}

fn nearest(points: &[Point<'_>], x: f64, a: f64) -> Option<Found> {
    let span = |of: fn(&Point<'_>) -> f64| {
        let all = steps(points.iter().map(of));
        match (all.first(), all.last()) {
            (Some(lo), Some(hi)) if hi - lo > SAME => hi - lo,
            _ => 1.0,
        }
    };
    let (sx, sa) = (span(|p| p.x), span(|p| p.a));
    let far = |p: &Point<'_>| ((p.x - x) / sx).powi(2) + ((p.a - a) / sa).powi(2);
    let best = points.iter().min_by(|p, q| far(p).total_cmp(&far(q)))?;
    Some(Found {
        k: best.k,
        rows: vec![best.id.to_owned()],
    })
}

/// The K factor of a bend of `radius` in a sheet `thickness` thick that turns
/// by `angle` (radians), from `rows`, which are all of its material.
pub fn factor(
    rows: &[BendRow],
    between: Between,
    thickness: f64,
    radius: f64,
    angle: f64,
) -> Result<Found, Missing> {
    let own = rows
        .iter()
        .filter(|r| (r.thickness - thickness).abs() <= SHEET * thickness);
    let points: Vec<Point<'_>> = own
        .filter_map(|r| {
            let (x, k) = (r.radius / r.thickness, r.factor().ok()?);
            // A closed bend stands at 0 with its whole length over a T.
            let (x, k) = if x <= CLOSED { (0.0, k + x) } else { (x, k) };
            Some(Point {
                x,
                a: r.turn(),
                k,
                id: &r.id,
            })
        })
        .collect();
    if points.is_empty() {
        return Err(Missing::Sheet);
    }
    let ratio = radius / thickness;
    let closed = ratio <= CLOSED;
    let x = if closed { 0.0 } else { ratio };
    let within = |of: fn(&Point<'_>) -> f64, v: f64| {
        let lo = points.iter().map(of).fold(f64::INFINITY, f64::min);
        let hi = points.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
        (lo - SAME..=hi + SAME).contains(&v)
    };
    if !(within(|p| p.x, x) && within(|p| p.a, angle)) {
        return Err(Missing::Beyond);
    }
    let found = match between {
        Between::Evenly => evenly(&points, x, angle),
        Between::Nearest => nearest(&points, x, angle),
        Between::Refuse => points.iter().find(|p| p.is_at(x, angle)).map(|p| Found {
            k: p.k,
            rows: vec![p.id.to_owned()],
        }),
    };
    let mut found = found.ok_or(Missing::Between)?;
    if closed {
        found.k = (found.k - ratio).max(0.0);
    }
    Ok(found)
}
