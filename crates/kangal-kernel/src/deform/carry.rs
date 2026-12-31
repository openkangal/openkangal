// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shape carried along by curves: each start curve goes onto its target and
//! space between goes with them (docs/design/ducts-and-edits.md §5). The move
//! is a sum of cubed distances from places of the start curves and a linear
//! part, the smoothest one through all of them; where the curves are only
//! shifted and turned the shape goes along stiffly.

use super::DeformError;
use glam::DVec3;

/// Nearer than this two places are one (mm).
const ONE: f64 = 1e-6;
/// The curves are met within this between the places (mm).
const MET: f64 = 1e-4;
/// Places a curve is begun with, looked at between, and the most in all.
const FIRST: usize = 12;
const LOOKS: usize = 96;
const MOST: usize = 600;

/// A curve and where it goes, both by the share of their length.
pub struct CarryPair<'a> {
    pub from: &'a dyn Fn(f64) -> DVec3,
    pub to: &'a dyn Fn(f64) -> DVec3,
}

/// The move of space.
pub struct Carried<'a> {
    places: Vec<DVec3>,
    weights: Vec<DVec3>,
    middle: DVec3,
    /// The directions the places spread in, with what the move grows by along
    /// each.
    axes: Vec<(DVec3, DVec3)>,
    shift: DVec3,
    /// Beyond this from the curves nothing moves; 0: everywhere.
    reach: f64,
    /// The start curves with places along each, for the distance from them.
    curves: Vec<(&'a dyn Fn(f64) -> DVec3, Vec<DVec3>)>,
}

/// `q³(10 − 15q + 6q²)`: from 0 to 1 with its slope and bend 0 at both ends.
pub fn soft(q: f64) -> f64 {
    let q = q.clamp(0.0, 1.0);
    q * q * q * (10.0 - 15.0 * q + 6.0 * q * q)
}

impl<'a> Carried<'a> {
    /// The move that brings each `from` onto its `to`, fading out within
    /// `reach` of the start curves (0: it does not).
    pub fn new(pairs: &[CarryPair<'a>], reach: f64) -> Result<Carried<'a>, DeformError> {
        if pairs.is_empty() || !(reach >= 0.0 && reach.is_finite()) {
            return Err(DeformError::BadValue);
        }
        let mut places: Vec<(DVec3, DVec3)> = Vec::new();
        for p in pairs {
            for k in 0..=FIRST {
                add(&mut places, p, k as f64 / FIRST as f64)?;
            }
        }
        loop {
            let mut made = Carried::through(&places, reach)?;
            // The worst place of every curve comes in too.
            let mut worst: f64 = 0.0;
            let mut more = Vec::new();
            for p in pairs {
                let off = |k: usize| {
                    let t = (k as f64 + 0.5) / LOOKS as f64;
                    let x = (p.from)(t);
                    ((x + made.whole(x)).distance((p.to)(t)), t)
                };
                let far = (0..LOOKS).map(off).max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((d, t)) = far {
                    worst = worst.max(d);
                    if d > MET {
                        more.push((p, t));
                    }
                }
            }
            if more.is_empty() {
                if reach > 0.0 {
                    made.curves = (pairs.iter())
                        .map(|p| {
                            let at = |k: usize| (p.from)(k as f64 / LOOKS as f64);
                            (p.from, (0..=LOOKS).map(at).collect())
                        })
                        .collect();
                }
                return Ok(made);
            }
            if !worst.is_finite() || places.len() + more.len() > MOST {
                return Err(DeformError::NotFitted { deviation: worst });
            }
            let before = places.len();
            for (p, t) in more {
                add(&mut places, p, t)?;
            }
            if places.len() == before {
                return Err(DeformError::NotFitted { deviation: worst });
            }
        }
    }

    fn through(places: &[(DVec3, DVec3)], reach: f64) -> Result<Carried<'a>, DeformError> {
        let n = places.len();
        let middle = places.iter().map(|x| x.0).sum::<DVec3>() / n as f64;
        let axes = spread(places, middle);
        let size = n + 1 + axes.len();
        let mut rows = vec![vec![0.0; size + 3]; size];
        for (i, (p, q)) in places.iter().enumerate() {
            for (j, (o, _)) in places.iter().enumerate() {
                rows[i][j] = p.distance(*o).powi(3);
            }
            let linear = std::iter::once(1.0).chain(axes.iter().map(|a| a.dot(*p - middle)));
            for (k, v) in linear.enumerate() {
                rows[i][n + k] = v;
                rows[n + k][i] = v;
            }
            let by = *q - *p;
            for d in 0..3 {
                rows[i][size + d] = by[d];
            }
        }
        let x = solved(rows).ok_or(DeformError::BadValue)?;
        Ok(Carried {
            places: places.iter().map(|x| x.0).collect(),
            weights: x[..n].to_vec(),
            middle,
            shift: x[n],
            axes: axes.into_iter().zip(x[n + 1..].iter().copied()).collect(),
            reach,
            curves: Vec::new(),
        })
    }

    /// The move of `x` as if it did not fade.
    fn whole(&self, x: DVec3) -> DVec3 {
        let bent = self.places.iter().zip(&self.weights);
        let bent: DVec3 = bent.map(|(p, w)| *w * p.distance(x).powi(3)).sum();
        let linear: DVec3 = (self.axes.iter())
            .map(|(a, by)| *by * a.dot(x - self.middle))
            .sum();
        bent + self.shift + linear
    }

    /// Where `x` goes.
    pub fn point(&self, x: DVec3) -> DVec3 {
        if self.reach <= 0.0 {
            return x + self.whole(x);
        }
        // Each curve carries what is near it; two add up without a jump.
        let left: f64 = (self.curves.iter())
            .map(|(c, at)| 1.0 - soft(1.0 - distance(*c, at, x) / self.reach))
            .product();
        if left >= 1.0 {
            return x;
        }
        x + self.whole(x) * (1.0 - left)
    }
}

/// How far `x` is from the curve `c`, `at` its places at equal steps.
fn distance(c: &dyn Fn(f64) -> DVec3, at: &[DVec3], x: DVec3) -> f64 {
    let near = |k: &usize| at[*k].distance_squared(x);
    let k = (0..at.len()).min_by(|a, b| near(a).total_cmp(&near(b)));
    let step = 1.0 / (at.len() - 1) as f64;
    let first = k.unwrap_or(0) as f64 * step;
    let (lo, hi) = ((first - step).max(0.0), (first + step).min(1.0));
    let g = |t: f64| c(t).distance_squared(x);
    let h = 1e-2 * step;
    let mut t = first;
    for _ in 0..8 {
        let m = t.clamp(lo + h, hi - h);
        let (a, b, d) = (g(m - h), g(m), g(m + h));
        let (slope, bend) = ((d - a) / (2.0 * h), (a - 2.0 * b + d) / (h * h));
        if !(bend > 0.0) {
            break;
        }
        let to = (m - slope / bend).clamp(lo, hi);
        let done = (to - t).abs() <= 1e-9;
        t = to;
        if done {
            break;
        }
    }
    g(t).min(g(first)).sqrt()
}

fn add(places: &mut Vec<(DVec3, DVec3)>, p: &CarryPair, t: f64) -> Result<(), DeformError> {
    let (x, y) = ((p.from)(t), (p.to)(t));
    if !(x.is_finite() && y.is_finite()) {
        return Err(DeformError::BadValue);
    }
    match places.iter().find(|q| q.0.distance(x) <= ONE) {
        // One place cannot go to two.
        Some(q) if q.1.distance(y) > MET => Err(DeformError::Pairs { at: x }),
        Some(_) => Ok(()),
        None => {
            places.push((x, y));
            Ok(())
        }
    }
}

/// Unit directions square to each other the places spread in.
fn spread(places: &[(DVec3, DVec3)], middle: DVec3) -> Vec<DVec3> {
    let mut left: Vec<DVec3> = places.iter().map(|x| x.0 - middle).collect();
    let size = left.iter().map(|v| v.length()).fold(0.0, f64::max);
    let mut out = Vec::new();
    for _ in 0..3 {
        let far = (left.iter().copied()).max_by(|a, b| a.length().total_cmp(&b.length()));
        let Some(axis) = far.filter(|v| v.length() > 1e-6 * size.max(ONE)) else {
            break;
        };
        let axis = axis.normalize();
        for v in &mut left {
            *v -= axis * v.dot(axis);
        }
        out.push(axis);
    }
    out
}

/// The three right sides solved by elimination with the largest pivot.
fn solved(mut m: Vec<Vec<f64>>) -> Option<Vec<DVec3>> {
    let n = m.len();
    let scale = m.iter().flatten().fold(0.0f64, |a, b| a.max(b.abs()));
    for k in 0..n {
        let best = (k..n).max_by(|&i, &j| m[i][k].abs().total_cmp(&m[j][k].abs()))?;
        if !(m[best][k].abs() > 1e-14 * scale) {
            return None;
        }
        m.swap(k, best);
        let (above, below) = m.split_at_mut(k + 1);
        let pivot = &above[k];
        for row in below {
            let f = row[k] / pivot[k];
            if f != 0.0 {
                for (x, p) in row[k..].iter_mut().zip(&pivot[k..]) {
                    *x -= f * p;
                }
            }
        }
    }
    let mut out = vec![DVec3::ZERO; n];
    for k in (0..n).rev() {
        let mut v = DVec3::new(m[k][n], m[k][n + 1], m[k][n + 2]);
        for j in k + 1..n {
            v -= out[j] * m[k][j];
        }
        out[k] = v / m[k][k];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;
    use std::f64::consts::{FRAC_PI_2, TAU};

    fn ring(radius: f64, z: f64) -> impl Fn(f64) -> DVec3 {
        move |t| {
            let (s, c) = (TAU * t).sin_cos();
            DVec3::new(radius * c, radius * s, z)
        }
    }

    #[test]
    fn curves_only_moved_take_the_shape_along_stiffly() {
        let (a, b) = (ring(20.0, 0.0), ring(10.0, 30.0));
        let turn = DQuat::from_rotation_x(FRAC_PI_2);
        let go = |p: DVec3| turn * p + DVec3::new(5.0, 7.0, -3.0);
        let (a1, b1) = (|t: f64| go(a(t)), |t: f64| go(b(t)));
        let pairs = [
            CarryPair { from: &a, to: &a1 },
            CarryPair { from: &b, to: &b1 },
        ];
        let made = Carried::new(&pairs, 0.0).unwrap();
        for p in [
            DVec3::ZERO,
            DVec3::new(12.0, -4.0, 15.0),
            DVec3::splat(25.0),
        ] {
            assert!(made.point(p).distance(go(p)) < 1e-6, "{p}");
        }
        let same = [
            CarryPair { from: &a, to: &a },
            CarryPair { from: &b, to: &b },
        ];
        let made = Carried::new(&same, 0.0).unwrap();
        assert!(made.point(DVec3::splat(9.0)).distance(DVec3::splat(9.0)) < 1e-9);
    }

    #[test]
    fn the_curves_reach_their_targets_and_far_away_nothing_moves() {
        let (a, b) = (ring(20.0, 0.0), ring(20.0, 40.0));
        let wide = |t: f64| {
            let p = b(t);
            DVec3::new(1.5 * p.x, p.y, p.z)
        };
        let pairs = [
            CarryPair { from: &a, to: &a },
            CarryPair {
                from: &b,
                to: &wide,
            },
        ];
        for reach in [0.0, 15.0] {
            let made = Carried::new(&pairs, reach).unwrap();
            for k in 0..37 {
                let t = f64::from(k) / 37.0;
                assert!(made.point(b(t)).distance(wide(t)) < 1e-3, "{t}");
            }
        }
        let made = Carried::new(&pairs, 15.0).unwrap();
        let far = DVec3::new(60.0, 0.0, 40.0);
        assert_eq!(made.point(far), far);
    }

    #[test]
    fn one_place_cannot_go_to_two() {
        let a = ring(20.0, 0.0);
        let b = ring(20.0, 1.0);
        let pairs = [
            CarryPair { from: &a, to: &a },
            CarryPair { from: &a, to: &b },
        ];
        assert!(matches!(
            Carried::new(&pairs, 0.0),
            Err(DeformError::Pairs { .. })
        ));
    }

    #[test]
    fn the_soft_step() {
        assert_eq!([soft(-1.0), soft(0.5), soft(2.0)], [0.0, 0.5, 1.0]);
        let slope = (soft(0.5 + 1e-5) - soft(0.5 - 1e-5)) / 2e-5;
        assert!((slope - 1.875).abs() < 1e-6);
    }
}
