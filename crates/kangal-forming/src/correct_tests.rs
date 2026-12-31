// SPDX-License-Identifier: AGPL-3.0-or-later
//! The correction of tools: its factor, and a strip bent round.

use super::{correct, fades, next_factor, Wish};
use crate::shapes::{arc, drawn_out, near, strip};
use crate::{Course, Metal, Mirror, Plan, Role, Stage, YieldLaw};
use glam::DVec3;

/// A part that follows its tools by the share `s` keeps `1 - a s` of the miss; the
/// next factor is `1 / s`.
#[test]
fn the_factor_is_that_which_would_have_fitted() {
    let before = [DVec3::new(0.0, 0.1, 1.0), DVec3::new(0.2, 0.0, -0.5)];
    let weights = [1.0, 2.0];
    for (s, a) in [(0.8, 1.0), (1.6, 1.0), (0.9, 0.7)] {
        let now = before.map(|e| (1.0 - a * s) * e);
        near(next_factor(a, &before, &now, &weights), 1.0 / s, 1e-9);
    }
    // One that goes the other way gets the smallest.
    let worse = before.map(|e| 1.2 * e);
    near(next_factor(1.0, &before, &worse, &weights), 0.3, 1e-12);
    assert_eq!([fades(0.0), fades(1.0), fades(7.0)], [1.0, 0.0, 0.0]);
    near(fades(0.5), 0.5, 1e-12);
}

/// A strip bent to a radius of 10.5 in a round die springs open; the corrected tools
/// bring it back.
#[test]
#[ignore = "five presses of a strip, some minutes without optimisation"]
fn a_bent_strip_comes_out_as_drawn() {
    let mut blank = strip([9.0, 2.0], [12, 3], 1.0);
    let mirror = |point, normal| Mirror { point, normal };
    blank.mirrors = vec![
        mirror([0.0, 0.0], [1.0, 0.0]),
        mirror([0.0, 0.0], [0.0, 1.0]),
        mirror([0.0, 2.0], [0.0, 1.0]),
    ];
    let metal = Metal {
        young: 210_000.0,
        poisson: 0.3,
        density: 7.85e-9,
        curve: (0..=60)
            .map(|k| (f64::from(k) / 60.0).powi(2))
            .map(|p| [p, 520.0 * (0.004 + p).powf(0.2)])
            .collect(),
        yields: YieldLaw::even(),
    };
    // Around the same middle, a sheet apart when closed.
    let from = 35f64;
    let mut end = arc([0.0, -10.0], 10.0, 100.0, 20.0);
    end.push([10.0, -10.0]);
    let tools = vec![
        drawn_out(Role::Punch, &end, 2.0),
        drawn_out(Role::Die, &arc([0.0, -10.0], 11.0, from, 100.0), 2.0),
    ];
    let stroke = 11.0 * (1.0 - from.to_radians().sin()) - 0.02;
    let course = Course {
        stages: vec![Stage::new(tools, stroke, 0.0)],
        sinks: None,
    };
    let plan = Plan {
        friction: 0.0,
        speed: 3000.0,
        shapes: 2,
        layers: 9,
        ..Plan::default()
    };
    let wish = Wish {
        rounds: 3,
        tolerance: 0.01,
    };
    let done = correct(&blank, &metal, &course, &plan, wish, &mut |_| true).unwrap();
    println!("{:?} {} noise {}", done.rounds, done.best, done.noise);
    let (first, best) = (done.rounds[0].off, done.rounds[done.best].off);
    assert!(done.best > 0 && best < 0.5 * first, "{first} {best}");
    assert!(!done.undercut);
}
