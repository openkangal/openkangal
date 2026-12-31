// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curvature combs of the curves a front end shows (docs/design/freeform-core.md
//! §4): solid edges ([`Curve`]) and sketch elements ([`Curve2`] on their
//! plane). The samples come from the exact first and second derivatives
//! ([`comb_samples`]), never from a display polyline; [`comb_lines`] turns
//! them into teeth. The envelope runs through the exact tips between them as
//! closely as it is looked at. A front end only draws the lines.

use crate::bspline::{
    comb_lines, comb_sample, comb_samples, comb_scale, CombLine, CombSample, ShapeError,
};
use crate::curve::Curve;
use crate::follow::{everywhere, follow_halving};
use crate::geom::Plane;
use crate::profile::{arc_sweep, Curve2};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// The envelope between two teeth is cut in halves so many times at the
/// most: a curvature that jumps, or shivers from a fitted curve, ends too.
const HALVINGS: u32 = 6;

/// The point and the first two derivatives of a curve.
type Ders<'a> = Box<dyn Fn(f64) -> [DVec3; 3] + 'a>;

/// Comb samples of the edge curve `curve` over `[t0, t1]`, `count + 1`
/// evenly spaced; empty for a line (no curvature).
pub fn edge_comb(
    curve: &Curve,
    t0: f64,
    t1: f64,
    count: usize,
) -> Result<Vec<CombSample>, ShapeError> {
    if matches!(curve, Curve::Line(_)) {
        return Ok(Vec::new());
    }
    comb_samples(edge_ders(curve), [t0, t1], count.max(1) + 1)
}

fn edge_ders(curve: &Curve) -> Ders<'_> {
    Box::new(move |t| [curve.eval(t), curve.d1(t), curve.d2(t)])
}

/// Comb samples of the sketch element `curve` on `plane`, `count + 1`
/// evenly spaced over the element; empty for a line or a point. An arc runs
/// counter-clockwise from its start, a circle from angle 0.
pub fn sketch_comb(
    curve: &Curve2,
    plane: &Plane,
    count: usize,
) -> Result<Vec<CombSample>, ShapeError> {
    match sketch_ders(curve, plane) {
        Some((ders, range)) => comb_samples(ders, range, count.max(1) + 1),
        None => Ok(Vec::new()),
    }
}

/// The derivatives of a sketch element in space, and its parameters; `None`:
/// it has no curvature.
fn sketch_ders(curve: &Curve2, plane: &Plane) -> Option<(Ders<'static>, [f64; 2])> {
    let plane = *plane;
    let lift = move |p: DVec2| plane.point(p, 0.0);
    let turn = move |v: DVec2| plane.x * v.x + plane.y * v.y;
    let round = |c: DVec2, r: f64, a0: f64| -> Ders<'static> {
        Box::new(move |t| {
            let (s, co) = (a0 + t).sin_cos();
            [
                lift(c + DVec2::new(co, s) * r),
                turn(DVec2::new(-s, co) * r),
                turn(DVec2::new(-co, -s) * r),
            ]
        })
    };
    match curve {
        Curve2::Circle { center, radius } => Some((round(*center, *radius, 0.0), [0.0, TAU])),
        Curve2::Arc { center, start, end } => {
            let r = start.distance(*center);
            let a0 = (*start - *center).to_angle();
            let sweep = arc_sweep(*center, *start, *end);
            let sweep = if sweep > 0.0 { sweep } else { TAU };
            Some((round(*center, r, a0), [0.0, sweep]))
        }
        spline @ (Curve2::Spline { .. } | Curve2::Ellipse { .. }) => {
            let c = spline.exact_curve()?;
            let range = c.domain();
            let ders = move |t: f64| {
                let [p, d1, d2] = c.ders(t);
                [lift(p), turn(d1), turn(d2)]
            };
            Some((Box::new(ders), range))
        }
        Curve2::Line { .. } | Curve2::Point { .. } => None,
    }
}

/// The teeth of `samples` and the envelope through the exact tips, no piece
/// of it more than `sag` off the tips it passes over.
fn drawn(
    ders: &dyn Fn(f64) -> [DVec3; 3],
    samples: &[CombSample],
    scale_percent: f64,
    sag: f64,
) -> Vec<CombLine> {
    let mut lines = comb_lines(samples, scale_percent);
    lines.retain(|l| !l.envelope);
    let scale = comb_scale(samples, scale_percent);
    // No tip at a cusp: the piece ends there.
    let tip = |t: f64| comb_sample(t, ders(t)).map_or(DVec3::NAN, |s| s.tip(scale));
    for w in samples.windows(2) {
        let curved = w.iter().any(|s| s.curvature > 0.0);
        if !curved || !w.iter().all(|s| s.tip(scale).is_finite()) {
            continue;
        }
        let points = follow_halving(&[w[0].t, w[1].t], &tip, sag, &everywhere, HALVINGS);
        lines.extend(points.windows(2).map(|p| CombLine {
            from: p[0],
            to: p[1],
            envelope: true,
        }));
    }
    lines
}

/// The drawn comb of an edge: the teeth of [`edge_comb`], and an envelope
/// that stands nowhere more than `sag` (mm) off the exact one. An infinite
/// one goes straight from tooth to tooth.
pub fn edge_comb_lines(
    curve: &Curve,
    t0: f64,
    t1: f64,
    count: usize,
    scale_percent: f64,
    sag: f64,
) -> Result<Vec<CombLine>, ShapeError> {
    let samples = edge_comb(curve, t0, t1, count)?;
    Ok(drawn(&edge_ders(curve), &samples, scale_percent, sag))
}

/// The drawn comb of a sketch element, as [`edge_comb_lines`].
pub fn sketch_comb_lines(
    curve: &Curve2,
    plane: &Plane,
    count: usize,
    scale_percent: f64,
    sag: f64,
) -> Result<Vec<CombLine>, ShapeError> {
    let Some((ders, _)) = sketch_ders(curve, plane) else {
        return Ok(Vec::new());
    };
    let samples = sketch_comb(curve, plane, count)?;
    Ok(drawn(&ders, &samples, scale_percent, sag))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Circle;

    /// A circle's comb: equal teeth, a quarter of the radius at 100,
    /// pointing outwards; the same from the edge and the sketch element.
    #[test]
    fn a_circle_comb_has_equal_outward_teeth() {
        let r = 4.0;
        let edge = Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius: r,
        });
        let from_edge = edge_comb_lines(&edge, 0.0, TAU, 16, 100.0, f64::INFINITY).unwrap();
        let element = Curve2::Circle {
            center: DVec2::ZERO,
            radius: r,
        };
        let from_sketch =
            sketch_comb_lines(&element, &Plane::XY, 16, 100.0, f64::INFINITY).unwrap();
        for lines in [from_edge, from_sketch] {
            let teeth: Vec<&CombLine> = lines.iter().filter(|l| !l.envelope).collect();
            assert_eq!(teeth.len(), 17);
            for t in teeth {
                let len = t.from.distance(t.to);
                assert!((len - r / 4.0).abs() < 1e-9, "{len}");
                assert!(t.to.length() > t.from.length());
            }
            assert_eq!(lines.iter().filter(|l| l.envelope).count(), 16);
        }
    }

    /// The envelope is as round as it is asked for, the teeth stay.
    #[test]
    fn the_envelope_follows_the_tips() {
        let element = Curve2::Circle {
            center: DVec2::ZERO,
            radius: 40.0,
        };
        for sag in [0.5, 0.01] {
            let lines = sketch_comb_lines(&element, &Plane::XY, 16, 100.0, sag).unwrap();
            assert_eq!(lines.iter().filter(|l| !l.envelope).count(), 17);
            let mut off: f64 = 0.0;
            for l in lines.iter().filter(|l| l.envelope) {
                off = off.max((50.0 - ((l.from + l.to) / 2.0).length()).abs());
            }
            assert!(off <= sag && off > 0.1 * sag, "{sag}: {off}");
        }
        // A curvature that jumps has an end.
        let spline = Curve2::Spline {
            points: [(0.0, 0.0), (10.0, 10.0), (20.0, -10.0), (30.0, 0.0)]
                .map(|(x, y)| DVec2::new(x, y))
                .to_vec(),
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        let lines = sketch_comb_lines(&spline, &Plane::XY, 16, 100.0, 1e-12).unwrap();
        assert!(lines.len() <= 17 + (16 << HALVINGS), "{}", lines.len());
        assert!(lines.iter().all(|l| l.to.is_finite()));
    }

    /// Lines and points have no comb; a cusp gives no sample and no
    /// infinite tooth.
    #[test]
    fn straight_and_cusped_curves() {
        let line = Curve2::Line {
            a: DVec2::ZERO,
            b: DVec2::X,
        };
        assert!(sketch_comb(&line, &Plane::XY, 8).unwrap().is_empty());
        // (t³, t²): a cusp at t = 0.
        let cusp = |t: f64| {
            [
                DVec3::new(t * t * t, t * t, 0.0),
                DVec3::new(3.0 * t * t, 2.0 * t, 0.0),
                DVec3::new(6.0 * t, 2.0, 0.0),
            ]
        };
        let s = comb_samples(cusp, [-1.0, 1.0], 5).unwrap();
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|s| s.t != 0.0));
        let lines = comb_lines(&s, 100.0);
        assert!(lines.iter().all(|l| l.from.is_finite() && l.to.is_finite()));
    }
}
