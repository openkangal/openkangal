// SPDX-License-Identifier: AGPL-3.0-or-later
//! Breaking, heat and holes against numbers worked out apart from this code.

use super::*;
use crate::holes::Sought;
use crate::{Flow, Heated, Holes, Moduli};

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() <= part, "{got} is not {want}");
}

fn step(strain: Six, before: Six, size: f64) -> PointStep {
    PointStep {
        strain,
        before,
        seconds: 0.0,
        size,
        mean: None,
        slope: false,
    }
}

#[test]
fn the_state_of_stress_is_told_by_two_numbers() {
    let of = |s: Six| state(&s, trace(&s) / 3.0).unwrap();
    let close = |got: [f64; 2], want: [f64; 2]| {
        assert!((got[0] - want[0]).abs() < 1e-6, "{got:?} {want:?}");
        assert!((got[1] - want[1]).abs() < 1e-6, "{got:?} {want:?}");
    };
    close(of([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]), [1.0 / 3.0, 1.0]);
    close(of([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]), [0.0, 0.0]);
    close(of([1.0, 1.0, 0.0, 0.0, 0.0, 0.0]), [2.0 / 3.0, -1.0]);
    close(of([-1.0, 0.0, 0.0, 0.0, 0.0, 0.0]), [-1.0 / 3.0, -1.0]);
    close(of([1.0, 0.5, 0.0, 0.0, 0.0, 0.0]), [0.577_350, 0.0]);
    assert_eq!(state(&[2.0, 2.0, 2.0, 0.0, 0.0, 0.0], 2.0), None);
}

/// Aluminium 7075 of the open manual named in the design note.
fn aluminium() -> BreakRule {
    BreakRule::Formula {
        d: [0.015, 0.24, -1.5, -0.039, 8.0],
        speed: 1.0,
        hot: 0.0,
    }
}

/// A notch of radius R beside a neck of radius 4 pulls all round.
#[test]
fn notched_bars_break_earlier() {
    let rule = aluminium();
    near(rule.strain([1.0 / 3.0, 1.0], 0.0), 0.160_567, 1e-5);
    for (radius, want) in [(10.0, 0.125_737), (4.0, 0.094_237), (2.0, 0.066_466)] {
        let eta = 1.0 / 3.0 + f64::ln(1.0 + 4.0 / (2.0 * radius));
        near(rule.strain([eta, 1.0], 0.0), want, 1e-5);
    }
}

#[test]
fn the_worst_plane_says_when_it_breaks() {
    near(plane(0.1, [1.0 / 3.0, 1.0]), 0.552_493_781, 1e-8);
    near(plane(0.1, [0.0, 0.0]), 0.580_229_840, 1e-8);
    near(plane(0.1, [1.0 / 3.0, -1.0]), 0.519_160_448, 1e-8);
    let titanium = BreakRule::Plane {
        friction: 0.0087,
        strength: 711.0,
        flows: 1384.0,
        exponent: 0.082,
    };
    near(titanium.strain([1.0 / 3.0, 1.0], 0.0), 1.251_354_586, 1e-7);
    near(titanium.strain([0.0, 0.0], 0.0), 0.240_677_449, 1e-7);
    near(titanium.strain([1.0 / 3.0, -1.0], 0.0), 1.342_519_418, 1e-7);
}

#[test]
fn points_go_between_pull_shear_and_push() {
    let rule = BreakRule::Points {
        pulled: vec![[0.0, 0.6], [1.0, 0.2]],
        sheared: vec![[0.0, 0.3]],
        pressed: vec![[0.0, 1.0]],
    };
    near(rule.strain([0.5, 1.0], 0.0), 0.4, 1e-12);
    near(rule.strain([0.0, 0.5], 0.0), 0.45, 1e-12);
    near(rule.strain([-0.3, -0.5], 0.0), 0.65, 1e-12);
}

const SHEAR: f64 = 80_000.0;

/// Yields at 500 MPa and never carries more.
fn metal() -> OwnLaw {
    OwnLaw::new(crate::ByDirection {
        moduli: Moduli {
            shear: SHEAR,
            bulk: 170_000.0,
        },
        flow: Flow::Points(vec![[0.0, 500.0]]),
        ratios: [1.0; 6],
    })
}

/// Sheared in steps to a plastic strain `to`: what the law kept, and the
/// work done on it.
fn sheared(law: &Breaking, to: f64, steps: u32, size: f64) -> (Vec<f64>, f64, Vec<f64>) {
    let root = 3f64.sqrt();
    let first = 500.0 / root / SHEAR;
    let mut kept = vec![0.0; law.about().numbers.len()];
    let (mut before, mut last, mut work) = ([0.0; 6], 0.0, 0.0);
    let mut stresses = Vec::new();
    for k in 0..=steps {
        let mut strain = [0.0; 6];
        strain[5] = first + root * to * f64::from(k) / f64::from(steps);
        let mut keeps = kept.clone();
        let own = law
            .answer(&step(strain, before, size), &kept, &mut keeps)
            .unwrap();
        work += 0.5 * (last + own.stress[5]) * (strain[5] - before[5]);
        (kept, before, last) = (keeps, strain, own.stress[5]);
        stresses.push(own.stress[5]);
    }
    (kept, work, stresses)
}

/// In shear eta is 0: 0.255 with the numbers of the aluminium.
#[test]
fn damage_adds_up_share_by_share() {
    let law = Breaking::new(metal(), aluminium()).unwrap();
    let gone = law.about().lets_go.unwrap();
    let (kept, ..) = sheared(&law, 0.1275, 10, 1.0);
    near(kept[gone], 0.5, 1e-9);
    let (kept, ..) = sheared(&law, 0.2551, 40, 1.0);
    assert!(kept[gone] >= 1.0);
    // Found with elements of 2 mm, elements of 1 mm take twice what comes
    // after the neck.
    let fine = Breaking {
        fitted: Some([2.0, 0.055]),
        ..law
    };
    let (kept, ..) = sheared(&fine, 0.2275, 10, 1.0);
    near(kept[gone], 0.2275 / 0.455, 1e-9);
}

/// 20 N/mm for every size of element.
#[test]
fn letting_go_takes_the_energy_of_a_crack() {
    for size in [0.5, 1.0, 2.0] {
        let law = Breaking {
            energy: 20.0,
            ..Breaking::new(metal(), aluminium()).unwrap()
        };
        let whole = sheared(&law, 0.255, 1000, size).1;
        let (kept, work, stress) = sheared(&law, 0.255 + 0.08 / size, 40_000, size);
        near(size * (work - whole), 20.0, 0.02);
        assert_eq!(kept[law.about().lets_go.unwrap()], 1.0);
        assert!(stress[stress.len() - 1] < 0.011 * stress[0]);
    }
}

/// Aluminium warmed by its own work: at a plastic strain of 0.5 it bears
/// 454 MPa, cold 522.
#[test]
fn fast_yielding_warms_and_softens() {
    let law = Heated {
        moduli: Moduli::new(71_700.0, 0.33),
        first: 217.0,
        gain: 405.0,
        exponent: 0.41,
        by_speed: 0.0,
        speed: 1.0,
        softens: 1.1,
        room: 293.0,
        melts: 750.0,
        starts: 293.0,
        share: Heated::SHARE,
        holds: 2.81e-9 * 960e6,
    };
    assert_eq!(law.fault(), None);
    near(law.yields(0.5, 0.0, 0.0), 521.812_466, 1e-8);
    let mut kept = vec![0.0; 8];
    let mut before = [0.0; 6];
    let mut found = None;
    for k in 1..=4000 {
        let mut strain = [0.0; 6];
        strain[5] = 0.9 * f64::from(k) / 4000.0;
        let s = PointStep {
            seconds: 1e-7,
            ..step(strain, before, 1.0)
        };
        let mut keeps = kept.clone();
        let own = law.answer(&s, &kept, &mut keeps).unwrap();
        (kept, before) = (keeps, strain);
        if kept[6] >= 0.5 {
            found = Some((3f64.sqrt() * own.stress[5], 293.0 + kept[7]));
            break;
        }
    }
    let (stress, kelvin) = found.expect("strained so far");
    near(stress, 454.05, 5e-4);
    near(kelvin, 364.45, 5e-4);
}

fn holes() -> Holes {
    let y = |p: f64| 400.0 * (1.0 + 500.0 * p).powf(0.1);
    let fine = (0..=200).map(|k| 1e-5 * f64::from(k));
    let rest = (1..=2000).map(|k| 2e-3 + 1e-3 * f64::from(k));
    Holes {
        moduli: Moduli::new(210_000.0, 0.3),
        flow: Flow::Points(fine.chain(rest).map(|p| [p, y(p)]).collect()),
        surface: [1.5, 1.0, 2.25],
        starts: 0.001,
        born: [0.01, 0.3, 0.1],
        joins: 0.15,
        tears: 0.25,
    }
}

#[test]
fn a_step_with_holes_finds_its_balance() {
    let law = holes();
    assert_eq!(law.fault(), None);
    // An elastic stress of 600 MPa beside a mean of 300.
    let bulk = law.moduli.bulk;
    let one = 600.0 / (3.0 * law.moduli.shear);
    let even = 300.0 / (3.0 * bulk);
    let strain = [
        even + one,
        even - 0.5 * one,
        even - 0.5 * one,
        0.0,
        0.0,
        0.0,
    ];
    let mut keeps = vec![0.0; 9];
    let own = law
        .answer(&step(strain, [0.0; 6], 1.0), &[0.0; 9], &mut keeps)
        .unwrap();
    let mean = trace(&own.stress) / 3.0;
    near(own.stress[0] - own.stress[1], 412.292_288, 1e-5);
    near(mean, 299.596_968, 1e-6);
    near(keeps[6], 7.751_875_16e-4, 1e-5);
    near(keeps[0] + keeps[1] + keeps[2], 2.303_038_62e-6, 1e-4);
    near(0.001 + keeps[7], 1.002_652_35e-3, 1e-5);
}

/// Pulled alike from all sides it holds up to 2.7998 times its yield stress.
#[test]
fn holes_yield_under_an_even_pull() {
    let law = Holes {
        flow: Flow::Points(vec![[0.0, 400.0]]),
        starts: 0.01,
        born: [0.0, 0.3, 0.1],
        ..holes()
    };
    let at = |mean: f64| {
        let of = Sought {
            size: 0.0,
            mean,
            gathered: 0.0,
            holes: 0.01,
        };
        law.off(&of, &[0.0, 0.0, 0.0, 0.01]).1[0]
    };
    let most = 400.0 * 2.799_803_385;
    assert!(at(0.9999 * most) < 0.0 && at(1.0001 * most) > 0.0);
}
