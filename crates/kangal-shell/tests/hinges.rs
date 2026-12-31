// SPDX-License-Identifier: AGPL-3.0-or-later
//! Beams with ends that are let go, against the formulas for beams.

use glam::DVec3;
use kangal_shell::*;

const YOUNG: f64 = 210_000.0;
const ALL: [usize; 6] = [X, Y, Z, TURN_X, TURN_Y, TURN_Z];

/// 10 wide and 20 high, 1000 long, from two beams along x that meet in the middle.
/// The second one hangs on the first by `lets`.
fn bar(lets: Vec<Let>) -> Model {
    let section = Profile::Bar {
        height: 20.0,
        width: 10.0,
    };
    let steel = Ply::even(YOUNG, 0.3, 7.85e-9);
    let beam = |ends| Beam {
        ends,
        bar: 0,
        up: DVec3::Z,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    };
    let middle = DVec3::X * 500.0;
    let mut m = Model {
        points: vec![DVec3::ZERO, middle, middle, DVec3::X * 1000.0, DVec3::ZERO],
        bars: vec![Bar::new(section.section().unwrap(), &steel)],
        beams: vec![beam([0, 1]), beam([2, 3])],
        hinges: vec![Hinge {
            point: 2,
            on: 1,
            own: 4,
            lets,
        }],
        ..Model::default()
    };
    m.hold(0, &ALL);
    m
}

fn about(along: DVec3, stiffness: f64) -> Vec<Let> {
    vec![Let {
        turn: true,
        along,
        stiffness,
    }]
}

fn push(point: u32) -> Vec<Load> {
    vec![Load::Force {
        place: Place::Point(point),
        force: DVec3::NEG_Z * 1000.0,
        moment: DVec3::ZERO,
    }]
}

#[track_caller]
fn close(a: f64, b: f64, part: f64) {
    assert!((a / b - 1.0).abs() < part, "{a} for {b}");
}

/// Both ends held, 1000 N in the middle. By hand with `a = 500`: `P a³ / (6 E I) + P
/// a / (2 k G A)` with a hinge there; a spring in it lies between that and the
/// whole bar.
#[test]
fn a_hinge_in_the_middle_of_a_held_bar() {
    let bending = YOUNG * 10.0 * 8000.0 / 12.0;
    for (spring, sag) in [
        (0.0, 14.899_523_8),
        (0.1, 13.039_405),
        (1.0, 7.459_048),
        (10.0, 4.270_272),
        (1000.0, 3.744_387),
    ] {
        let mut m = bar(about(DVec3::Y, spring * bending / 500.0));
        m.hold(3, &ALL);
        let r = m.rest(&[push(1)], &|| false).unwrap().remove(0);
        close(-r.at(Place::Point(1)).unwrap()[0].z, sag, 1e-5);
        // Both ends of the joint are at one place.
        let [one, two] = [1, 2].map(|p| r.at(Place::Point(p)).unwrap()[0]);
        assert!((one - two).length() < 1e-9);
        close(r.support.z, 1000.0, 1e-9);
        if spring == 0.0 {
            close(r.beams[0].moment(0.0)[1].abs(), 250_000.0, 1e-6);
            assert!(r.beams[0].moment(1.0)[1].abs() < 1e-3);
        }
    }
}

/// A slide passes no force along it, a ball none of the moments.
#[test]
fn what_is_let_go_carries_nothing() {
    let slide = vec![Let {
        turn: false,
        along: DVec3::X,
        stiffness: 0.0,
    }];
    let mut m = bar(slide);
    m.hold(3, &ALL);
    let pull = vec![Load::Force {
        place: Place::Point(1),
        force: DVec3::X * 1000.0,
        moment: DVec3::ZERO,
    }];
    let r = m.rest(&[pull], &|| false).unwrap().remove(0);
    close(r.beams[0].tension, 1000.0, 1e-9);
    assert!(r.beams[1].tension.abs() < 1e-6);
    // A free turn that is not along an axis of the model.
    let mut m = bar(about(DVec3::new(0.0, 0.6, 0.8), 0.0));
    m.hold(3, &ALL);
    let r = m.rest(&[push(1)], &|| false).unwrap().remove(0);
    let sag = -r.at(Place::Point(1)).unwrap()[0].z;
    assert!(sag > 3.74 && sag < 14.89, "{sag}");
}

/// A bar that nothing holds behind the hinge falls.
#[test]
fn a_loose_end_is_refused() {
    let m = bar(about(DVec3::Y, 0.0));
    let r = m.rest(&[push(3)], &|| false);
    assert_eq!(r.unwrap_err(), ShellError::NotHeld);
}

/// Held at one end and pinned at the other the bar swings at `15.418 √(EI/(m L⁴))`,
/// whether the pin is a support or a hinge on a support.
#[test]
fn a_pinned_bar_swings_as_in_books() {
    let section = Profile::Bar {
        height: 20.0,
        width: 10.0,
    };
    let section = section.section().unwrap();
    let steel = Ply::even(YOUNG, 0.3, 7.85e-9);
    let count = 16u32;
    let mut m = Model {
        points: (0..=count)
            .map(|k| DVec3::X * (1000.0 * f64::from(k) / f64::from(count)))
            .collect(),
        bars: vec![Bar::new(section, &steel)],
        ..Model::default()
    };
    // The end, what it is joined to, and its amounts.
    let end = DVec3::X * 1000.0;
    m.points.extend([end, DVec3::ZERO]);
    m.beams = (0..count)
        .map(|k| Beam {
            ends: [k, k + 1],
            bar: 0,
            up: DVec3::Z,
            offset: [0.0; 2],
            warp: [Warp::Free; 2],
        })
        .collect();
    m.hinges = vec![Hinge {
        point: count,
        on: count + 1,
        own: count + 2,
        lets: about(DVec3::Z, 0.0),
    }];
    m.hold(0, &ALL);
    m.hold(count + 1, &ALL);
    let found = m.vibrate(1, &|| false).unwrap();
    let along = 7.85e-9 * 200.0;
    let want = 15.418 * (YOUNG * 20.0 * 1000.0 / 12.0 / along).sqrt() / 1e6;
    close(
        found.modes[0].frequency * std::f64::consts::TAU,
        want,
        0.003,
    );
}
