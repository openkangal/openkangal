// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws of rubber out of curves made with a known one.

use crate::reading::{Mode, Reading, StrainAs, StressAs, Test};
use crate::rubber::{fit, stress, Form};
use kangal_matdata::{RubberAt, Unit};

fn near(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got}, not {want}");
}

fn made(law: &RubberAt, mode: Mode, from: f64, to: f64) -> Test {
    let at = |k: i32| from + (to - from) * f64::from(k) / 24.0;
    Test {
        name: mode.label().into(),
        mode,
        points: (0..=24)
            .map(|k| [at(k), stress(law, mode, at(k))])
            .collect(),
    }
}

/// The formulas of the books for the engineering stress of Neo-Hooke and
/// Mooney-Rivlin rubber.
#[test]
fn every_way_of_pulling_has_its_formula() {
    let law = RubberAt {
        c10: 0.3,
        c01: 0.1,
        ..RubberAt::default()
    };
    let l = 1.8f64;
    let pulled = 2.0 * (l - l.powi(-2)) * (0.3 + 0.1 / l);
    near(stress(&law, Mode::Tension, 0.8), pulled, 1e-12);
    let both = 2.0 * (l - l.powi(-5)) * (0.3 + 0.1 * l * l);
    near(stress(&law, Mode::BothWays, 0.8), both, 1e-12);
    let wide = 2.0 * (l - l.powi(-3)) * (0.3 + 0.1);
    near(stress(&law, Mode::WideStrip, 0.8), wide, 1e-12);
    near(stress(&law, Mode::Shear, 0.8), 2.0 * 0.4 * 0.8, 1e-12);
}

#[test]
fn a_fit_finds_the_law_the_points_were_made_with() {
    let mooney = RubberAt {
        c10: 0.3,
        c01: 0.08,
        ..RubberAt::default()
    };
    let tests = [
        made(&mooney, Mode::Tension, -0.3, 1.0),
        made(&mooney, Mode::BothWays, 0.0, 0.6),
    ];
    let found = fit(&tests, Form::Mooney).unwrap();
    near(found.law.constants.c10, 0.3, 1e-9);
    near(found.law.constants.c01, 0.08, 1e-9);
    assert!(found.mean_off < 1e-10 && found.notes.is_empty());

    let ogden = RubberAt {
        ogden: vec![[0.6, 1.4], [0.004, 5.5]],
        ..RubberAt::default()
    };
    let tests = [
        made(&ogden, Mode::Tension, -0.4, 3.5),
        made(&ogden, Mode::WideStrip, 0.0, 2.5),
    ];
    let found = fit(&tests, Form::Ogden(2)).unwrap();
    println!("{:?} off {:e}", found.law.constants, found.mean_off);
    assert!(found.mean_off < 1e-3, "{}", found.mean_off);
    near(found.law.constants.shear(), ogden.shear(), 0.02);
}

/// The best law is the shortest one that does it, and rubber that stiffens
/// gets one that stiffens.
#[test]
fn the_best_law_is_the_shortest_good_one() {
    let soft = RubberAt {
        c10: 0.4,
        ..RubberAt::default()
    };
    let found = fit(&[made(&soft, Mode::Tension, 0.0, 1.0)], Form::Best).unwrap();
    assert_eq!(found.law.form, Form::NeoHooke);
    let stiff = RubberAt {
        c10: 0.3,
        c20: -0.002,
        c30: 0.0004,
        ..RubberAt::default()
    };
    let found = fit(&[made(&stiff, Mode::Tension, 0.0, 5.0)], Form::Best).unwrap();
    assert!(
        matches!(found.law.form, Form::Yeoh | Form::Ogden(_)),
        "{:?}",
        found.law.form
    );
}

/// Mooney-Rivlin with a constant below zero gives way when it is pulled both
/// ways; the range says from where.
#[test]
fn a_law_that_gives_way_is_told() {
    let bad = RubberAt {
        c10: 0.5,
        c01: -0.05,
        ..RubberAt::default()
    };
    let found = fit(&[made(&bad, Mode::BothWays, 0.0, 2.2)], Form::Mooney).unwrap();
    assert!(found.law.constants.c01 < 0.0);
    let both = found.law.stable.iter().find(|s| s.0 == Mode::BothWays);
    let [_, end] = both.unwrap().1;
    // Along the pull itself the stress has its top where 0.3 l + ... turns;
    // across it the law gives way no later.
    println!("stable up to {end}");
    assert!(end > 0.1 && end < 2.2, "{end}");
    assert!(found.notes[0].contains("not stable"));
}

#[test]
fn tables_are_read_in_other_measures() {
    let how = Reading {
        mode: Mode::Tension,
        strain: StrainAs::Stretch,
        stress: StressAs::True,
        unit: Unit::KPa,
    };
    let test = Test::read("t", &[[2.0, 1000.0], [1.5, 600.0], [1.5, 660.0]], &how).unwrap();
    assert_eq!(test.points.len(), 2);
    near(test.points[0][0], 0.5, 1e-12);
    near(test.points[0][1], 0.63 / 1.5, 1e-12);
    near(test.points[1][1], 0.5, 1e-12);
    assert!(Test::read("t", &[[0.0, 1.0]], &how).is_err());
}
