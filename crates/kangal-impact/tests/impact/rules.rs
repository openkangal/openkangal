// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds for every study.

use crate::parts::{bar, elastic, flowing, follow, near, DENSITY};
use kangal_fe::nonlinear::{Creep, Law, Rubber};
use kangal_impact::{run, Body, Ending, Floor, ImpactError, Settings, Spin, Study, Watch};

fn blow(threads: usize) -> Study {
    let one = Body::new("one", bar(0.0, 12.0, 6.0, 8, 4), flowing(300.0), DENSITY);
    let two = Body::new("two", bar(12.0, 12.0, 6.0, 7, 3), elastic(0.3), DENSITY);
    let mut settings = Settings::until(6e-6);
    settings.threads = Some(threads);
    settings.frames = 2;
    let mut study = Study::new(vec![one.moving([60_000.0, 0.0, 0.0]), two], settings);
    study.friction = 0.2;
    study
}

#[test]
fn threads_do_not_change_the_numbers() {
    let one = follow(&blow(1));
    assert!(one.history[one.history.len() - 1].energies.plastic > 0.0);
    for threads in [2, 5] {
        assert_eq!(follow(&blow(threads)), one, "{threads}");
    }
}

/// A free body that turns keeps its shape, its energy and its momentum. It
/// turns about the diagonal of the cube: with the mass at the nodes of this
/// coarse mesh, the edges of the cube are no principal axes (1.4 % beside
/// the diagonal of the tensor), and about one of them it would rightly
/// stagger.
#[test]
fn a_turning_block_stays_as_it_is() {
    let mesh = bar(0.0, 10.0, 10.0, 3, 3);
    let mut body = Body::new("block", mesh.to_tet10(), elastic(0.3), DENSITY);
    let speed = 2000.0;
    body.spin = Some(Spin {
        point: [5.0; 3],
        speed: [speed / 3f64.sqrt(); 3],
    });
    let turn = std::f64::consts::TAU / speed;
    let corner = crate::parts::node(&body.mesh, [10.0, 0.0, 0.0]) as usize;
    let out = follow(&Study::new(vec![body], Settings::until(turn / 3.0)));
    let last = &out.history[out.history.len() - 1];
    // The pull of its own weight outwards: rho (w r)² ~ 1 MPa.
    assert!(last.stress.value < 3.0, "{}", last.stress.value);
    crate::parts::balanced(&out, 1e-3);
    let end = &out.frames[out.frames.len() - 1].bodies[0].displacement;
    // A third of a turn takes the corner on x to that on y.
    println!("{:?} {:?}", &end[3 * corner..][..3], last.energies);
    near(end[3 * corner], -10.0, 1e-3);
    near(end[3 * corner + 1], 10.0, 1e-3);
    assert!(end[3 * corner + 2].abs() < 0.01);
}

/// A rubber block, pressed by its speed to less than half, comes back.
#[test]
fn a_rubber_block_bounces() {
    let law = Law::Rubber {
        energy: Rubber::mooney(0.5, 0.0),
        bulk: 50.0,
    };
    let body = Body::new("block", bar(0.0, 10.0, 10.0, 6, 6), law, 1e-9);
    let mut study = Study::new(
        vec![body.moving([-30_000.0, 0.0, 0.0])],
        Settings::until(2e-3),
    );
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        friction: 0.0,
    });
    // What sets the steps: told while it is pressed together and after.
    let mut told = 0.0;
    let mut watch = Watch {
        progress: &mut |p| {
            if p.time >= told {
                println!("{:.2e} s: {} steps, {:.2e} s each", p.time, p.steps, p.step);
                told += 1e-4;
            }
            true
        },
        stopped: &|| false,
    };
    let began = std::time::Instant::now();
    let out = run(&study, &mut watch).expect("a sound study");
    println!(
        "{} steps from {:?} s, {:?}",
        out.steps,
        out.step,
        began.elapsed()
    );
    assert_eq!(out.ending, Ending::Complete);
    let last = &out.history[out.history.len() - 1];
    assert!(last.speed[0][0] > 10_000.0, "{:?}", last.speed);
    crate::parts::balanced(&out, 0.02);
}

#[test]
fn a_study_without_sense_is_refused() {
    let study = |change: &dyn Fn(&mut Study)| {
        let mut own = blow(1);
        change(&mut own);
        let mut watch = Watch {
            progress: &mut |_| true,
            stopped: &|| false,
        };
        run(&own, &mut watch).err()
    };
    assert!(matches!(
        study(&|s| s.bodies.clear()),
        Some(ImpactError::Input(_))
    ));
    assert!(matches!(
        study(&|s| s.bodies[0].density = 0.0),
        Some(ImpactError::Input(_))
    ));
    assert!(matches!(
        study(&|s| s.bodies[0].law = Law::Creeping {
            young: 210_000.0,
            poisson: 0.3,
            hardening: None,
            creep: Creep::steady(1e-12, 4.0),
        }),
        Some(ImpactError::Input(what)) if what.contains("creep")
    ));
    assert!(matches!(
        study(&|s| s.settings = Settings::until(1e6)),
        Some(ImpactError::TooManySteps(_))
    ));
    // So short that the time between two points would be nothing.
    assert!(matches!(
        study(&|s| s.settings = Settings::until(f64::from_bits(1))),
        Some(ImpactError::Input(what)) if what.contains("too short")
    ));
    assert!(matches!(
        study(&|s| s.bodies[0].failure.pull = Some(-1.0)),
        Some(ImpactError::Input(_))
    ));
}

#[test]
fn a_study_can_be_stopped() {
    let mut watch = Watch {
        progress: &mut |p| p.time < 3e-6,
        stopped: &|| false,
    };
    let out = run(&blow(1), &mut watch).expect("a sound study");
    assert_eq!(out.ending, Ending::Stopped);
    let last = out.history[out.history.len() - 1].time;
    assert!((3e-6..4e-6).contains(&last), "{last}");
}
