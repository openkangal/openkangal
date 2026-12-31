// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fracture, collapse and critical size.

use super::{long, near, ENDLESS};
use kangal_crack::{
    reference_stress, Case, Crack, Critical, Doubt, Limit, Shape, Split, Strength, Stress, Wall,
};
use std::f64::consts::PI;

const S355: Strength = Strength {
    yields: 355.0,
    tensile: 470.0,
    young: 210_000.0,
};

/// Worked out by hand: mu = 0.5915, at the yield strength
/// (0.3 + 0.7 exp(-0.5915)) / sqrt(1.5).
#[test]
fn the_line_of_the_diagram() {
    near(S355.line(0.0), 1.0, 1e-12);
    near(S355.line(1.0), 0.5613, 1e-3);
    near(S355.most_used(), 1.1620, 1e-4);
    assert_eq!(S355.line(1.17), 0.0);
    let mut last = 1.1;
    for i in 0..=116 {
        let now = S355.line(0.01 * f64::from(i));
        assert!(now < last, "rises at {i}");
        last = now;
    }
}

#[test]
fn the_safety_leads_to_the_line() {
    let limit = Limit {
        toughness: 3000.0,
        strength: Some(S355),
    };
    for (k, reference) in [(1000.0, 10.0), (1000.0, 200.0), (500.0, 340.0)] {
        let first = limit.judge(k, reference);
        assert!(first.holds());
        let there = limit.judge(first.safety * k, first.safety * reference);
        near(there.safety, 1.0, 1e-6);
        assert!(first.safety < 3000.0 / k);
    }
    assert!(!limit.judge(1000.0, 420.0).holds());
    assert!(limit.judge(10.0, 300.0).collapses(&limit));
    assert!(!limit.judge(2000.0, 10.0).collapses(&limit));
}

#[test]
fn collapse_of_simple_walls() {
    let wall = Wall {
        thickness: 10.0,
        width: 100.0,
        hole: 0.0,
    };
    let pull = Stress::even(90.0);
    let bend = Stress::Split(Split {
        membrane: 0.0,
        bending: 90.0,
    });
    // Three quarters of the width are left; a bent wall carries 1.5 times
    // its first yielding.
    let crack = Crack::new(Shape::Through, 0.0, 12.5);
    near(reference_stress(&crack, &wall, &pull), 120.0, 1e-9);
    near(reference_stress(&crack, &wall, &bend), 80.0, 1e-9);
    // A scratch takes nothing, a deep one more than a shallow one.
    let of = |depth| {
        let crack = Crack::new(Shape::Surface, depth, 10.0);
        reference_stress(&crack, &wall, &pull)
    };
    near(of(1e-6), 90.0, 1e-6);
    assert!(of(2.0) < of(5.0) && of(5.0) < of(9.0));
}

/// A crack over the whole width leaves a plain bar: the pull over what is left,
/// the bending over a quarter of its square.
#[test]
fn a_crack_over_all_the_width_leaves_a_plain_bar() {
    let wall = |hole| Wall {
        thickness: 20.0,
        width: 100.0,
        hole,
    };
    let of = |crack: &Crack, hole, membrane, bending| {
        let stress = Stress::Split(Split { membrane, bending });
        reference_stress(crack, &wall(hole), &stress)
    };
    let both = |shape, depth, length| Crack {
        both_sides: true,
        ..Crack::new(shape, depth, length)
    };
    for (crack, hole, pull, bend) in [
        (both(Shape::Surface, 5.0, 50.0), 0.0, 120.0, 320.0 / 3.0),
        (both(Shape::Embedded, 5.0, 50.0), 0.0, 180.0, 80.0),
        (both(Shape::HoleCorner, 5.0, 40.0), 10.0, 150.0, 400.0 / 3.0),
        (both(Shape::HoleSurface, 5.0, 40.0), 10.0, 225.0, 100.0),
    ] {
        near(of(&crack, hole, 90.0, 0.0), pull, 1e-6);
        near(of(&crack, hole, 0.0, 90.0), bend, 1e-6);
    }
    // Both at once: `(b + sqrt(b² + 9 m² 0.75²)) / (3 · 0.75²)`.
    let crack = Crack::new(Shape::Surface, 5.0, 50.0);
    near(of(&crack, 0.0, 60.0, 45.0), 110.994_071, 1e-6);
}

#[test]
fn the_critical_size_of_a_long_crack() {
    let case = Case {
        crack: long(5.0),
        wall: ENDLESS,
        stress: Stress::even(100.0),
        limit: Limit {
            toughness: 1000.0,
            strength: None,
        },
    };
    let out = case.answer().unwrap();
    near(out.most, 100.0 * (5.0 * PI).sqrt(), 1e-6);
    near(out.judged.safety, 1000.0 / out.most, 1e-9);
    assert_eq!(out.doubts, [Doubt::NoStrength]);
    let Critical::Breaks(last) = out.critical else {
        panic!("{:?}", out.critical)
    };
    near(last.length, 100.0 / PI, 1e-6);
}

#[test]
fn a_tough_wall_leaks_before_it_breaks() {
    let case = |toughness| Case {
        crack: Crack::new(Shape::Surface, 2.0, 4.0),
        wall: Wall {
            thickness: 10.0,
            width: 400.0,
            hole: 0.0,
        },
        stress: Stress::even(100.0),
        limit: Limit {
            toughness,
            strength: Some(S355),
        },
    };
    let critical = |toughness| case(toughness).answer().unwrap().critical;
    assert!(matches!(critical(6000.0), Critical::Through(c) if (c.depth - 10.0).abs() < 1e-6));
    assert!(matches!(critical(500.0), Critical::Breaks(c) if c.depth < 10.0));
    assert_eq!(critical(200.0), Critical::Passed);
}

/// What is no number uses nothing up and leaves no safety.
#[test]
fn no_number_never_holds() {
    for strength in [None, Some(S355)] {
        let limit = Limit {
            toughness: 3000.0,
            strength,
        };
        let judged = limit.judge(f64::NAN, 10.0);
        assert!(judged.safety.is_nan() && !judged.holds(), "{judged:?}");
        assert_eq!(limit.judge(1000.0, f64::NAN).holds(), strength.is_none());
        assert_eq!(limit.judge(-5.0, 0.0).toughness_used, 0.0);
    }
}
