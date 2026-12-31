// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same with whole tables. Two tables with other frequencies are put on
//! those of the coarser one where both have some; nothing is made up outside.

use super::{beside, chain, looped, unchain};
use crate::touchstone::Table;
use crate::Matrix;
use faer::c64;

/// Reads `table` between its points: each entry is a straight line once the
/// delay it has over the two points is taken off.
pub fn resampled(table: &Table, at: &[f64]) -> Option<Table> {
    let points = &table.points;
    let (first, last) = (points.first()?.0, points.last()?.0);
    let slack = 1e-9 * last;
    let of = |f: f64| -> Option<(f64, Matrix)> {
        if !(f >= first - slack && f <= last + slack) {
            return None;
        }
        let above = points.partition_point(|p| p.0 < f).min(points.len() - 1);
        let below = above.saturating_sub(1);
        let ((f0, s0), (f1, s1)) = (&points[below], &points[above]);
        let t = match f1 > f0 {
            true => ((f - f0) / (f1 - f0)).clamp(0.0, 1.0),
            false => 1.0,
        };
        let entry = |i: usize, j: usize| {
            let (a, b) = (s0.at(i, j), s1.at(i, j));
            // How far it turned from one to the next, less than half round.
            let turn = match a.norm() > 0.0 && b.norm() > 0.0 {
                true => (b / a).arg(),
                false => 0.0,
            };
            let back = b * c64::from_polar(1.0, -turn);
            (a * (1.0 - t) + back * t) * c64::from_polar(1.0, turn * t)
        };
        Some((f, Matrix::of(s0.size, entry)))
    };
    Some(Table {
        resistance: table.resistance,
        points: at.iter().map(|f| of(*f)).collect::<Option<_>>()?,
    })
}

/// Both on the same frequencies and the reference of the first.
pub fn on_common(a: &Table, b: &Table) -> Option<[Table; 2]> {
    let ends = |t: &Table| Some([t.points.first()?.0, t.points.last()?.0]);
    let ([a0, a1], [b0, b1]) = (ends(a)?, ends(b)?);
    let (low, high) = (a0.max(b0), a1.min(b1));
    let slack = 1e-9 * high;
    let inside = |t: &Table| -> Vec<f64> {
        let all = t.points.iter().map(|p| p.0);
        all.filter(|f| *f >= low - slack && *f <= high + slack)
            .collect()
    };
    let (own, other) = (inside(a), inside(b));
    let at = if own.len() <= other.len() { own } else { other };
    if at.is_empty() {
        return None;
    }
    let mut b = resampled(b, &at)?;
    let n = b.points[0].1.size;
    let (from, to) = (vec![b.resistance; n], vec![a.resistance; n]);
    for p in &mut b.points {
        p.1 = super::referred(&p.1, &from, &to)?;
    }
    b.resistance = a.resistance;
    Some([resampled(a, &at)?, b])
}

fn each(a: &Table, b: &Table, make: impl Fn(&Matrix, &Matrix) -> Option<Matrix>) -> Option<Table> {
    let [a, b] = on_common(a, b)?;
    let points = a.points.iter().zip(&b.points);
    let points = points.map(|(a, b)| Some((a.0, make(&a.1, &b.1)?)));
    Some(Table {
        resistance: a.resistance,
        points: points.collect::<Option<_>>()?,
    })
}

/// Tables of two ports one behind the other.
pub fn chained(a: &Table, b: &Table) -> Option<Table> {
    each(a, b, super::in_a_row)
}

/// Port `k` of `a` joined to port `m` of `b`: the ports of `a` that are left
/// come first.
pub fn joined(a: &Table, k: usize, b: &Table, m: usize) -> Option<Table> {
    let n = a.points.first()?.1.size;
    each(a, b, |a, b| looped(&beside(a, b), k, n + m))
}

/// What is left when the fixtures are gone.
#[derive(Clone, Debug)]
pub struct Taken {
    pub table: Table,
    /// How many times an error of the tables may count, at the worst
    /// frequency. Beyond a thousand the answer is worth little.
    pub worst: f64,
}

/// `whole` without what stands before and behind it, each from its outside to
/// its inside at the left and the other way at the right.
pub fn taken_out(left: &Table, whole: &Table, right: &Table) -> Option<Taken> {
    let mut worst = 1.0f64;
    let mut inverse = |s: &Matrix| -> Option<Matrix> {
        let t = chain(s)?;
        let back = t.inverse()?;
        let size = |m: &Matrix| m.values.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt();
        // Of a matrix of two rows it is 2 at the least.
        worst = kangal_field::larger(worst, 0.5 * size(&t) * size(&back));
        Some(back)
    };
    let [half, _] = on_common(whole, left)?;
    let [all, behind] = on_common(&half, right)?;
    let at: Vec<f64> = all.points.iter().map(|p| p.0).collect();
    let before = resampled(left, &at)?;
    let refer = |r: f64| [r, r];
    let (from, to) = (refer(before.resistance), refer(all.resistance));
    let mut points = Vec::with_capacity(at.len());
    let sides = before.points.iter().zip(&behind.points);
    for ((f, all), (before, behind)) in all.points.iter().zip(sides) {
        let before = inverse(&super::referred(&before.1, &from, &to)?)?;
        let behind = inverse(&behind.1)?;
        points.push((*f, unchain(&before.times(&chain(all)?).times(&behind))?));
    }
    Some(Taken {
        table: Table {
            resistance: all.resistance,
            points,
        },
        worst,
    })
}
