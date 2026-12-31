// SPDX-License-Identifier: AGPL-3.0-or-later
//! S-N curves, estimates and factors against hand calculations.

use crate::estimate::{mean_sensitivity, sn_curve, Across, Metal};
use crate::line::Line;
use crate::{Below, Factors, Reliability, SnCurve, Surface};

pub(crate) fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got}, not {want}");
}

/// 250 MPa at a million cycles, slope 10: ten times fewer cycles at
/// 250 * 10^0.1 MPa.
fn line(below: Below) -> Line {
    Line::new(
        &SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap(),
        below,
    )
}

#[test]
fn a_slope_gives_basquins_line_both_ways() {
    let l = line(Below::AsCurve);
    for n in [1e2f64, 1e3, 1e5, 9.9e5] {
        let s = 250.0 * (1e6 / n).powf(0.1);
        near(l.cycles(s), n, 1e-9);
        near(l.amplitude(n), s, 1e-12);
    }
    near(l.cycles(250.0), 1e6, 1e-9);
    near(l.amplitude(1e9), 250.0, 1e-12);
}

#[test]
fn below_the_last_point_the_chosen_rule_holds() {
    let s = 200.0;
    assert_eq!(line(Below::AsCurve).cycles(s), f64::INFINITY);
    near(
        line(Below::SameSlope).cycles(s),
        1e6 * 1.25f64.powi(10),
        1e-9,
    );
    near(line(Below::Flatter).cycles(s), 1e6 * 1.25f64.powi(19), 1e-9);
    // A curve without an endurance limit goes on with its slope.
    let open = SnCurve::table(vec![[1e3, 400.0], [1e6, 200.0]], None, false);
    let k = 1e3f64.ln() / 2f64.ln();
    near(
        Line::new(&open, Below::AsCurve).cycles(100.0),
        1e6 * 2f64.powf(k),
        1e-9,
    );
}

#[test]
fn a_table_is_straight_on_logarithmic_scales() {
    let t = SnCurve::table(
        vec![[1e4, 400.0], [1e5, 300.0], [1e6, 250.0], [1e8, 250.0]],
        None,
        true,
    );
    let l = Line::new(&t, Below::AsCurve);
    near(
        l.cycles((400.0f64 * 300.0).sqrt()),
        1e4 * 10f64.sqrt(),
        1e-9,
    );
    // The level part breaks at its start.
    near(l.cycles(250.0), 1e6, 1e-9);
    assert_eq!(l.cycles(249.9), f64::INFINITY);
}

#[test]
fn unusable_curves_are_refused() {
    for points in [
        vec![[1e3, 400.0]],
        vec![[1e3, 400.0], [1e3, 300.0]],
        vec![[1e3, 300.0], [1e6, 400.0]],
        vec![[1e3, 300.0], [1e6, 300.0]],
        vec![[1e3, 300.0], [1e6, 0.0]],
    ] {
        let curve = SnCurve::table(points, None, true);
        assert!(curve.check().is_err(), "{curve:?}");
    }
    assert!(SnCurve::slope(250.0, 500.0, 10.0, None).is_err());
}

#[test]
fn estimated_curves_follow_the_rules_and_say_so() {
    let c = sn_curve(600.0, Metal::Steel, Across::Falling).unwrap();
    assert!(c.estimated && c.limit);
    assert_eq!(c.points, [[1e3, 540.0], [1e6, 300.0]]);
    let c = sn_curve(1800.0, Metal::Steel, Across::Even).unwrap();
    assert_eq!(c.points, [[1e3, 1350.0], [1e6, 595.0]]);
    let c = sn_curve(300.0, Metal::Aluminium, Across::Falling).unwrap();
    assert!(!c.limit);
    assert_eq!(c.points[1], [5e8, 120.0]);
    near(mean_sensitivity(800.0, Metal::Steel).unwrap(), 0.18, 1e-12);
}

/// Hand values: machined, 690 MPa: 4.51 * 690^-0.265 = 0.798; 32 mm:
/// 1.24 * 32^-0.107 = 0.856; 99 percent: 0.814.
#[test]
fn the_factors_multiply() {
    let f = Factors {
        surface: Surface::Machined,
        size: Some(32.0),
        reliability: Reliability::Percent99,
        other: 0.9,
    };
    near(f.surface.factor(Some(690.0)).unwrap(), 0.798, 1e-3);
    near(
        f.total(Some(690.0)).unwrap(),
        0.798 * 0.856 * 0.814 * 0.9,
        2e-3,
    );
    assert!(f.total(None).is_err());
    // Rz 10 µm at 800 MPa: 1 - 0.22 * 1 * lg 4.
    let rough = Surface::Roughness(10.0).factor(Some(800.0)).unwrap();
    near(rough, 1.0 - 0.22 * 4f64.log10(), 1e-12);
    assert_eq!(Surface::Roughness(0.4).factor(Some(800.0)).unwrap(), 1.0);
    assert_eq!(Factors::default().total(None).unwrap(), 1.0);
}
