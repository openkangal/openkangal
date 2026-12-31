// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whole film against a script of its own, by the same balance on the same
//! grid, a finer one by another method, and the closed limits.

use super::{share_of_short, Bush, Inlet, Outline};
use crate::{Plain, Warming};
use std::f64::consts::PI;

/// Of the script: 72 nodes round, 9 over the width.
const NODES: [usize; 2] = [72, 5];
const SPEED: f64 = 300.0;

fn near(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() < within * want.abs(), "{got} for {want}");
}

fn bush(width: f64) -> Bush {
    Bush::round(Plain {
        diameter: 50.0,
        width,
        gap: 0.05,
        viscosity: 20.0,
    })
}

/// Loads at which the shaft stands off by 0.6 of the gap: 4811 N at a width of
/// the diameter, 916 N at half of it, where the short theory gives 1193 N.
#[test]
fn a_bush_of_any_width_carries_what_its_film_does() {
    for (width, load, angle) in [
        (5.0, 9.27, 46.36),
        (12.5, 135.96, 46.82),
        (25.0, 915.96, 48.06),
        (50.0, 4810.71, 50.60),
    ] {
        let s = bush(width).on(NODES, load, SPEED).unwrap();
        near(s.reach, 0.6, 2e-3);
        near(s.behind.to_degrees(), angle, 2e-3);
    }
    let s = bush(25.0).on(NODES, 915.96, SPEED).unwrap();
    near(s.pressure, 2.0306, 1e-3);
    near(s.moment, 320.81, 1e-3);
    near(s.flow, 4581.42, 2e-3);
    let short = bush(25.0).size.at(1193.09, SPEED).unwrap();
    near(short.reach, 0.6, 1e-5);
}

/// Nodes closer and closer: another script, with a grid of its own and a film
/// that ends where its pressure does, gives 932.8 N.
#[test]
fn a_finer_film_carries_a_little_more() {
    let e = |nodes| bush(25.0).on(nodes, 930.0, SPEED).unwrap().reach;
    let (usual, fine) = (e(super::USUAL), e(super::FINE));
    near(usual, 0.6, 4e-3);
    near(fine, 0.6, 2e-3);
}

/// What comes in where the oil is fed runs out at the ends.
#[test]
fn no_oil_is_lost() {
    let lobed = Bush {
        outline: Outline::Lobes {
            count: 3,
            preload: 0.5,
            at: 0.0,
        },
        pressure: 0.2,
        long: 0.7,
        ..bush(25.0)
    };
    let below = Bush {
        inlet: Inlet::Both(0.5 * PI),
        pressure: 0.1,
        ..bush(40.0)
    };
    let ring = Bush {
        inlet: Inlet::Round,
        pressure: 0.1,
        ..bush(40.0)
    };
    for own in [bush(25.0), lobed, below, ring] {
        let mut found = super::Loaded::find(&own, NODES, 500.0, SPEED, None).unwrap();
        let [out, fed] = found.balance();
        assert!(out > 0.0);
        near(fed, out, 1e-9);
    }
}

/// The table of the script, turned from the way the shaft stands off to the
/// load as the closed formulas are.
#[test]
fn it_answers_small_motions() {
    let s = bush(25.0).on(NODES, 915.96, SPEED).unwrap();
    let (cos, sin) = (s.behind.cos(), s.behind.sin());
    let k = [[77_496.3, 22_151.6], [-52_536.8, 20_101.6]];
    let c = [[380.601, -136.204], [-136.204, 151.609]];
    let (k, c) = (
        crate::plain::turned(k, cos, sin),
        crate::plain::turned(c, cos, sin),
    );
    for i in 0..2 {
        for j in 0..2 {
            assert!((s.answer.stiffness[i][j] - k[i][j]).abs() < 0.01 * k[0][0]);
            assert!((s.answer.damping[i][j] - c[i][j]).abs() < 0.01 * c[0][0]);
        }
    }
    let [[_, xy], [yx, _]] = s.answer.damping;
    assert!((xy - yx).abs() < 1e-3 * s.answer.damping[0][0]);
}

/// A groove all round makes two bearings of half the width side by side.
#[test]
fn a_ring_groove_parts_the_bearing() {
    let groove = Bush {
        inlet: Inlet::Round,
        pressure: 0.1,
        ..bush(25.0)
    };
    let own = groove.on([72, 9], 1000.0, SPEED).unwrap();
    let whole = bush(25.0).on(NODES, 1000.0, SPEED).unwrap();
    near(own.reach, 0.7863, 2e-3);
    near(whole.reach, 0.6175, 2e-3);
    assert!(own.pressure > 1.3 * whole.pressure);
}

/// Lobes without a preload are a round bush, fed where they meet; with one the
/// free shaft is held stiffly in the middle.
#[test]
fn lobes_hold_a_free_shaft() {
    let lobes = |preload| Bush {
        outline: Outline::Lobes {
            count: 2,
            preload,
            at: 0.0,
        },
        ..bush(25.0)
    };
    let fed = Bush {
        inlet: Inlet::Both(0.5 * PI),
        ..bush(25.0)
    };
    let (a, b) = (
        lobes(0.0).on(NODES, 300.0, SPEED).unwrap(),
        fed.on(NODES, 300.0, SPEED).unwrap(),
    );
    near(a.reach, b.reach, 1e-6);
    let stiff = |s: &crate::PlainState| s.answer.stiffness[0][0];
    let (loose, held) = (
        lobes(0.0).on(NODES, 5.0, SPEED).unwrap(),
        lobes(0.5).on(NODES, 5.0, SPEED).unwrap(),
    );
    assert!(stiff(&held) > 2.0 * stiff(&loose).abs());
}

/// Oil of 46 and 6.8 mm²/s that comes in at 40 °C, under 900 N.
#[test]
fn the_oil_warms_and_thins() {
    let oil = Warming {
        thickness: [46.0, 6.8],
        enters: 40.0,
        share: 1.0,
    };
    let w = bush(25.0).warm_on([36, 4], 900.0, SPEED, &oil).unwrap();
    near(w.film, 49.19, 2e-3);
    near(w.viscosity, 26.66, 5e-3);
    near(w.state.reach, 0.5402, 5e-3);
    near(w.state.moment, 410.45, 5e-3);
    near(w.state.flow, 3896.0, 5e-3);
}

/// A ring that circles close to the middle: `3/x² (1 - tanh x / x)` of the
/// short film, x its length over its diameter.
#[test]
fn a_long_squeezed_film_damps_less_than_the_short_theory_says() {
    for x in [0.1_f64, 0.5, 1.0] {
        let want = 3.0 / (x * x) * (1.0 - x.tanh() / x);
        for whole in [false, true] {
            near(share_of_short(x, 0.0, whole)[1], want, 0.01);
        }
    }
    let [k, c] = share_of_short(1e-3, 0.5, false);
    near(k, 1.0, 1e-3);
    near(c, 1.0, 1e-3);
}

#[test]
fn what_cannot_be_is_refused() {
    let own = |b: Bush| b.at(500.0, SPEED).is_err();
    assert!(own(Bush {
        long: 0.0,
        ..bush(25.0)
    }));
    assert!(own(Bush {
        inlet: Inlet::Round,
        ..bush(25.0)
    }));
    assert!(own(Bush {
        pressure: -1.0,
        ..bush(25.0)
    }));
    assert!(bush(25.0).at(1e12, SPEED).is_err());
    assert!(bush(25.0).at(500.0, 0.0).is_err());
}
