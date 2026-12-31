// SPDX-License-Identifier: AGPL-3.0-or-later
//! Beams that give way sideways, and struts that bow and twist at once, against
//! the formulas of Timoshenko and Vlasov.

use glam::DVec3;
use kangal_shell::*;
use std::f64::consts::PI;

const YOUNG: f64 = 210_000.0;
const SHEAR: f64 = YOUNG / 2.6;
const ALL: [usize; 6] = [X, Y, Z, TURN_X, TURN_Y, TURN_Z];
const CELLS: u32 = 12;

/// A beam along x in `CELLS` pieces whose points lie `offset` before its
/// centroids.
fn beam(section: Section, length: f64, offset: [f64; 2], warp: [Warp; 2]) -> Model {
    let mut m = Model {
        bars: vec![Bar::new(section, &Ply::even(YOUNG, 0.3, 0.0))],
        ..Model::default()
    };
    for n in 0..=CELLS {
        m.points
            .push(DVec3::X * (length * f64::from(n) / f64::from(CELLS)));
    }
    for n in 0..CELLS {
        let end = |at: u32, own: Warp| if n == at { own } else { Warp::On };
        m.beams.push(Beam {
            ends: [n, n + 1],
            bar: 0,
            up: DVec3::Z,
            offset,
            warp: [end(0, warp[0]), end(CELLS - 1, warp[1])],
        });
    }
    m
}

/// Held upright at both ends, free to turn.
fn forked(m: &mut Model) {
    m.hold(0, &[X, Y, Z, TURN_X]);
    m.hold(CELLS, &[Y, Z, TURN_X]);
}

fn at(point: u32, force: DVec3, moment: DVec3) -> Load {
    Load::Force {
        place: Place::Point(point),
        force,
        moment,
    }
}

fn factor(m: &Model, loads: &[Load]) -> f64 {
    let b = m.buckle(loads, 1, &|| false).unwrap();
    assert!(b.complete && b.modes[0].remainder < 1e-4);
    b.modes[0].factor
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    println!("{what}: {got:.6} for {want:.6}");
    assert!((got / want - 1.0).abs() < off, "{what}: {got} for {want}");
}

/// Narrow bars, whose warping counts for nothing; each load over
/// `√(E I G J) / L²`.
#[test]
fn a_narrow_bar_gives_way_sideways() {
    let long = 3000.0;
    let bar = Profile::Bar {
        height: 200.0,
        width: 10.0,
    };
    let s = bar.section().unwrap();
    let ratio = (YOUNG * s.second[0] / (SHEAR * s.twist)).sqrt();
    let by = SHEAR * s.twist * ratio / (long * long);
    let make = |offset| beam(s.clone(), long, offset, [Warp::Free; 2]);
    let down = |point| at(point, DVec3::Z * -1000.0, DVec3::ZERO);
    let even: Vec<Load> = (0..CELLS as usize)
        .map(|beam| Load::OnBeam {
            beam,
            force: DVec3::NEG_Z,
        })
        .collect();

    let mut held = make([0.0; 2]);
    held.hold(0, &ALL);
    let tip = factor(&held, &[down(CELLS)]) * 1000.0 / by;
    near("a cantilever with a force at its end", tip, 4.013, 0.01);
    near(
        "a cantilever under an even load",
        factor(&held, &even) * long / by,
        12.85,
        0.01,
    );

    let mut both = make([0.0; 2]);
    forked(&mut both);
    let middle = factor(&both, &[down(CELLS / 2)]) * 1000.0 / by;
    near("a force in the middle", middle, 16.94, 0.01);
    near(
        "an even load between two supports",
        factor(&both, &even) * long / by,
        28.3,
        0.01,
    );
    // The force on the upper edge pushes it over earlier.
    let mut above = make([0.0, -100.0]);
    forked(&mut above);
    let want = 16.94 * (1.0 - 1.74 * 100.0 / long * ratio);
    let high = factor(&above, &[down(CELLS / 2)]) * 1000.0 / by;
    near("a force on top", high, want, 0.01);
}

/// `M = π / L √(E I (G J + E Iw π² / L²))`.
#[test]
fn a_rolled_beam_gives_way_sideways() {
    let long = 3000.0;
    let i = Profile::I {
        height: 200.0,
        width: 100.0,
        web: 5.6,
        flange: 8.5,
        round: 12.0,
    };
    let s = i.section().unwrap();
    let mut m = beam(s.clone(), long, [0.0; 2], [Warp::Free; 2]);
    forked(&mut m);
    let bend = [
        at(0, DVec3::ZERO, DVec3::Y * 1e6),
        at(CELLS, DVec3::ZERO, DVec3::Y * -1e6),
    ];
    let want = hand::sideways_buckling(
        YOUNG * s.second[0],
        SHEAR * s.twist,
        YOUNG * s.warping,
        long,
    );
    // Shear, which the formula leaves out, takes a little.
    near("an even moment", factor(&m, &bend) * 1e6, want, 0.01);
}

/// A channel pressed through its centroid bows and twists before it bows alone:
/// `k P² - (Py + Pt) P + Py Pt = 0`, `k = 1 - (c / r)²`.
#[test]
fn a_channel_bows_and_twists_at_once() {
    let long = 1500.0;
    let u = Profile::U {
        height: 102.0,
        width: 51.0,
        web: 2.0,
        flange: 2.0,
        round: 0.0,
    };
    let s = u.section().unwrap();
    let c = s.shear_centre[0];
    let r2 = (s.second[0] + s.second[1]) / s.area + c * c;
    let k = (PI / long).powi(2) * YOUNG;
    let (bow, twist) = (k * s.second[1], (SHEAR * s.twist + k * s.warping) / r2);
    let share = 1.0 - c * c / r2;
    let sum = bow + twist;
    let want = (sum - (sum * sum - 4.0 * share * bow * twist).sqrt()) / (2.0 * share);
    assert!(want < 0.8 * k * s.second[0], "it bows about its weak axis");
    let mut m = beam(s.clone(), long, [0.0; 2], [Warp::Free; 2]);
    forked(&mut m);
    let press = |arm: f64| {
        let force = DVec3::NEG_X;
        let moment = DVec3::Y * arm;
        [
            at(CELLS, force, moment.cross(force)),
            at(0, DVec3::ZERO, -moment.cross(force)),
        ]
    };
    near("a strut", factor(&m, &press(0.0)), want, 0.01);
    // The same with the points beside the centroids: nothing changes.
    let mut aside = beam(s, long, [12.5, 0.0], [Warp::Free; 2]);
    forked(&mut aside);
    let own = factor(&aside, &press(12.5));
    near("seen from beside it", own, factor(&m, &press(0.0)), 1e-6);
}

/// The bimoment of a cantilever that is twisted at its free end:
/// `T / k tanh(k L)` at the wall, and the stress in the flanges from it.
#[test]
fn a_held_end_bends_the_flanges() {
    let long = 800.0;
    let i = Profile::I {
        height: 200.0,
        width: 100.0,
        web: 5.6,
        flange: 8.5,
        round: 0.0,
    };
    let s = i.section().unwrap();
    let torque = 5e5;
    let k = (SHEAR * s.twist / (YOUNG * s.warping)).sqrt();
    for pieces in [1, CELLS] {
        let mut m = beam(s.clone(), long, [0.0; 2], [Warp::Flat, Warp::Free]);
        if pieces == 1 {
            m.points = vec![DVec3::ZERO, DVec3::X * long];
            m.beams.truncate(1);
            m.beams[0].warp = [Warp::Flat, Warp::Free];
        }
        m.hold(0, &ALL);
        let twist = at(pieces, DVec3::ZERO, DVec3::X * torque);
        let r = m.rest(&[vec![twist]], &|| false).unwrap().remove(0);
        let turned = r.at(Place::Point(pieces)).unwrap()[1].x;
        let (u, stiff) = (k * long, SHEAR * s.twist);
        let want = torque / (stiff * k) * (u - u.tanh());
        near("the turn", turned, want, 1e-9);
        let [bimoment, bent] = r.beams[0].warping(0.0);
        near("the bimoment", bimoment.abs(), torque / k * u.tanh(), 1e-9);
        // At the wall the flanges carry all of the torque.
        near("their torque", bent, torque, 1e-9);
        let most = r.beams[0].on_outline(&s, 0.0);
        let most = most.iter().fold(0.0f64, |m, s| m.max(*s));
        let want = bimoment.abs() / s.warping * 50.0 * 0.5 * 191.5;
        near("the stress", most, want, 1e-9);
        assert!(r.beams.last().unwrap().warping(1.0)[0].abs() < 1e-6 * bimoment.abs());
    }
}
