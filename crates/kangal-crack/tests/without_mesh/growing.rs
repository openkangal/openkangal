// SPDX-License-Identifier: AGPL-3.0-or-later
//! Growth under repeated load.

use super::{long, near, ENDLESS};
use kangal_crack::growth::{grow, Block, End, Growing, Law, Rate, Slowing, Threshold};
use kangal_crack::{Case, Crack, Limit, Shape, Stress, Wall};
use std::f64::consts::PI;

/// Steel in air as rules for welds print it: 1.65e-11 m per cycle at
/// 1 MPa·√m, exponent 3.
fn steel() -> Law {
    Law::paris(1.65e-11, 3.0)
}

fn long_case() -> Case {
    Case {
        crack: long(2.0),
        wall: ENDLESS,
        stress: Stress::even(100.0),
        limit: Limit {
            toughness: 2000.0,
            strength: None,
        },
    }
}

/// The same law in the other usual units: 5.21e-13 for N and mm.
#[test]
fn units_of_the_law() {
    near(Law::factor_from_metres(1.65e-11, 3.0), 5.21e-13, 2e-3);
}

/// The integral of the law for a crack in a wide plate:
/// `N = 2 (a0^-1/2 - a1^-1/2) / (C s³ pi^3/2)`.
#[test]
fn a_long_crack_against_the_integral() {
    let case = long_case();
    let out = grow(&case, &Growing::steady(steel(), 0.0)).unwrap();
    assert_eq!(out.end, End::Breaks);
    let last: f64 = (2000.0_f64 / 100.0).powi(2) / PI;
    near(out.last().unwrap().crack.length, last, 1e-6);
    let factor = Law::factor_from_metres(1.65e-11, 3.0) * 1e6 * PI.powf(1.5);
    let expected = 2.0 * (2.0_f64.powf(-0.5) - last.powf(-0.5)) / factor;
    near(out.life().unwrap(), expected, 1e-6);
}

#[test]
fn small_cycles_do_nothing() {
    let mut law = steel();
    // At a ratio of 0.25 the line is half way: 118 MPa·√mm.
    law.threshold = Threshold {
        at_zero: 171.0,
        least: 65.0,
    };
    near(law.threshold.at(0.25), 118.0, 1e-9);
    near(law.threshold.at(-1.0), 171.0, 1e-9);
    near(law.threshold.at(0.8), 65.0, 1e-9);
    let mut case = long_case();
    // K = 25 MPa·√mm.
    case.stress = Stress::even(10.0);
    let out = grow(&case, &Growing::steady(law, 0.0)).unwrap();
    assert_eq!((out.end, out.life()), (End::Rests, None));
}

/// Pressing a crack shut does not make it grow, unless something else holds
/// it open.
#[test]
fn only_the_open_part_counts() {
    let life = |law, ratio| {
        let out = grow(&long_case(), &Growing::steady(law, ratio)).unwrap();
        out.life().unwrap()
    };
    let whole = Law {
        counts_closing: true,
        ..steel()
    };
    near(life(steel(), -1.0), life(steel(), 0.0), 1e-9);
    near(life(whole, -1.0), life(steel(), 0.0) / 8.0, 1e-9);
    near(life(steel(), 0.5), 8.0 * life(steel(), 0.0), 1e-9);
}

#[test]
fn forman_is_faster_near_the_toughness() {
    let of = |rate: Rate, k: f64| {
        Law {
            rate,
            threshold: Threshold::default(),
            counts_closing: false,
        }
        .growth(k, 0.0)
    };
    let forman = Rate::Forman {
        factor: 1e-9,
        exponent: 3.0,
        toughness: 1000.0,
    };
    near(of(forman, 500.0), 1e-9 * 1.25e8 / 500.0, 1e-12);
    assert_eq!(of(forman, 1000.0), f64::INFINITY);
}

/// Two blocks one after the other use the crack up as both together.
#[test]
fn blocks_add_up() {
    let small = Block {
        most: 0.5,
        ratio: 0.0,
        cycles: 1000.0,
    };
    let large = Block {
        most: 1.0,
        ratio: 0.0,
        cycles: 10.0,
    };
    let life = |blocks| {
        let growing = Growing {
            blocks,
            ..Growing::steady(steel(), 0.0)
        };
        grow(&long_case(), &growing).unwrap().life().unwrap()
    };
    // The largest load says when it breaks, so the small ones run with it.
    let alone = life(vec![large]);
    // 1000 at half the stress do the work of 125 whole ones.
    near(life(vec![small, large]), alone * 10.0 / 135.0, 1e-6);
}

/// The small cycles stay in the zone of the large one before them, four
/// times as wide as their own: they do `(1/4)^m` of their work (Wheeler).
#[test]
fn a_large_cycle_slows_the_small_ones() {
    let of = |most, cycles| Block {
        most,
        ratio: 0.0,
        cycles,
    };
    let life = |slowing| {
        let growing = Growing {
            blocks: vec![of(1.0, 1.0), of(0.5, 100.0)],
            slowing,
            ..Growing::steady(steel(), 0.0)
        };
        grow(&long_case(), &growing).unwrap().life().unwrap()
    };
    let slowed = life(Some(Slowing {
        exponent: 1.5,
        yields: 355.0,
    }));
    // 100 at half the stress do the work of 12.5 whole ones, or an eighth.
    near(slowed / life(None), 13.5 / (1.0 + 12.5 / 8.0), 0.01);
}

#[test]
fn it_is_followed_no_longer_than_asked() {
    let growing = Growing {
        until: Some(1e4),
        ..Growing::steady(steel(), 0.0)
    };
    let out = grow(&long_case(), &growing).unwrap();
    assert_eq!(out.end, End::Lasts);
    near(out.last().unwrap().repeats, 1e4, 1e-6);
}

/// A half ellipse in a pulled wall goes through it and then on as a straight
/// crack; on its way its size only grows.
#[test]
fn through_the_wall_and_on() {
    let case = Case {
        crack: Crack::new(Shape::Surface, 1.0, 5.0),
        wall: Wall {
            thickness: 10.0,
            width: 300.0,
            hole: 0.0,
        },
        stress: Stress::even(120.0),
        limit: Limit {
            toughness: 2000.0,
            strength: None,
        },
    };
    let out = grow(&case, &Growing::steady(steel(), 0.0)).unwrap();
    let through = out.through.expect("it goes through");
    assert!(through > 0.0 && through < out.life().unwrap());
    assert_eq!(out.last().unwrap().crack.shape, Shape::Through);
    for w in out.moments.windows(2) {
        assert!(w[1].repeats >= w[0].repeats);
        assert!(w[1].crack.length >= w[0].crack.length);
    }
    // A long shallow crack grows deeper faster than longer.
    let at_wall = out.moments.iter().rfind(|m| m.crack.shape.is_curved());
    let c = at_wall.unwrap().crack;
    assert!(c.depth / c.length > 0.4, "{c:?}");
}
