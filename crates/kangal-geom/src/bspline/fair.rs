// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cubic curve evened out within a bound (docs/design/curve-smooth.md).
//!
//! The bend of a cubic B-spline changes its rate at a knot in a jump, the jump
//! of the third derivative; a curve through measured or traced points has large
//! ones of changing sign, which is what makes its comb shiver. Taking a knot
//! out and putting it back moves one control point so that the jump there goes
//! (Farin, Rein, Sapidis and Worsey, "Fairing cubic B-spline curves", 1987).
//! Here a point moves to where the squares of all jumps it has a hand in come
//! to the least, no farther from its first place than the bound: their sum
//! falls with every step. The curve lies in the hull of its control points, so
//! it leaves the old one nowhere by more than the farthest of them moved.
//!
//! The jumps of a ring also fall when all of it shrinks. That makes no bend
//! more even, so a ring that shrank as a whole is set back to its size.

use super::shape::{EndPin, ShapeError};
use super::BsplineCurve;
use glam::DVec3;

/// A step that takes less than this part of the first sum ends the work.
const LEAST_GAIN: f64 = 1e-7;
/// Steps for each control point at the most.
const ROUNDS: usize = 400;

/// A curve evened out.
#[derive(Clone, Debug)]
pub struct Evened {
    pub curve: BsplineCurve,
    /// The most it is off the old one at the same parameter: the way of the
    /// control point moved farthest.
    pub departure: f64,
    /// The root of the sum of the squared jumps of the third derivative,
    /// before and after.
    pub jumps: [f64; 2],
}

/// The cubic `curve` with the jumps of its third derivative made small, its
/// control points moved by `bound` at the most. An open curve keeps at its
/// ends what `keep` says; a periodic one has none. Refused: another degree, a
/// rational curve, a knot inside that comes twice.
pub fn even_out(curve: &BsplineCurve, bound: f64, keep: [EndPin; 2]) -> Result<Evened, ShapeError> {
    let mut work = Work::new(curve, bound, keep)?;
    let before = work.sum();
    let mut steps = ROUNDS * work.at.len();
    while steps > 0 && work.step(LEAST_GAIN * before) {
        steps -= 1;
    }
    if curve.is_periodic() {
        work.set_to_size(before);
    }
    if work.sum() >= (1.0 - LEAST_GAIN) * before {
        // Points went to and fro for nothing: a ring that is even already stays where it is.
        work = Work::new(curve, bound, keep)?;
    }
    Ok(Evened {
        curve: work.curve(curve)?,
        departure: work.departure(),
        jumps: [before.sqrt(), work.sum().sqrt()],
    })
}

/// The control points while they move.
struct Work {
    bound: f64,
    /// Where they were and where they are, a periodic curve's once each.
    home: Vec<DVec3>,
    at: Vec<DVec3>,
    held: Vec<bool>,
    /// The points each jump is made of, with their shares.
    rows: Vec<Vec<(usize, f64)>>,
    /// The jumps each point has a hand in, with its shares.
    of: Vec<Vec<(usize, f64)>>,
    jumps: Vec<DVec3>,
    /// What a step of each point would take off the sum, and where it leads.
    next: Vec<(f64, DVec3)>,
}

impl Work {
    fn new(curve: &BsplineCurve, bound: f64, keep: [EndPin; 2]) -> Result<Work, ShapeError> {
        if !bound.is_finite() {
            return Err(ShapeError::NotFinite);
        }
        if bound < 0.0 {
            return Err(ShapeError::BadTolerance);
        }
        if curve.is_rational() {
            return Err(ShapeError::Rational);
        }
        if curve.degree() != 3 {
            return Err(ShapeError::BadDegree {
                degree: curve.degree(),
            });
        }
        let (knots, n) = (curve.knots(), curve.points().len());
        // A periodic curve repeats its first three points at the end.
        let around = curve.period().map(|p| ((n - 3) as isize, p));
        let count = around.map_or(n, |(m, _)| m as usize);
        let knot = |i: isize| match around {
            Some((m, period)) => {
                let turn = (i - 3).div_euclid(m);
                knots[((i - 3).rem_euclid(m) + 3) as usize] + period * turn as f64
            }
            None => knots[i as usize],
        };
        let places = match around {
            Some((m, _)) => 4..m + 4,
            None => 4..n as isize,
        };
        let mut rows: Vec<Vec<(usize, f64)>> = Vec::new();
        for k in places {
            let u = knot(k);
            if !(knot(k - 1) < u && u < knot(k + 1)) {
                return Err(ShapeError::Degenerate);
            }
            let mut row: Vec<(usize, f64)> = Vec::new();
            for i in k - 4..=k {
                let others = (i..=i + 4).filter(|j| *j != k).map(|j| u - knot(j));
                let share = 6.0 * (knot(i + 4) - knot(i)) / others.product::<f64>();
                let point = i.rem_euclid(count as isize) as usize;
                match row.iter_mut().find(|r| r.0 == point) {
                    Some(r) => r.1 += share,
                    None => row.push((point, share)),
                }
            }
            rows.push(row);
        }
        let home = curve.points()[..count].to_vec();
        let mut held = vec![false; count];
        if around.is_none() {
            held.iter_mut()
                .take(keep[0].fixed())
                .for_each(|h| *h = true);
            (held.iter_mut().rev().take(keep[1].fixed())).for_each(|h| *h = true);
        }
        let mut of = vec![Vec::new(); count];
        for (r, row) in rows.iter().enumerate() {
            for &(point, share) in row {
                of[point].push((r, share));
            }
        }
        let sum = |row: &Vec<(usize, f64)>| -> DVec3 {
            row.iter().map(|&(p, share)| home[p] * share).sum()
        };
        let mut work = Work {
            bound,
            jumps: rows.iter().map(sum).collect(),
            at: home.clone(),
            home,
            held,
            rows,
            of,
            next: vec![(0.0, DVec3::ZERO); count],
        };
        for point in 0..count {
            work.next[point] = work.look(point);
        }
        Ok(work)
    }

    /// The sum of the squared jumps.
    fn sum(&self) -> f64 {
        self.jumps.iter().map(|j| j.length_squared()).sum()
    }

    fn departure(&self) -> f64 {
        let ways = self.at.iter().zip(&self.home).map(|(a, h)| a.distance(*h));
        ways.fold(0.0, f64::max)
    }

    /// The best place of a point with the others where they are, and what it
    /// takes off the sum. The sum grows alike in all directions from its
    /// lowest place, so the best one inside the bound is the nearest to that.
    fn look(&self, point: usize) -> (f64, DVec3) {
        let here = self.at[point];
        let square: f64 = self.of[point].iter().map(|(_, a)| a * a).sum();
        if self.held[point] || !(square > 0.0) {
            return (0.0, here);
        }
        let pull: DVec3 = (self.of[point].iter())
            .map(|&(r, a)| self.jumps[r] * a)
            .sum();
        let lowest = here - pull / square;
        let to = self.home[point] + (lowest - self.home[point]).clamp_length_max(self.bound);
        let gain = square * (here.distance_squared(lowest) - to.distance_squared(lowest));
        (gain, to)
    }

    /// Moves the point that gains the most. `false`: none gains more than
    /// `least`.
    fn step(&mut self, least: f64) -> bool {
        let best = (0..self.at.len()).max_by(|&a, &b| self.next[a].0.total_cmp(&self.next[b].0));
        let Some(point) = best.filter(|&p| self.next[p].0 > least) else {
            return false;
        };
        let to = self.next[point].1;
        let by = to - self.at[point];
        self.at[point] = to;
        let mut beside = Vec::new();
        for &(r, share) in &self.of[point] {
            self.jumps[r] += by * share;
            beside.extend(self.rows[r].iter().map(|x| x.0));
        }
        beside.sort_unstable();
        beside.dedup();
        for p in beside {
            self.next[p] = self.look(p);
        }
        true
    }

    /// Made larger about its middle until it is as large as it was, as far as
    /// the bound and the first sum let it; all jumps grow by the same factor.
    fn set_to_size(&mut self, first: f64) {
        let mean = |p: &[DVec3]| p.iter().copied().sum::<DVec3>() / p.len() as f64;
        let (was, is) = (mean(&self.home), mean(&self.at));
        let mut both = [0.0; 2];
        for (h, a) in self.home.iter().zip(&self.at) {
            both[0] += (*h - was).dot(*a - is);
            both[1] += (*a - is).length_squared();
        }
        let most = both[0] / both[1] - 1.0;
        if !(most > 0.0 && most.is_finite()) {
            return;
        }
        let at = |grow: f64| -> Vec<DVec3> {
            let larger = |a: &DVec3| *a + (*a - is) * grow;
            self.at.iter().map(larger).collect()
        };
        let holds = |grow: f64| {
            let mut ways = at(grow).into_iter().zip(&self.home);
            ways.all(|(a, h)| a.distance(*h) <= self.bound * (1.0 + 1e-12))
                && self.sum() * (1.0 + grow).powi(2) <= first
        };
        let (mut lo, mut hi) = (0.0, most);
        if holds(hi) {
            lo = hi;
        }
        for _ in 0..40 {
            let middle = 0.5 * (lo + hi);
            if holds(middle) {
                lo = middle;
            } else {
                hi = middle;
            }
        }
        self.at = at(lo);
        self.jumps.iter_mut().for_each(|j| *j *= 1.0 + lo);
    }

    /// The curve on the points as they are.
    fn curve(&self, like: &BsplineCurve) -> Result<BsplineCurve, ShapeError> {
        let count = self.at.len();
        let points = (0..like.points().len()).map(|i| self.at[i % count]);
        let (knots, points) = (like.knots().to_vec(), points.collect());
        Ok(match like.is_periodic() {
            true => BsplineCurve::new_periodic(3, knots, points, None)?,
            false => BsplineCurve::new(3, knots, points, None)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{curve_derivatives, Interpolation};
    use super::*;
    use std::f64::consts::TAU;

    /// Points of a circle of radius 50, off it to both sides by turns.
    fn shaken(closed: bool) -> BsplineCurve {
        let n = 40;
        let point = |k: usize| {
            let off = [0.02, -0.02, 0.011, -0.017, 0.005][k % 5];
            let (y, x) = (TAU * k as f64 / n as f64).sin_cos();
            DVec3::new(x, y, 0.0) * (50.0 + off)
        };
        let count = if closed { n } else { n / 2 };
        let points: Vec<DVec3> = (0..count).map(point).collect();
        let options = Interpolation {
            closed,
            ..Default::default()
        };
        BsplineCurve::interpolate(&points, &options).unwrap()
    }

    /// The largest and the smallest curvature over the middle of it.
    fn spread(c: &BsplineCurve) -> f64 {
        let [a, b] = c.domain();
        let bends = (20..=180).map(|k| c.curvature(a + (b - a) * k as f64 / 200.0));
        let (lo, hi) = bends.fold((f64::MAX, 0.0), |(lo, hi), k| (k.min(lo), k.max(hi)));
        hi - lo
    }

    /// The jumps are those of the curve itself, read on both sides of a knot.
    #[test]
    fn the_jumps_are_those_of_the_third_derivative() {
        let c = shaken(false);
        let work = Work::new(&c, 0.1, [EndPin::Position; 2]).unwrap();
        let [a, b] = c.domain();
        for (row, k) in (4..c.points().len()).enumerate() {
            let (u, off) = (c.knots()[k], 1e-7 * (b - a));
            let third = |t: f64| curve_derivatives(&c, t, 3)[3];
            let jump = third(u + off) - third(u - off);
            let error = jump.distance(work.jumps[row]);
            assert!(error < 1e-9 + 1e-6 * jump.length(), "{k}: {error}");
        }
    }

    #[test]
    fn the_jumps_fall_with_every_step_and_the_bound_holds() {
        for closed in [false, true] {
            let c = shaken(closed);
            let mut work = Work::new(&c, 0.01, [EndPin::Position; 2]).unwrap();
            let (first, mut before) = (work.sum(), work.sum());
            let mut steps = 0;
            while steps < 500 && work.step(1e-9 * first) {
                let now = work.sum();
                assert!(now < before + 1e-12 * first, "step {steps}");
                assert!(work.departure() <= 0.01 * (1.0 + 1e-9));
                (before, steps) = (now, steps + 1);
            }
            assert!(steps > 10 && before < 0.9 * first);
        }
    }

    #[test]
    fn a_shaken_circle_gets_an_even_bend() {
        for closed in [false, true] {
            let c = shaken(closed);
            let made = even_out(&c, 0.1, [EndPin::Tangent; 2]).unwrap();
            let (was, is) = (spread(&c), spread(&made.curve));
            assert!(is < 0.4 * was, "{was} {is}");
            assert!(made.jumps[1] < 0.3 * made.jumps[0]);
            let [a, b] = c.domain();
            for k in 0..=400 {
                let t = a + (b - a) * k as f64 / 400.0;
                let off = c.eval(t).distance(made.curve.eval(t));
                assert!(off <= made.departure + 1e-12 && made.departure <= 0.1 + 1e-12);
            }
            assert_eq!(made.curve.is_periodic(), closed);
        }
    }

    /// An end keeps its point, its direction and its bend as asked, and one
    /// cubic stays what it is.
    #[test]
    fn ends_stay_and_a_plain_cubic_is_left_alone() {
        let c = shaken(false);
        for (pin, kept) in [
            (EndPin::Position, 1),
            (EndPin::Tangent, 2),
            (EndPin::Curvature, 3),
        ] {
            let made = even_out(&c, 0.1, [pin; 2]).unwrap();
            for t in c.domain() {
                let read = |c: &BsplineCurve| curve_derivatives(c, t, 2);
                let (was, is) = (read(&c), read(&made.curve));
                assert!((0..kept).all(|d| was[d].distance(is[d]) < 1e-12));
            }
        }
        let points = [(0.0, 0.0), (10.0, 12.0), (20.0, -9.0), (30.0, 4.0)];
        let points = points.map(|(x, y)| DVec3::new(x, y, 0.0)).to_vec();
        let plain = BsplineCurve::bezier(points, None).unwrap();
        let cut = plain.refine_knots(&[0.2, 0.45, 0.5, 0.8]).unwrap();
        let made = even_out(&cut, 0.1, [EndPin::Position; 2]).unwrap();
        assert!(made.departure < 1e-9, "{}", made.departure);
    }

    #[test]
    fn what_it_does_not_take_is_refused() {
        let line = [DVec3::ZERO, DVec3::X].to_vec();
        let line = BsplineCurve::bezier(line, None).unwrap();
        let made = even_out(&line, 0.1, [EndPin::Position; 2]);
        assert_eq!(made.err(), Some(ShapeError::BadDegree { degree: 1 }));
        let double = shaken(false).insert_knot(0.5, 2).unwrap();
        let made = even_out(&double, 0.1, [EndPin::Position; 2]);
        assert_eq!(made.err(), Some(ShapeError::Degenerate));
    }

    /// Twelve points on a line, the sixth lifted by 0.3: the jumps are 0.3 times
    /// (1, -4, 6, -4, 1), and the least within a bound was found by another way.
    #[test]
    fn a_lifted_point_goes_back_as_far_as_it_may() {
        let mut knots = vec![0.0; 4];
        knots.extend((1..9).map(f64::from));
        knots.extend([9.0; 4]);
        let points: Vec<DVec3> = (0..12)
            .map(|i| {
                let x = 10.0 * (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0;
                DVec3::new(x, if i == 5 { 0.3 } else { 0.0 }, 0.0)
            })
            .collect();
        let c = BsplineCurve::new(3, knots, points, None).unwrap();
        assert!((c.eval(4.0).y - 0.2).abs() < 1e-12);
        let made = even_out(&c, 0.5, [EndPin::Curvature; 2]).unwrap();
        assert!((made.jumps[0] - 0.3 * 70.0_f64.sqrt()).abs() < 1e-9);
        assert!(made.jumps[1] < 1e-9, "{:?}", made.jumps);
        assert!((made.departure - 0.3).abs() < 1e-9);
        let made = even_out(&c, 0.1, [EndPin::Curvature; 2]).unwrap();
        let least = 0.493289;
        assert!((least - 1e-6..least + 1e-4).contains(&made.jumps[1]));
        assert!(made.departure <= 0.1 + 1e-12);
        let heights = [0.011752, 0.1, 0.2, 0.1, -0.010868, -0.027661];
        for (p, y) in made.curve.points()[3..9].iter().zip(heights) {
            assert!((p.y - y).abs() < 1e-3, "{p} for {y}");
        }
    }

    /// A closed cubic on `n` points 60 off the middle, by turns `off` out and in.
    fn ring(n: usize, off: f64) -> BsplineCurve {
        let point = |i: usize| {
            let k = i % n;
            let r = 60.0 + if k % 2 == 0 { off } else { -off };
            let (y, x) = (TAU * k as f64 / n as f64).sin_cos();
            DVec3::new(x, y, 0.0) * r
        };
        let knots = (0..n + 7).map(|k| k as f64 - 3.0).collect();
        let points = (0..n + 3).map(point).collect();
        BsplineCurve::new_periodic(3, knots, points, None).unwrap()
    }

    /// The even ring has the jumps 60 sqrt(24) (2 - 2 cos 15°)². With room left
    /// it stays as large as it is, though a smaller one would have less.
    #[test]
    fn a_shaken_ring_gets_even_and_does_not_shrink() {
        let c = ring(24, 0.04);
        for (bound, jumps, radius) in [(0.02, 2.039087, 60.02), (0.04, 1.36511, 60.0)] {
            let made = even_out(&c, bound, [EndPin::Position; 2]).unwrap();
            assert!((made.jumps[0] - 3.322789).abs() < 1e-5);
            assert!((made.jumps[1] - jumps).abs() < 1e-4, "{:?}", made.jumps);
            let r = made.curve.points()[0].length();
            assert!((r - radius).abs() < 1e-3, "{r}");
        }
        let made = even_out(&c, 0.1, [EndPin::Position; 2]).unwrap();
        assert!(
            (1.36374..1.3655).contains(&made.jumps[1]),
            "{:?}",
            made.jumps
        );
        // The jumps hardly see long waves (three round the ring count 0.12 where the shake
        // counts 256), so points may stay off by a part of the bound. The size stays, and the
        // bend, 1.350e-3 from the least to the largest before, is even to 3.06e-4.
        let n = 24;
        let radii = made.curve.points()[..n].iter().map(|p| p.length());
        let mean = radii.sum::<f64>() / n as f64;
        assert!((mean - 60.0).abs() < 1e-4, "{mean}");
        let (was, is) = (spread(&c), spread(&made.curve));
        assert!(is < 0.25 * was, "{was} {is}");
        // Of eight points the ring would give way by the whole bound.
        let few = ring(8, 0.0);
        let made = even_out(&few, 0.1, [EndPin::Position; 2]).unwrap();
        assert_eq!(made.departure, 0.0);
        assert!(made.jumps[1] <= made.jumps[0] * (1.0 + 1e-12));
    }
}
