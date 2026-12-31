// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve Smooth, evening out the whole curve (docs/design/curve-smooth.md): a
//! run of curves as one cubic whose bend changes as evenly as the deviation
//! lets it.
//!
//! Corners and jumps of curvature go first ([`smooth`]), with a part of the
//! deviation. What is left is made one cubic B-spline, taken as it is where the
//! run is one already and fitted by its length otherwise, and that one is
//! evened out ([`even_out`]) with the rest.

use super::smooth::{runs_on, smooth, stretches, SmoothError, SmoothOptions, Smoothed, Stretch};
use crate::bspline::{even_out, BsplineCurve, EndPin};
use crate::curve::Curve;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;
use std::sync::Arc;

/// The part of the deviation for the corners, and that of what is left for the
/// fit.
const FOR_CORNERS: f64 = 0.5;
const FOR_FIT: f64 = 0.1;
/// The fewest and the most points of the fit.
const POINTS: [usize; 2] = [32, 1024];
/// Places along each stretch at which its length is known.
const LENGTHS: usize = 256;
/// The speed of a curve taken as it is changes no more than so many times: the
/// jumps are measured along its parameter.
const SPEEDS: f64 = 4.0;
/// A place counts where the curve moves by more than this part of the
/// deviation.
const MOVED: f64 = 1e-3;

/// `pieces`, each starting where the one before ends, as one curve with an even
/// bend, within `deviation`. An open run keeps `keep` at both ends. The places
/// told are those off which the curve moved the farthest, one between every two
/// where it stayed; none when it is even already.
pub fn even(pieces: &[Piece], deviation: f64, keep: EndPin) -> Result<Smoothed, SmoothError> {
    // Nothing bends more evenly than these do.
    if let [(Curve::Line(_) | Curve::Circle(_) | Curve::Ellipse(_), _)] = pieces {
        return Ok(Smoothed {
            pieces: pieces.to_vec(),
            places: Vec::new(),
        });
    }
    let options = SmoothOptions {
        deviation: FOR_CORNERS * deviation,
        curvature: true,
        sharpest: None,
    };
    let cut = smooth(pieces, &options)?;
    let used = cut.places.iter().map(|p| p.1).fold(0.0, f64::max);
    let run = stretches(&cut.pieces);
    let closed = is_closed(&run);
    let left = deviation - used;
    let (base, off) = match taken(&cut.pieces, closed) {
        Some(curve) => (curve, 0.0),
        None => fitted(&run, closed, FOR_FIT * left).ok_or(SmoothError::Fine)?,
    };
    let made = even_out(&base, left - off, [keep; 2]).map_err(|_| SmoothError::Fine)?;
    let moved = made.departure > tol::LINEAR;
    let mut places = cut.places;
    if moved {
        let before = used + off;
        let there = tops(&base, &made.curve, MOVED * deviation);
        places.extend(there.into_iter().map(|(p, by)| (p, before + by)));
    }
    let range = made.curve.domain();
    Ok(Smoothed {
        pieces: match places.is_empty() {
            true => pieces.to_vec(),
            false => vec![(Curve::Bspline(Arc::new(made.curve)), range)],
        },
        places,
    })
}

/// Does the run end where it starts, and run on there?
fn is_closed(run: &[Stretch]) -> bool {
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return false;
    };
    let (a, b) = (last.end(true), first.end(false));
    let long = Lengths::of(first).long().min(Lengths::of(last).long());
    let near = 1e-6 * a.p.length().max(1.0);
    long > near && a.p.distance(b.p) <= near && runs_on(&a, &b, long, true)
}

/// The run as it is, where it is one cubic that can be worked on.
fn taken(pieces: &[Piece], closed: bool) -> Option<BsplineCurve> {
    let [(Curve::Bspline(b), [t0, t1])] = pieces else {
        return None;
    };
    let whole = [t0.min(*t1), t0.max(*t1)];
    if b.degree() != 3 || b.is_rational() {
        return None;
    }
    let [a, e] = b.domain();
    let near = 1e-9 * (e - a);
    let is_whole = (whole[0] - a).abs() <= near && (whole[1] - e).abs() <= near;
    let curve = match is_whole {
        true => b.as_ref().clone(),
        // A ring cut open somewhere else goes the way of the fit.
        false if closed => return None,
        false => b.segment(whole[0], whole[1]).ok()?,
    };
    if curve.is_periodic() != closed {
        return None;
    }
    let speeds = curve.breaks().into_iter().map(|t| curve.d1(t).length());
    let (lo, hi) = speeds.fold((f64::MAX, 0.0), |(lo, hi), v| (v.min(lo), v.max(hi)));
    // Knots that come twice inside are refused by the work itself.
    let is_plain = even_out(&curve, 0.0, [EndPin::Position; 2]).is_ok();
    (is_plain && hi <= SPEEDS * lo).then(|| if t1 < t0 { curve.reversed() } else { curve })
}

/// The parameters of a stretch at lengths along it.
struct Lengths<'a> {
    run: &'a Stretch,
    /// Parameter and length.
    at: Vec<(f64, f64)>,
}

impl<'a> Lengths<'a> {
    fn of(run: &'a Stretch) -> Lengths<'a> {
        let [a, b] = run.range;
        let mut at = vec![(a, 0.0)];
        for k in 1..=LENGTHS {
            let t = a + (b - a) * k as f64 / LENGTHS as f64;
            let (before, long) = at[k - 1];
            at.push((t, long + stretch_length(&run.curve, before, t)));
        }
        Lengths { run, at }
    }

    fn long(&self) -> f64 {
        self.at[self.at.len() - 1].1
    }

    fn point(&self, s: f64) -> DVec3 {
        let k = self.at.partition_point(|x| x.1 <= s);
        let k = k.clamp(1, self.at.len() - 1);
        let ((a, sa), (b, sb)) = (self.at[k - 1], self.at[k]);
        let share = ((s - sa) / (sb - sa).max(1e-300)).clamp(0.0, 1.0);
        let mut t = a + (b - a) * share;
        for _ in 0..3 {
            let speed = self.run.curve.d1(t).length() * (b - a).signum();
            if speed == 0.0 {
                break;
            }
            let off = sa + stretch_length(&self.run.curve, a, t) - s;
            t = (t - off / speed).clamp(a.min(b), a.max(b));
        }
        self.run.curve.eval(t)
    }
}

/// The length of a short stretch, by three points of Gauss.
fn stretch_length(curve: &Curve, a: f64, b: f64) -> f64 {
    let (middle, half) = (0.5 * (a + b), 0.5 * (b - a));
    let far = half * 0.6_f64.sqrt();
    let speed = |t: f64| curve.d1(t).length();
    half.abs() * (8.0 * speed(middle) + 5.0 * (speed(middle - far) + speed(middle + far))) / 9.0
}

/// The run as a cubic whose parameter is its length, within `tolerance`
/// between its points, and how far it is off there.
fn fitted(run: &[Stretch], closed: bool, tolerance: f64) -> Option<(BsplineCurve, f64)> {
    let parts: Vec<Lengths> = run.iter().map(Lengths::of).collect();
    let mut starts = vec![0.0];
    for part in &parts {
        starts.push(starts[starts.len() - 1] + part.long());
    }
    let long = starts[parts.len()];
    if !(long > 0.0 && long.is_finite()) {
        return None;
    }
    let at = |s: f64| {
        let k = starts.partition_point(|x| *x <= s).clamp(1, parts.len()) - 1;
        parts[k].point(s - starts[k])
    };
    let ends = [run[0].end(false).t, run[run.len() - 1].end(true).t];
    let mut n = POINTS[0];
    while n <= POINTS[1] {
        if crate::interrupt::stopped() {
            return None;
        }
        let places: Vec<f64> = (0..=n).map(|k| long * k as f64 / n as f64).collect();
        let points: Vec<DVec3> = places.iter().map(|&s| at(s)).collect();
        let curve = match closed {
            true => BsplineCurve::interpolate_at(&points[..n], &places, 3, true),
            false => BsplineCurve::interpolate_clamped(&points, &places, ends),
        };
        let curve = curve.ok()?;
        let off = (places.windows(2))
            .flat_map(|w| [0.25, 0.5, 0.75].map(|f| w[0] + (w[1] - w[0]) * f))
            .map(|s| curve.eval(s).distance(at(s)))
            .fold(0.0, f64::max);
        if off <= tolerance {
            return Some((curve, off));
        }
        n *= 2;
    }
    None
}

/// Where the curve moved the farthest: between every two places where it moved
/// by less than `least`, the one it moved most at, and by how much.
fn tops(old: &BsplineCurve, new: &BsplineCurve, least: f64) -> Vec<(DVec3, f64)> {
    let mut out: Vec<(DVec3, f64)> = Vec::new();
    let mut is_moved = false;
    for w in old.breaks().windows(2) {
        for k in 0..8 {
            let t = w[0] + (w[1] - w[0]) * k as f64 / 8.0;
            let (was, by) = (old.eval(t), old.eval(t).distance(new.eval(t)));
            match out.last_mut() {
                _ if by <= least => is_moved = false,
                Some(top) if is_moved => {
                    if by > top.1 {
                        *top = (was, by);
                    }
                }
                _ => {
                    out.push((was, by));
                    is_moved = true;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::{curve_derivatives, Interpolation};
    use crate::curve::{Circle, Line};
    use crate::curve_marks::curve_marks;
    use std::f64::consts::TAU;

    fn circle(radius: f64) -> Curve {
        Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius,
        })
    }

    fn one(made: &Smoothed) -> (&Curve, [f64; 2]) {
        assert_eq!(made.pieces.len(), 1);
        (&made.pieces[0].0, made.pieces[0].1)
    }

    /// How far points of `made` are off `old`, at the most.
    fn off(made: &Smoothed, old: impl Fn(DVec3) -> f64) -> f64 {
        let (curve, [a, b]) = one(made);
        let points = (0..=600).map(|k| curve.eval(a + (b - a) * k as f64 / 600.0));
        points.map(old).fold(0.0, f64::max)
    }

    /// Points of the cubic y = x³/2000, each off it a little.
    fn shaken() -> Piece {
        let points: Vec<DVec3> = (0..=30)
            .map(|k| {
                let x = 2.0 * k as f64 - 30.0;
                let shake = [0.0, 0.01, -0.012, 0.006, -0.009][k % 5];
                DVec3::new(x, x * x * x / 2000.0 + shake, 0.0)
            })
            .collect();
        let c = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
        let range = c.domain();
        (Curve::Bspline(Arc::new(c)), range)
    }

    #[test]
    fn a_shaken_curve_loses_its_waves_and_keeps_its_ends() {
        let old = shaken();
        let made = even(std::slice::from_ref(&old), 0.05, EndPin::Tangent).unwrap();
        assert!(!made.places.is_empty());
        assert!(made.places.iter().all(|p| p.1 <= 0.05));
        let (curve, range) = one(&made);
        let far = off(&made, |p| {
            old.0
                .eval(old.0.project_in(p, old.1[0], old.1[1]))
                .distance(p)
        });
        assert!(far <= 0.05 + 1e-9, "{far}");
        let [was, is] = [
            curve_marks(&old.0, old.1[0], old.1[1]),
            curve_marks(curve, range[0], range[1]),
        ];
        assert!(
            is.turns.len() < was.turns.len(),
            "{} {}",
            was.turns.len(),
            is.turns.len()
        );
        for k in 0..2 {
            assert!(curve.eval(range[k]).distance(old.0.eval(old.1[k])) < 1e-12);
            let ways = [curve.d1(range[k]), old.0.d1(old.1[k])];
            assert!(ways[0].angle_between(ways[1]) < 1e-7);
        }
        // Backwards it is the same curve run the other way.
        let back = (old.0.clone(), [old.1[1], old.1[0]]);
        let made = even(&[back], 0.05, EndPin::Tangent).unwrap();
        let (curve, range) = one(&made);
        assert!(curve.eval(range[0]).distance(old.0.eval(old.1[1])) < 1e-9);
    }

    /// A run of lines and arcs becomes one curve within the deviation.
    #[test]
    fn a_run_with_corners_becomes_one_curve() {
        let line = |a: DVec3, b: DVec3| (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]);
        let (a, b, c) = (
            DVec3::ZERO,
            DVec3::new(30.0, 2.0, 0.0),
            DVec3::new(60.0, 0.0, 5.0),
        );
        let run = [line(a, b), line(b, c)];
        let made = even(&run, 0.2, EndPin::Position).unwrap();
        let far = off(&made, |p| {
            let near = run
                .iter()
                .map(|(c, r)| c.eval(c.project_in(p, r[0], r[1])).distance(p));
            near.fold(f64::MAX, f64::min)
        });
        assert!(far <= 0.2 + 1e-9, "{far}");
        let (curve, range) = one(&made);
        assert!(curve.eval(range[0]).distance(a) < 1e-9);
        assert!(curve.eval(range[1]).distance(c) < 1e-9);
    }

    /// What is even already comes back as it was, in its own pieces.
    #[test]
    fn a_circle_in_two_arcs_is_even_already() {
        let ring = [(circle(20.0), [0.0, 2.0]), (circle(20.0), [2.0, TAU])];
        let made = even(&ring, 0.01, EndPin::Position).unwrap();
        assert!(made.places.is_empty());
        assert_eq!(made.pieces, ring);
    }

    /// A closed run stays closed and bends on over the place it was cut at.
    #[test]
    fn a_shaken_circle_stays_a_ring() {
        let points: Vec<DVec3> = (0..30)
            .map(|k| {
                let shake = [0.0, 0.01, -0.012, 0.006, -0.009][k % 5];
                let (y, x) = (TAU * k as f64 / 30.0).sin_cos();
                DVec3::new(x, y, 0.0) * (20.0 + shake)
            })
            .collect();
        let closed = Interpolation {
            closed: true,
            ..Interpolation::default()
        };
        let c = BsplineCurve::interpolate(&points, &closed).unwrap();
        let range = c.domain();
        let ring = (Curve::Bspline(Arc::new(c)), range);
        let made = even(&[ring], 0.05, EndPin::Position).unwrap();
        assert!(!made.places.is_empty());
        // 0.012 off the circle before, and 0.05 more at the most.
        assert!(off(&made, |p| (p.length() - 20.0).abs()) <= 0.063);
        let (Curve::Bspline(b), range) = one(&made) else {
            panic!("no spline");
        };
        assert!(b.is_periodic());
        let ends = range.map(|t| curve_derivatives(b, t, 2));
        assert!((0..3).all(|d| ends[0][d].distance(ends[1][d]) < 1e-9));
    }

    #[test]
    fn nonsense_is_refused() {
        let old = shaken();
        let none = even(&[old.clone()], 0.0, EndPin::Position);
        assert_eq!(none.err(), Some(SmoothError::Deviation));
        assert_eq!(
            even(&[], 0.1, EndPin::Position).err(),
            Some(SmoothError::Empty)
        );
    }
}
