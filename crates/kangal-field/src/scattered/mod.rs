// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values known at loose points, asked for at other places
//! (docs/design/values-by-place.md, "From points"): the nearest one, a mean by
//! distance, straight between points of a plane, or a smooth surface through
//! all of them.
//!
//! Each way is linear in the values: a value anywhere is a sum of those at the
//! points with shares that add up to one, so an even table stays even.

mod dense;
mod flat;
mod smooth;
#[cfg(test)]
mod tests;

pub use dense::own_directions;

use crate::vec3::{norm, sub, V3};
use flat::Triangles;
use smooth::Smooth;
use std::fmt;

/// So many points go into a mean by distance.
const AROUND: usize = 12;
/// Two points nearer than this part of the size are one.
const SAME: f64 = 1e-9;
/// The smooth surface reaches this many spacings of the points.
const REACH: f64 = 10.0;
/// And at most this part of their size.
const MOST_REACH: f64 = 0.5;
/// Its equations are solved whole: more points take minutes.
pub const MOST_SMOOTH: usize = 2000;
/// Triangles between more points than this take too long to find.
pub const MOST_FLAT: usize = 20_000;

/// How values go on between the points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// That of the nearest point: for labels and steps that stay sharp.
    Nearest,
    /// A mean of the points around, the nearer the more: never beyond the
    /// smallest and the largest value.
    #[default]
    Distance,
    /// Straight in triangles between points of one plane; nothing outside
    /// them.
    Linear,
    /// A smooth surface through all points, exact for values that change
    /// evenly. It can go a little beyond the largest value.
    Smooth,
}

/// Why no values can be made of points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScatterFault {
    /// None at all.
    Empty,
    /// The row with this number, from 0, is not a number.
    NotFinite(usize),
    /// These two rows are at one place with different values.
    Twice(usize, usize),
    /// They lie in no plane, or all on one line.
    NotFlat,
    /// More than this way can take.
    TooMany { most: usize, found: usize },
    /// The equations of the smooth surface have no solution.
    Singular,
}

impl fmt::Display for ScatterFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScatterFault::Empty => write!(f, "there are no points"),
            ScatterFault::NotFinite(row) => write!(f, "row {} is not all numbers", row + 1),
            ScatterFault::Twice(a, b) => write!(
                f,
                "rows {} and {} are at one place with different values",
                a + 1,
                b + 1
            ),
            ScatterFault::NotFlat => write!(
                f,
                "straight between points needs points of one plane that are not all on a line: \
                 take the mean by distance or the smooth surface"
            ),
            ScatterFault::TooMany { most, found } => write!(
                f,
                "{found} points are too many for this way, which takes {most}: take the mean by \
                 distance"
            ),
            ScatterFault::Singular => write!(
                f,
                "no smooth surface goes through these points: take the mean by distance"
            ),
        }
    }
}

impl std::error::Error for ScatterFault {}

#[derive(Clone, Debug)]
enum Way {
    Nearest,
    Distance,
    Linear(Triangles),
    Smooth(Smooth),
}

/// Values at points.
#[derive(Clone, Debug)]
pub struct Scattered {
    points: Vec<V3>,
    values: Vec<f64>,
    way: Way,
    /// About how far the points are apart.
    spacing: f64,
}

/// The mean distance of points spread over a box as large as theirs.
fn spacing(points: &[V3], low: V3, high: V3) -> f64 {
    let mut sides = sub(high, low);
    sides.sort_by(f64::total_cmp);
    let [_, b, c] = sides;
    let count = points.len() as f64;
    // Over a face, or along a line.
    if b > 1e-6 * c {
        (b * c / count).sqrt()
    } else {
        c / count
    }
}

/// The corners of the box around `points`.
pub fn bounds(points: &[V3]) -> (V3, V3) {
    let start = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    points.iter().fold(start, |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    })
}

impl Scattered {
    /// The `rows` are x, y, z and the value there. `reach` of the smooth
    /// surface, in place of the proposed one.
    pub fn new(rows: &[[f64; 4]], how: How, reach: Option<f64>) -> Result<Scattered, ScatterFault> {
        if rows.is_empty() {
            return Err(ScatterFault::Empty);
        }
        if let Some(bad) = rows.iter().position(|r| r.iter().any(|v| !v.is_finite())) {
            return Err(ScatterFault::NotFinite(bad));
        }
        let (points, values) = once(rows)?;
        let (low, high) = bounds(&points);
        let size = norm(sub(high, low));
        let spacing = spacing(&points, low, high);
        let too_many = |most: usize| match points.len() > most {
            true => Err(ScatterFault::TooMany {
                most,
                found: points.len(),
            }),
            false => Ok(()),
        };
        let way = match how {
            How::Nearest => Way::Nearest,
            How::Distance => Way::Distance,
            How::Linear => {
                too_many(MOST_FLAT)?;
                Way::Linear(Triangles::new(&points).ok_or(ScatterFault::NotFlat)?)
            }
            How::Smooth => {
                too_many(MOST_SMOOTH)?;
                let usual = (REACH * spacing).min(MOST_REACH * size).max(spacing);
                let reach = reach.filter(|r| *r > 0.0).unwrap_or(usual);
                let made = Smooth::new(&points, &values, reach.max(f64::MIN_POSITIVE));
                Way::Smooth(made.ok_or(ScatterFault::Singular)?)
            }
        };
        Ok(Scattered {
            points,
            values,
            way,
            spacing,
        })
    }

    /// The box around the points.
    pub fn bounds(&self) -> (V3, V3) {
        bounds(&self.points)
    }

    /// About how far a point is from the next.
    pub fn spacing(&self) -> f64 {
        self.spacing
    }

    /// How far `p` is from the nearest point, and the value there.
    pub fn nearest(&self, p: V3) -> (f64, f64) {
        let far = self.points.iter().map(|q| norm(sub(p, *q)));
        let nearest = far.zip(&self.values).min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map_or((f64::INFINITY, 0.0), |(d, v)| (d, *v))
    }

    /// The value at `p`; `None` outside the triangles of the straight way.
    pub fn at(&self, p: V3) -> Option<f64> {
        match &self.way {
            Way::Nearest => Some(self.nearest(p).1),
            Way::Distance => Some(self.by_distance(p)),
            Way::Linear(own) => own.at(p, &self.values),
            Way::Smooth(own) => Some(own.at(p, &self.points)),
        }
    }

    /// Each of the nearest points with the share `((R - d) / (R d))^2`, `R` the
    /// distance of the next one behind them.
    fn by_distance(&self, p: V3) -> f64 {
        let far = self.points.iter().zip(&self.values);
        let mut all: Vec<(f64, f64)> = far.map(|(q, v)| (norm(sub(p, *q)), *v)).collect();
        let last = AROUND.min(all.len() - 1);
        let few = all.len() <= AROUND;
        let (near, next, _) = all.select_nth_unstable_by(last, |a, b| a.0.total_cmp(&b.0));
        // With so few points all of them count, the farthest a little.
        let reach = if few { 1.1 * next.0 } else { next.0 };
        let farthest = few.then_some(*next);
        mean(near.iter().copied().chain(farthest), reach).unwrap_or(next.1)
    }
}

/// The mean of values at distances, none of it from `reach` on; `None`: all of
/// them are as far.
fn mean(near: impl Iterator<Item = (f64, f64)>, reach: f64) -> Option<f64> {
    let (mut sum, mut shares) = (0.0, 0.0);
    let mut on = None;
    for (d, v) in near {
        if d <= SAME * reach {
            on = Some(v);
            continue;
        }
        let share = ((reach - d).max(0.0) / (reach * d)).powi(2);
        sum += share * v;
        shares += share;
    }
    on.or_else(|| (shares > 0.0).then(|| sum / shares))
}

/// The points, one for each place.
fn once(rows: &[[f64; 4]]) -> Result<(Vec<V3>, Vec<f64>), ScatterFault> {
    let place = |r: &[f64; 4]| [r[0], r[1], r[2]];
    let all: Vec<V3> = rows.iter().map(place).collect();
    let (low, high) = bounds(&all);
    let same = SAME * norm(sub(high, low));
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let ahead = |a: &usize, b: &usize| {
        let by = |k: usize| all[*a][k].total_cmp(&all[*b][k]);
        by(0).then(by(1)).then(by(2)).then(a.cmp(b))
    };
    order.sort_by(ahead);
    let mut kept = vec![true; rows.len()];
    for (i, &a) in order.iter().enumerate() {
        let near = order[..i].iter().rev();
        // Of many points on one line across x only the neighbours count.
        for &b in near.take(64) {
            if kept[b] && norm(sub(all[a], all[b])) <= same {
                let (u, v) = (rows[a][3], rows[b][3]);
                if (u - v).abs() > SAME * u.abs().max(v.abs()) {
                    return Err(ScatterFault::Twice(a.min(b), a.max(b)));
                }
                kept[a] = false;
                break;
            }
        }
    }
    let own = || rows.iter().zip(&kept).filter(|r| *r.1).map(|r| r.0);
    Ok((own().map(place).collect(), own().map(|r| r[3]).collect()))
}
