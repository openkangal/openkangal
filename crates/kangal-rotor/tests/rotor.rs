// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotors against closed forms and a published one
//! (docs/design/rotor-dynamics.md).

use kangal_response::{hand, never};
use kangal_rotor::*;
use std::f64::consts::{PI, TAU};

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    println!(
        "on {what}: {got:.6e}, wanted {want:.6e}, off {:.2e}",
        got / want - 1.0
    );
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

const RPM: f64 = TAU / 60.0;

/// H. D. Nelson and J. M. McVaugh, The Dynamics of Rotor-Bearing Systems Using
/// Finite Elements, Journal of Engineering for Industry 98 (1976): a stepped
/// shaft of 18 pieces (radii in cm) with one disc on two even bearings. SI units; the paper
/// has no shear in its beams. Material, bearings and all critical speeds agree
/// with public pages that quote the paper; the table of the pieces was not
/// found in the open and is checked only through the speeds.
fn published() -> Rotor {
    let places = [
        0.0, 1.27, 5.08, 7.62, 8.89, 10.16, 10.67, 11.43, 12.70, 13.46, 16.51, 19.05, 22.86, 26.67,
        28.70, 30.48, 31.50, 34.54, 35.50,
    ];
    let outer = [
        0.51, 1.02, 0.76, 2.03, 2.03, 3.30, 3.30, 2.54, 2.54, 1.27, 1.27, 1.52, 1.52, 1.27, 1.27,
        3.81, 2.03, 2.03,
    ];
    let inner = |gap: usize| match gap {
        6 => 1.52,
        7 => 1.78,
        17 => 1.52,
        _ => 0.0,
    };
    let piece = |(gap, outer): (usize, &f64)| ShaftPiece {
        gap,
        outer: 2.0 * outer / 100.0,
        inner: 2.0 * inner(gap) / 100.0,
        young: 2.078e11,
        poisson: 0.3,
        density: 7806.0,
        loss_time: 0.0,
    };
    Rotor {
        stations: places.iter().map(|z| z / 100.0).collect(),
        shaft: outer.iter().enumerate().map(piece).collect(),
        discs: vec![Disc {
            station: 4,
            mass: 1.401,
            polar: 0.002,
            diametral: 0.00136,
        }],
        bearings: vec![
            Bearing::even(10, 4.378e7, 0.0),
            Bearing::even(14, 4.378e7, 0.0),
        ],
        housing: None,
        without_shear: true,
    }
}

/// The speeds at which it whirls as often as it turns, twice, four times and
/// half as often.
#[test]
fn the_published_rotor_has_its_published_critical_speeds() {
    let rotor = published();
    let speeds: Vec<f64> = (0..=40).map(|i| 3000.0 * f64::from(i) * RPM).collect();
    let found = rotor
        .campbell(&speeds, 8, &[1.0, 2.0, 4.0, 0.5], &never)
        .unwrap();
    assert!(found.remainder < 1e-7, "error: {}", found.remainder);
    assert_eq!(found.stable_up_to, None);
    // Times the order: how fast it whirls, rpm.
    for (order, want) in [
        (
            1.0,
            vec![15_470.0, 17_159.0, 46_612.0, 49_983.0, 64_752.0, 96_547.0],
        ),
        (
            2.0,
            vec![15_858.0, 16_700.0, 47_520.0, 49_204.0, 69_640.0, 85_552.0],
        ),
        (
            4.0,
            vec![16_060.0, 16_480.8, 47_957.0, 48_800.0, 72_737.0, 80_649.0],
        ),
        (0.5, vec![14_758.0, 18_148.0, 44_695.0, 51_430.0, 58_424.0]),
    ] {
        let own: Vec<&Critical> = found
            .criticals
            .iter()
            .filter(|c| c.order == order)
            .collect();
        for (i, want) in want.iter().enumerate() {
            let what = format!("whirl {i} at order {order}");
            // The paper gives lengths to 0.1 mm and the inertia of the disc to
            // 2.5 %: together up to 0.8 % in the first five and 1.5 % in the
            // sixth, 0.3 and 0.65 % as a root of squares.
            let off = if i < 5 { 0.005 } else { 0.01 };
            near(&what, own[i].speed * order / RPM, *want, off);
            // Against the turning and with it, by turns.
            let sense = if i % 2 == 0 { -1.0 } else { 1.0 };
            near("its sense", own[i].sense, sense, 1e-6);
        }
    }
}

/// A light shaft with one disc in the middle: the rotor of Jeffcott.
fn simple(damping: f64) -> (Rotor, f64) {
    let (length, d, mass, bearing) = (400.0, 10.0, 0.002, 5000.0);
    let count = 9;
    let rotor = Rotor {
        stations: (0..count)
            .map(|i| length * i as f64 / (count - 1) as f64)
            .collect(),
        shaft: (0..count - 1)
            .map(|gap| ShaftPiece {
                gap,
                outer: d,
                inner: 0.0,
                young: 210_000.0,
                poisson: 0.3,
                density: 1e-14,
                loss_time: 0.0,
            })
            .collect(),
        discs: vec![Disc {
            station: 4,
            mass,
            polar: 0.0,
            diametral: 1e-6,
        }],
        bearings: vec![
            Bearing::even(0, bearing, damping),
            Bearing::even(8, bearing, damping),
        ],
        housing: None,
        without_shear: true,
    };
    let bending = 210_000.0 * PI * d.powi(4) / 64.0;
    let critical = hand::simple_rotor(bending, length, length / 2.0, mass, bearing);
    (rotor, critical)
}

#[test]
fn the_simple_rotor_and_its_unbalance() {
    let (rotor, critical) = simple(0.0);
    let speeds: Vec<f64> = (0..5).map(|i| 0.5 * critical * f64::from(i)).collect();
    let found = rotor.campbell(&speeds, 2, &[1.0], &never).unwrap();
    // Exactly on a speed of the list, and still found once for each sense.
    let own: Vec<f64> = found.criticals.iter().map(|c| c.speed).collect();
    assert_eq!(own.len(), 2, "error: {own:?}");
    near("the critical speed", own[0], critical, 1e-6);
    let off = 0.01;
    let u = [Unbalance {
        station: 4,
        moment: 0.002 * off,
        angle: 0.0,
    }];
    let ratios = [0.5, 0.9, 1.5, 6.0];
    let speeds = ratios.map(|r| r * critical);
    for (r, w) in ratios
        .iter()
        .zip(rotor.unbalance(&speeds, &u, &never).unwrap())
    {
        let o = w.orbits[4];
        near("the whirl", o.major, hand::unbalance(off, *r, 0.0), 1e-5);
        near("a circle with the turning", o.minor, o.major, 1e-9);
        assert!(w.remainder < 1e-9);
        // The bearings carry what the shaft does.
        let force = 0.002 * critical.powi(2) * o.major;
        near("on a bearing", w.bearing_forces[0], force / 2.0, 1e-5);
    }
}

/// Bearings a thousand times as stiff from a tenth of the critical speed on, all of it
/// before the second speed of the list: the motion is not lost on the way.
#[test]
fn a_motion_is_followed_while_the_bearings_stiffen() {
    let (mut rotor, critical) = simple(0.0);
    for b in &mut rotor.bearings {
        let mut fast = b.points[0];
        fast.speed = 0.1 * critical;
        for k in b.points[0].stiffness.iter_mut().flatten() {
            *k /= 1000.0;
        }
        b.points.push(fast);
    }
    let speeds: Vec<f64> = (0..5).map(|i| 0.4 * critical * f64::from(i)).collect();
    let found = rotor.campbell(&speeds, 2, &[1.0], &never).unwrap();
    assert_eq!(found.criticals.len(), 2, "error: {:?}", found.criticals);
    near(
        "the critical speed",
        found.criticals[0].speed,
        critical,
        1e-6,
    );
}

/// Damping in the bearings holds the whirl at bay at the critical speed; the
/// phase there is a quarter of a turn.
#[test]
fn damped_bearings_limit_the_whirl() {
    let (rotor, critical) = simple(0.8);
    let speeds: Vec<f64> = (1..=300).map(|i| 0.01 * critical * f64::from(i)).collect();
    let off = 0.01;
    let u = [Unbalance {
        station: 4,
        moment: 0.002 * off,
        angle: 0.0,
    }];
    let run = rotor.unbalance(&speeds, &u, &never).unwrap();
    let top = (run.iter()).max_by(|a, b| a.orbits[4].major.total_cmp(&b.orbits[4].major));
    let top = top.unwrap();
    let coarse: Vec<f64> = (0..=10).map(|i| 0.3 * critical * f64::from(i)).collect();
    let c = rotor.campbell(&coarse, 2, &[1.0], &never).unwrap();
    let c = c
        .criticals
        .iter()
        .find(|c| c.is_driven_by_unbalance())
        .unwrap();
    near("where the peak is", top.speed, c.speed, 0.011);
    near(
        "how high",
        top.orbits[4].major / off,
        1.0 / (2.0 * c.damping_ratio),
        0.02,
    );
    assert!(run.iter().all(|w| w.orbits[4].major <= top.orbits[4].major));
}

/// The damping of the material drives the whirl above the critical speed;
/// that of the bearings (`ze`) moves the border to `w (1 + ze / zi)`.
#[test]
fn a_shaft_with_inner_damping_is_not_stable_at_all_speeds() {
    let (mut rotor, critical) = simple(0.0);
    // Stiff bearings: all the strain is in the shaft.
    rotor.bearings = vec![Bearing::even(0, 1e8, 0.0), Bearing::even(8, 1e8, 0.0)];
    let _ = critical;
    let stiff = rotor.whirls(0.0, 1).unwrap()[0].omega;
    let inner = 0.01;
    for p in &mut rotor.shaft {
        p.loss_time = 2.0 * inner / stiff;
    }
    let speeds: Vec<f64> = (0..=8).map(|i| 0.37 * stiff * f64::from(i)).collect();
    let border = rotor
        .campbell(&speeds, 2, &[1.0], &never)
        .unwrap()
        .stable_up_to;
    near("the border", border.unwrap(), stiff, 1e-3);
    // A damper to the ground at the disc.
    rotor
        .bearings
        .push(Bearing::even(4, 0.0, 2.0 * 0.004 * stiff * 0.002));
    let border = rotor
        .campbell(&speeds, 2, &[1.0], &never)
        .unwrap()
        .stable_up_to;
    near(
        "the border with a damper",
        border.unwrap(),
        1.4 * stiff,
        2e-3,
    );
}

/// An overhung disc on uneven bearings: ellipses, and against the turning
/// between the two critical speeds.
#[test]
fn uneven_bearings_make_ellipses() {
    let mut rotor = published();
    for b in &mut rotor.bearings {
        b.points[0].stiffness = [[4.378e7, 0.0], [0.0, 2.0e7]];
    }
    let speeds: Vec<f64> = (0..=20).map(|i| 1500.0 * f64::from(i) * RPM).collect();
    let c = rotor.campbell(&speeds, 4, &[1.0], &never).unwrap();
    assert!(c.criticals.len() >= 2 && c.criticals.iter().all(|c| c.is_driven_by_unbalance()));
    let middle = 0.5 * (c.criticals[0].speed + c.criticals[1].speed);
    let u = [Unbalance {
        station: 4,
        moment: 1e-5,
        angle: 0.3,
    }];
    let run = rotor
        .unbalance(&[0.5 * c.criticals[0].speed, middle], &u, &never)
        .unwrap();
    let orbit = |i: usize| run[i].orbits[4];
    assert!(orbit(0).minor > 0.0 && orbit(0).minor < orbit(0).major);
    assert!(orbit(1).minor < 0.0, "error: {:?}", orbit(1));
}

#[test]
fn what_is_no_rotor_is_refused() {
    let mut loose = published();
    loose.bearings.pop();
    assert_eq!(loose.whirls(10.0, 2).unwrap_err(), RotorError::NotHeld);
    let mut gap = published();
    gap.shaft.remove(7);
    assert_eq!(gap.whirls(10.0, 2).unwrap_err(), RotorError::Gap(7));
    near(
        "an offset of G 2.5 at 102000 rpm, mm",
        permitted_offset(2.5, 102_000.0 * RPM),
        2.3405e-4,
        1e-3,
    );
}

/// 13 vanes beside 12 blades push with one nodal diameter, whatever the
/// speed; a mode with two is left alone.
#[test]
fn vanes_drive_only_the_modes_that_fit() {
    for (order, blades, want) in [
        (13, 12, 1),
        (11, 12, 1),
        (6, 12, 6),
        (24, 12, 0),
        (8, 11, 3),
    ] {
        assert_eq!(
            driven_diameter(order, blades),
            want,
            "error: {order} {blades}"
        );
    }
    let running = 1000.0 * TAU;
    let line = |h, f0: f64, f1: f64| DiameterLine::through(h, 1, [(0.0, f0), (running, f1)]);
    let lines = [line(1, 12_000.0, 12_100.0), line(2, 13_000.0, 13_000.0)];
    near("the line itself", lines[0].at(running), 12_100.0, 1e-12);
    let found = interferences(&lines, 12, &[13], 1, running, 0.2);
    assert_eq!(found.len(), 1);
    let speed = found[0].speed;
    near(
        "where they meet",
        13.0 * speed / TAU,
        lines[0].at(speed),
        1e-12,
    );
    assert!(found[0].margin < 0.0 && found[0].line == 0);
}
