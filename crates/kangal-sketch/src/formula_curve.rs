// SPDX-License-Identifier: AGPL-3.0-or-later
//! A spline through a curve given by a function of a parameter: points where
//! it needs them, halved until the spline is within a tolerance of the curve
//! (docs/design/sketch-options.md, "Curve from formulas").

use crate::curve_offset::FreeCurve;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// The most points a curve may take; more would make the sketch slow.
const MOST: usize = 240;
/// The spans it starts from.
const FIRST: usize = 8;

/// How often a window is halved in the search for a kink.
const HALVINGS: usize = 12;
/// A turn that is left after them is a kink (rad).
const JUMP: f64 = 0.02;

/// Why there is no curve, and where along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoCurve {
    pub why: &'static str,
    pub at: Option<f64>,
}

/// The spline within `tolerance` (mm) of `f` over `from..to`; closed when its
/// ends meet smoothly.
pub fn through(
    f: impl Fn(f64) -> Option<DVec2>,
    [from, to]: [f64; 2],
    tolerance: f64,
) -> Result<SketchEntity, NoCurve> {
    if !(to - from).is_finite() || (to - from).abs() < 1e-12 || tolerance.is_nan() {
        return Err(no("err_formula_range", None));
    }
    if tolerance <= 0.0 {
        return Err(no("err_formula_range", None));
    }
    let at = |t: f64| {
        let p = f(t).filter(|p| p.is_finite());
        p.ok_or(no("err_formula_value", Some(t)))
    };
    // With a corner where the ends meet it stays an open curve.
    let (first, last) = (at(from)?, at(to)?);
    let step = 1e-6 * (to - from);
    let (out, back) = (at(from + step)? - first, last - at(to - step)?);
    let bend = out.perp_dot(back).atan2(out.dot(back)).abs();
    if first.distance(last) < 1e-9 && bend < JUMP {
        if let Ok(ring) = fitted(&at, [from, to], tolerance, true) {
            return Ok(ring);
        }
    }
    fitted(&at, [from, to], tolerance, false)
}

fn no(why: &'static str, at: Option<f64>) -> NoCurve {
    NoCurve { why, at }
}

fn fitted(
    at: &impl Fn(f64) -> Result<DVec2, NoCurve>,
    [from, to]: [f64; 2],
    tolerance: f64,
    closed: bool,
) -> Result<SketchEntity, NoCurve> {
    let mut ts: Vec<f64> = (0..=FIRST)
        .map(|k| from + (to - from) * k as f64 / FIRST as f64)
        .collect();
    loop {
        let mut points = ts.iter().map(|t| at(*t)).collect::<Result<Vec<_>, _>>()?;
        let still = points.windows(2).position(|w| w[0].distance(w[1]) < 1e-9);
        if let Some(k) = still {
            return Err(no("err_formula_still", Some(ts[k])));
        }
        if closed {
            points.pop();
        }
        let made = SketchEntity::Spline {
            points,
            closed,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        let fit = FreeCurve::of(&made).ok_or(no("err_formula_kink", None))?;
        let mut more = Vec::new();
        let mut worst = (0.0, from);
        for w in ts.windows(2) {
            let mut off = 0.0f64;
            for share in [0.25, 0.5, 0.75] {
                let p = at(w[0] + (w[1] - w[0]) * share)?;
                off = off.max(fit.point(fit.project(p)).distance(p));
            }
            let middle = 0.5 * (w[0] + w[1]);
            if off > worst.0 {
                worst = (off, middle);
            }
            if off > tolerance / 2.0 {
                more.push(middle);
            }
        }
        if more.is_empty() {
            return match kink(at, &ts)? {
                Some(t) => Err(no("err_formula_kink", Some(t))),
                None => Ok(made),
            };
        }
        if ts.len() + more.len() > MOST {
            return Err(no("err_formula_kink", Some(worst.1)));
        }
        ts.extend(more);
        ts.sort_by(|a, b| a.total_cmp(b));
        if to < from {
            ts.reverse();
        }
    }
}

/// Where the direction jumps. In a window that is halved again and again
/// around the place that turns most, a smooth curve turns less and less; a
/// kink keeps its angle.
fn kink(at: &impl Fn(f64) -> Result<DVec2, NoCurve>, ts: &[f64]) -> Result<Option<f64>, NoCurve> {
    let turn = |a: f64, b: f64| -> Result<f64, NoCurve> {
        let middle = at(0.5 * (a + b))?;
        let (u, v) = (middle - at(a)?, at(b)? - middle);
        Ok(u.perp_dot(v).atan2(u.dot(v)).abs())
    };
    let spans = ts.windows(2).map(|w| [w[0], w[1]]);
    let across = ts
        .windows(3)
        .map(|w| [0.5 * (w[0] + w[1]), 0.5 * (w[1] + w[2])]);
    for mut w in spans.chain(across) {
        let mut most = 0.0;
        for _ in 0..HALVINGS {
            let quarter = 0.25 * (w[1] - w[0]);
            most = 0.0;
            let start = w[0];
            for k in 0..3 {
                let a = start + quarter * f64::from(k);
                let b = a + 2.0 * quarter;
                let angle = turn(a, b)?;
                if angle > most {
                    most = angle;
                    w = [a, b];
                }
            }
            if most < JUMP {
                break;
            }
        }
        if most >= JUMP {
            return Ok(Some(0.5 * (w[0] + w[1])));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn involute(t: f64) -> Option<DVec2> {
        let (s, c) = t.sin_cos();
        Some(DVec2::new(c + t * s, s - t * c) * 10.0)
    }

    /// One turn of the involute of a circle of 10: everywhere within the
    /// tolerance, and as long as r t^2 / 2.
    #[test]
    fn an_involute_is_followed() {
        for tolerance in [1e-2, 1e-3] {
            let made = through(involute, [0.0, TAU], tolerance).unwrap();
            let fit = FreeCurve::of(&made).unwrap();
            for k in 0..=997 {
                let p = involute(TAU * f64::from(k) / 997.0).unwrap();
                let off = fit.point(fit.project(p)).distance(p);
                assert!(off <= tolerance, "{off} at {k}");
            }
            let length = 10.0 * TAU * TAU / 2.0;
            assert!((fit.length() - length).abs() < 100.0 * tolerance);
        }
    }

    #[test]
    fn it_runs_the_way_of_the_range() {
        let made = through(involute, [2.0, 0.0], 1e-3).unwrap();
        let SketchEntity::Spline { points, .. } = made else {
            panic!("a spline");
        };
        assert!(points[0].distance(involute(2.0).unwrap()) < 1e-12);
        assert!(points.last().unwrap().distance(DVec2::new(10.0, 0.0)) < 1e-12);
    }

    #[test]
    fn a_curve_whose_ends_meet_is_closed() {
        let ring = |t: f64| Some(DVec2::new(20.0 * t.cos(), 10.0 * t.sin()));
        let made = through(ring, [0.0, TAU], 1e-3).unwrap();
        assert!(matches!(made, SketchEntity::Spline { closed: true, .. }));
        // A drop has a corner where its ends meet.
        let drop = |t: f64| Some(DVec2::new((2.0 * t).sin(), t.sin()) * 10.0);
        let made = through(drop, [0.0, TAU / 2.0], 1e-3).unwrap();
        assert!(matches!(made, SketchEntity::Spline { closed: false, .. }));
    }

    #[test]
    fn what_has_no_curve_says_where() {
        // No value above 1.
        let half = |t: f64| (t <= 1.0).then(|| DVec2::new(t, 0.0));
        let e = through(half, [0.0, 2.0], 1e-3).unwrap_err();
        assert_eq!(e.why, "err_formula_value");
        assert!(e.at.unwrap() > 1.0);
        // A kink at 0.3.
        let kink = |t: f64| Some(DVec2::new(t, (t - 0.3).abs()) * 10.0);
        let e = through(kink, [0.0, 1.0], 1e-4).unwrap_err();
        assert_eq!(e.why, "err_formula_kink");
        assert!((e.at.unwrap() - 0.3).abs() < 0.05, "{e:?}");
        let e = through(|t| Some(DVec2::splat(t)), [1.0, 1.0], 1e-3).unwrap_err();
        assert_eq!(e.why, "err_formula_range");
    }
}
