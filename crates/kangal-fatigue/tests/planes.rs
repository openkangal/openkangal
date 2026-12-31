// SPDX-License-Identifier: AGPL-3.0-or-later
//! The safety on searched planes, where another plane wins with larger loads,
//! and what is said beside a stress of one number
//! (docs/design/fatigue.md, "Which stress").

use glam::{DMat3, DQuat, DVec3};
use kangal_fatigue::*;

type Tensor = [f64; 6];

/// 200 MPa at a million cycles, nothing below; 600 MPa tensile.
fn metal(slope: f64) -> StressLife {
    let curve = SnCurve::slope(200.0, 1e6, slope, None).unwrap();
    StressLife {
        mean: MeanStress::Goodman,
        ..StressLife::new(curve, Some(600.0), None)
    }
}

/// The first case comes once in a repeat, the second a hundred thousand times.
fn rare_and_often() -> Loading {
    let event = |own: [f64; 2], times: f64| Event {
        steps: vec![vec![0.0; 2], own.to_vec()],
        times,
    };
    let both = vec![event([1.0, 0.0], 1.0), event([0.0, 1.0], 1e5)];
    Loading::Events(both, Meeting::Never)
}

/// A pull of `s` along `d`.
fn along(d: DVec3, s: f64) -> Tensor {
    let [x, y, z] = d.normalize().to_array();
    [x * x, y * y, z * z, y * z, x * z, x * y].map(|v| s * v)
}

fn run(case: &FatigueCase) -> FatigueResult {
    compute(case, &mut |_| true).unwrap()
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got}, not {want}");
}

/// Two pulls from zero at right angles, 150 MPa ten times and 140 MPa a
/// million times. As they are only the rare one does damage, on its own plane
/// with a safety of 4.6745: 843.4 MPa stand ten cycles, so
/// `75 k (1 / 843.4 + 1 / 600) = 1`. Before that the other one reaches the
/// 200 MPa of a million cycles on its plane, at
/// `70 k (1 + 200 / 600) = 200`: 2.1429.
#[test]
fn the_plane_that_wins_with_larger_loads_gives_the_safety() {
    let turns = [
        DQuat::IDENTITY,
        DQuat::from_rotation_z(0.35),
        DQuat::from_axis_angle(DVec3::new(1.0, 2.0, -0.5).normalize(), 1.1),
    ];
    for turn in turns {
        let m = DMat3::from_quat(turn);
        // The second place has the rare pull alone, for a safety of 3.
        let only = 150.0 * 4.674_502 / 3.0;
        let rare = [along(m.x_axis, 150.0), along(m.x_axis, only)];
        let often = [along(m.y_axis, 140.0), [0.0; 6]];
        let mut case = FatigueCase::combined(
            vec![&rare, &often],
            rare_and_often(),
            Strength::Stress(metal(8.0)),
        );
        case.wanted = 10.0;
        case.measure = Measure::CriticalNormal;
        let r = run(&case);
        near(r.safety[0], 2.142_857, 5e-5);
        near(r.safety[1], 3.0, 2e-5);
        // The place told is the one with the least safety of all planes.
        assert_eq!(r.worst.node, 0);
        // By shear, `(m + hypot(m, a)) / (k + hypot(1, k))` with the amplitude
        // `a` of the pull and `m = k` times its top: 91.987 MPa of the often one.
        case.measure = Measure::CriticalShear(0.3);
        near(run(&case).safety[0], 200.0 / 91.987, 1e-4);
    }
}

/// Whatever the stresses: with the loads at the safety, no plane has used its
/// life, and a little above one has.
#[test]
fn no_plane_breaks_before_the_safety() {
    let count = 300;
    let state = |i: usize| (i as f64 * 0.37).sin() * 120.0;
    let field = |shift: usize| -> Vec<Tensor> {
        (0..count)
            .map(|n| std::array::from_fn(|k| state(6 * n + k + shift)))
            .collect()
    };
    let (a, b) = (field(0), field(1003));
    for measure in [Measure::CriticalNormal, Measure::CriticalShear(0.3)] {
        let mut case =
            FatigueCase::combined(vec![&a, &b], rare_and_often(), Strength::Stress(metal(8.0)));
        case.wanted = 10.0;
        case.measure = measure;
        let r = run(&case);
        for node in (0..count).filter(|n| r.safety[*n].is_finite()) {
            let one = |scale: f64| {
                let (a, b) = ([a[node]], [b[node]]);
                let mut one = case.clone();
                one.fields = vec![&a, &b];
                one.scale = scale * r.safety[node];
                run(&one).damage[0]
            };
            let (below, above) = (one(0.99), one(1.01));
            assert!(below <= 1.0, "{measure:?}, {node}: {below}");
            assert!(above > 1.0, "{measure:?}, {node}: {above}");
        }
    }
}

/// Shear of 300 MPa from zero with a hair of pressure: von Mises swings by
/// 259.8 about -259.8 MPa, which Goodman gives no harm. With a hair of pull
/// `259.8 / (1 - 259.8 / 600)` = 458.2 MPa.
#[test]
fn a_sign_that_hangs_on_a_hair_is_said() {
    let curve = SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap();
    let steel = Strength::Stress(StressLife::new(curve, Some(600.0), None));
    let life = |s: f64| 1e6 * (250.0f64 / s).powi(10);
    let of = |across: f64| {
        let field = [[across, 0.0, 0.0, 0.0, 0.0, 300.0]];
        run(&FatigueCase::new(&field, Loading::ZeroToMax, steel.clone()))
    };
    let (push, pull) = (of(-1.0), of(1.0));
    near(push.life[0], life(259.8), 1e-3);
    near(pull.life[0], life(458.22), 1e-3);
    let told = |r: &FatigueResult| {
        r.notes.iter().find_map(|n| match n {
            Note::PushOrPull {
                nodes,
                safety,
                life,
            } => Some((*nodes, *safety, *life)),
            _ => None,
        })
    };
    let (nodes, safety, by_pull) = told(&push).unwrap();
    assert_eq!(nodes, 1);
    near(safety, pull.safety[0], 1e-6);
    near(by_pull, pull.life[0], 1e-6);
    assert!(told(&pull).is_none());
    // A plain push is one.
    assert!(told(&of(-400.0)).is_none());
}

/// 650 MPa that hardly change are above the 600 MPa of the metal. Goodman's
/// line says so itself; by the largest stress the life is endless.
#[test]
fn a_pull_above_the_tensile_strength_is_said_by_every_rule() {
    let field = [[650.0, 0.0, 0.0, 0.0, 0.0, 0.0]];
    let of = |mean: MeanStress, measure: Measure| {
        let strength = Strength::Stress(StressLife { mean, ..metal(8.0) });
        let mut case = FatigueCase::new(&field, Loading::Ratio(0.99), strength);
        case.measure = measure;
        run(&case)
    };
    let r = of(MeanStress::Goodman, Measure::SignedVonMises);
    assert!(r.notes.contains(&Note::Broken(1)));
    assert!(!r.notes.contains(&Note::AboveTensile(1)));
    for (mean, measure) in [
        (MeanStress::SmithWatsonTopper, Measure::SignedVonMises),
        (MeanStress::Sensitivity(0.3), Measure::CriticalNormal),
        (MeanStress::Goodman, Measure::CriticalShear(0.0)),
    ] {
        let r = of(mean, measure);
        assert_eq!(r.life[0], f64::INFINITY);
        assert!(r.notes.contains(&Note::AboveTensile(1)), "{measure:?}");
    }
}
