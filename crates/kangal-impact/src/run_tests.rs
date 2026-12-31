// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs that nobody can ask for: with steps past the limit of the method, to
//! see that the verdict finds the energy they make.

use super::{follow, Way};
use crate::vec3::{cross, dot, sub};
use crate::{Body, Doubt, HistoryPoint, Hold, Load, Outcome, Settings, Spin, Study, Trust, Watch};
use kangal_fe::nonlinear::Law;
use kangal_field::generate::{box_tet4, linspace};
use kangal_response::Curve;

/// A bar 40 long, `safety` times the longest step.
fn bar(safety: f64) -> Study {
    let side = linspace(0.0, 5.0, 2);
    let mesh = box_tet4(&linspace(0.0, 40.0, 12), &side, &side);
    let law = Law::Elastic {
        young: 200_000.0,
        poisson: 0.0,
    };
    let mut settings = Settings::until(1.4e-5);
    settings.safety = safety;
    settings.samples = 1000;
    settings.frames = 0;
    settings.threads = Some(1);
    Study::new(vec![Body::new("bar", mesh, law, 8e-9)], settings)
}

/// One end is moved with 1 m/s: all energy is work of the support, which
/// feels what the error makes.
fn pushed(safety: f64) -> Study {
    let mut study = bar(safety);
    study.curves.push(Curve::constant(1000.0));
    let end = study.bodies[0].mesh.node_sets["x0"].clone();
    study.holds.extend(end.into_iter().map(|node| Hold {
        body: 0,
        node,
        direction: [1.0, 0.0, 0.0],
        speed: Some(0),
    }));
    study
}

/// It meets a floor with 1 m/s: all energy is there at the start.
fn thrown(safety: f64) -> Study {
    let mut study = bar(safety);
    study.bodies[0].velocity = [-1000.0, 0.0, 0.0];
    study.floors.push(crate::Floor {
        point: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        friction: 0.0,
    });
    study
}

fn followed(study: &Study) -> Outcome {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    let out = follow(study, &mut watch).expect("it begins");
    let verdict = out.verdict();
    println!("{:?}, {}, {verdict:?}", out.ending, out.balance());
    out
}

#[test]
fn energy_from_nothing_is_found() {
    for make in [pushed, thrown] {
        let sound = followed(&make(0.9));
        assert!(sound.balance().share() < 0.01, "{}", sound.balance());
        let blown = followed(&make(3.0));
        assert!(blown.balance().share() > 0.05, "{}", blown.balance());
        let verdict = blown.verdict();
        assert_eq!(verdict.trust, Trust::Poor);
        let balance = |d: &Doubt| matches!(d, Doubt::Balance(_));
        let told = verdict.doubts.iter().find(|d| balance(d));
        let text = told.expect("the energy is a doubt").to_string();
        assert!(
            text.contains('J') || text.contains("without bound"),
            "{text}"
        );
    }
}

/// Nothing moves and nothing is given: nothing is divided by zero.
#[test]
fn a_body_at_rest_is_no_doubt() {
    let out = followed(&bar(0.9));
    assert_eq!(out.balance().share(), 0.0);
    assert_eq!(out.verdict().trust, Trust::Good);
}

/// The stable step is worked out again when elements change, not because a
/// body flies or turns fast: then it was at every step.
#[test]
fn a_flight_and_a_turn_change_no_element() {
    let mut study = bar(0.9);
    study.bodies[0].velocity = [3e5, 0.0, 0.0];
    let flying = Way::new(&study).expect("it begins").spread();
    assert!(flying < 1e-6, "{flying}");
    study.bodies[0].spin = Some(Spin {
        point: [0.0; 3],
        speed: [0.0, 0.0, 1000.0],
    });
    // 40 mm from the axis at 1000 rad/s, but no more than some turns of an
    // element in itself.
    let turning = Way::new(&study).expect("it begins").spread();
    assert!(turning > 500.0 && turning < 3000.0, "{turning}");
}

/// The largest error of the whole run counts, with its time.
#[test]
fn the_error_is_the_largest_of_the_run() {
    let out = followed(&pushed(0.9));
    let balance = out.balance();
    let off = |h: &HistoryPoint| h.energies.found() - h.energies.brought();
    let most = out.history.iter().map(|h| off(h).abs()).fold(0.0, f64::max);
    assert_eq!(balance.off.abs(), most);
    let there = out.history.iter().find(|h| h.time == balance.time);
    assert_eq!(off(there.expect("a time of the run")), balance.off);
}

/// A block under an even pressure on all faces that comes at once and follows
/// them.
fn pressed(safety: f64) -> Study {
    let side = linspace(0.0, 10.0, 4);
    let mesh = box_tet4(&side, &side, &side);
    let faces = mesh.boundary_faces(0).into_iter();
    let faces = faces.map(|(e, f)| (e as u32, f as u8)).collect();
    let law = Law::Elastic {
        young: 200_000.0,
        poisson: 0.3,
    };
    let mut settings = Settings::until(1e-5);
    settings.safety = safety;
    settings.samples = 1000;
    settings.frames = 1;
    settings.threads = Some(1);
    let mut study = Study::new(vec![Body::new("block", mesh, law, 8e-9)], settings);
    study.curves.push(Curve::constant(1.0));
    study.loads.push(Load::Pressure {
        body: 0,
        faces,
        value: PRESSURE,
        curve: 0,
    });
    study
}

const PRESSURE: f64 = 2000.0;

fn volume(study: &Study, moved: &[f64]) -> f64 {
    let mesh = &study.bodies[0].mesh;
    let at = |n: u32| {
        let n = n as usize;
        [0, 1, 2].map(|k| mesh.nodes[n][k] + moved[3 * n + k])
    };
    let block = &mesh.blocks[0];
    let one = |e: usize| {
        let [o, a, b, c] = [0, 1, 2, 3].map(|i| at(block.element(e)[i]));
        dot(sub(a, o), cross(sub(b, o), sub(c, o))) / 6.0
    };
    (0..block.len()).map(one).sum()
}

/// The work of that pressure is itself times the volume lost, whatever the
/// way, so the energy given is known. The force depends on the error, and the
/// balance finds the error all the same.
#[test]
fn a_following_pressure_is_judged() {
    let study = pressed(0.45);
    let sound = followed(&study);
    assert!(sound.balance().share() < 0.01, "{}", sound.balance());
    let end = &sound.frames[sound.frames.len() - 1].bodies[0].displacement;
    let lost = volume(&study, &vec![0.0; end.len()]) - volume(&study, end);
    let work = sound.history[sound.history.len() - 1].energies.loads;
    println!("work {work}, pressure times volume {}", PRESSURE * lost);
    assert!((work / (PRESSURE * lost) - 1.0).abs() < 0.01);
    for safety in [2.0, 3.0] {
        let blown = followed(&pressed(safety));
        assert!(blown.balance().share() > 0.05, "{}", blown.balance());
        assert_eq!(blown.verdict().trust, Trust::Poor);
    }
}
