// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contacts found from few samples are those of all samples.

use super::*;
use crate::bspline::BsplineSurface;
use crate::curve::{Circle, Line};
use crate::geom::Frame;
use crate::surface::Cylinder;
use std::sync::Arc;

/// A thin round bar along z from 0 to 50 as a free-form surface.
fn bar(radius: f64) -> Implicit {
    let round = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius,
    });
    let half = BsplineSurface::from_surface(&round, [0.0, 3.0], [0.0, 50.0]).unwrap();
    Implicit::Surface(Surface::Bspline(Arc::new(half.surface)))
}

/// A circle that turns by 6 about x: far from the bar, across it, or touching.
fn ring(from_axis: f64) -> Curve {
    Curve::Circle(Circle {
        center: DVec3::new(from_axis, 10.0, 25.0),
        x: DVec3::Y,
        y: DVec3::Z,
        radius: 20.0,
    })
}

/// The samples needed by `curve` over `[t0, t1]`, of all.
fn needed(curve: &Curve, [t0, t1]: [f64; 2], imp: &Implicit, all: usize) -> usize {
    let at = |k: usize| t0 + (t1 - t0) * k as f64 / all as f64;
    let ts: Vec<f64> = (0..=all).map(at).collect();
    let speed = speed_bound_in(curve, t0, t1);
    let eval = |t: f64| curve.eval(t);
    let near = Near::of(&eval, &ts, speed, imp).unwrap();
    assert!(near.ts.windows(2).all(|w| w[0] < w[1]), "in order, once");
    for w in near.ts.windows(2) {
        let left_out = ts.iter().filter(|t| w[0] < **t && **t < w[1]);
        for t in left_out {
            assert!(imp.sdist(curve.eval(*t)).abs() > CLOSE_BY);
        }
    }
    near.ts.len()
}

/// An edge that passes a thin blade at a distance is not measured to it every
/// hundredth of a millimetre, or the union of a turbine wheel's blades and disc
/// takes minutes.
#[test]
fn a_curve_far_from_a_thin_surface_is_measured_at_few_places() {
    let bar = bar(0.2);
    let line = Curve::Line(Line {
        origin: DVec3::new(5.0, 0.0, 0.0),
        dir: DVec3::Z,
    });
    let far = needed(&line, [0.0, 50.0], &bar, 10_000);
    assert!(far < 100, "{far} of 10000");
    let across = needed(&ring(0.1), [0.0, 6.0], &bar, 12_000);
    assert!(across < 1000, "{across} of 12000");
}

/// The same contacts as with every sample measured (nothing is ever clear of
/// a curve without a bound of its speed).
#[test]
fn few_samples_find_the_contacts_of_all() {
    let bar = bar(0.2);
    for from_axis in [0.0, 0.1, 0.199, 0.2, 0.201, 0.3] {
        let curve = ring(from_axis);
        let ts: Vec<f64> = (0..=12_000).map(|k| 6.0 * k as f64 / 12_000.0).collect();
        let found = |speed: f64| {
            from_samples(&|t| curve.eval(t), &|t| curve.d1(t), &ts, speed, &bar).unwrap()
        };
        let (few, all) = (found(20.0), found(f64::INFINITY));
        assert_eq!(few.len(), all.len(), "{from_axis}");
        for (a, b) in few.iter().zip(&all) {
            assert_eq!((a.t, a.band, a.contact), (b.t, b.band, b.contact));
        }
    }
}

/// A stop is noticed between two samples, not only between two pairs.
#[test]
fn a_stop_ends_the_sampling() {
    let _stop = crate::interrupt::install(Some(Arc::new(|| true)));
    crate::interrupt::stopped();
    let bar = bar(0.2);
    let ts: Vec<f64> = (0..=100).map(|k| k as f64 * 0.06).collect();
    let curve = ring(0.0);
    assert!(Near::of(&|t| curve.eval(t), &ts, 20.0, &bar).is_none());
}
