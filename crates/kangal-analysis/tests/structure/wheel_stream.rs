// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat blade on a quarter of a hub in a stream along the axis
//! (docs/design/blades-in-the-stream.md): the stream damps its bending as
//! strips of thin plates are damped, and the wakes of vanes shake it.

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::wheel_response::*;
use kangal_analysis::structure::*;
use kangal_analysis::{AnalysisError, Hold, Meshed};
use kangal_geom::boolean::unite;
use kangal_geom::brep::Solid;
use kangal_response::stream::Row;
use std::f64::consts::TAU;

const HUB: f64 = 40.0;
const HOLE: f64 = 10.0;
/// The blade stands out from the hub along x.
const TIP: f64 = 80.0;
const CHORD: f64 = 20.0;
const THICK: f64 = 2.0;
const SIDE: f64 = 18.0;
const VANES: usize = 3;
const DAMPING: f64 = 0.002;
/// The stream along the axis goes so far while the wheel turns by 1 rad, mm.
const THROUGH: f64 = 300.0;

fn sector() -> Solid {
    let hub = subtract(
        &cuboid([0.0; 3], [HUB, HUB, CHORD]),
        &cuboid([-5.0, -5.0, -5.0], [HOLE, HOLE, CHORD + 5.0]),
    );
    let blade = cuboid([HUB - 2.0, SIDE, 0.0], [TIP, SIDE + THICK, CHORD]);
    let both = unite(&hub, &blade).expect("hub and blade");
    both.solid().expect("one solid").clone()
}

fn case(solid: &Solid) -> (Structure<'_>, Meshed) {
    let mut structure = Structure {
        bodies: vec![body("Sector", solid, STEEL, 8.0)],
        ..Structure::default()
    };
    let (middle, high) = (0.5 * HOLE, 0.5 * CHORD);
    let bore = [
        flat(&structure, 0, [HOLE, middle, high], [-1.0, 0.0, 0.0]),
        flat(&structure, 0, [middle, HOLE, high], [0.0, -1.0, 0.0]),
    ];
    structure.restraints = vec![hold(Hold::Clamp, bore.to_vec())];
    let meshed = watched(|w| mesh_structure(&structure, w)).unwrap();
    let meshed = meshed.into_iter().next().unwrap();
    (structure, meshed)
}

fn plan(s: &Structure, speed: f64, density: f64) -> ResponsePlan {
    let high = 0.5 * CHORD;
    ResponsePlan {
        wheel: WheelPlan {
            point: DVec3::ZERO,
            direction: DVec3::Z,
            sectors: 4,
            low: vec![flat(s, 0, [25.0, 0.0, high], [0.0, -1.0, 0.0])],
            high: vec![flat(s, 0, [0.0, 25.0, high], [-1.0, 0.0, 0.0])],
            speed: 0.0,
            loads: Vec::new(),
        },
        speeds: vec![0.8 * speed, 1.3 * speed],
        modes: 1,
        around: Vec::new(),
        damping: DAMPING,
        by_wave: Vec::new(),
        stream: Some(BladeStream {
            faces: vec![
                flat(s, 0, [60.0, SIDE, high], [0.0, -1.0, 0.0]),
                flat(s, 0, [60.0, SIDE + THICK, high], [0.0, 1.0, 0.0]),
            ],
            along: THROUGH * speed,
            full: speed,
            turned: 0.0,
            density: density * 1e-12,
            // The blade is slow for its stiffness in any real gas.
            sound: 3400e3,
            strips: 6,
            wakes: Some(Wakes {
                count: VANES,
                deep: 0.1,
                wide: 5.0,
                harmonics: 1,
            }),
        }),
        deviations: Deviations::default(),
        at_most: 5,
    }
}

#[test]
fn a_blade_is_damped_and_shaken_by_its_stream() {
    let solid = sector();
    let (structure, meshed) = case(&solid);
    let first = watched(|w| {
        let wheel = plan(&structure, 1.0, 1.2).wheel;
        compute_wheel_modes_on(&structure, &meshed, &wheel, None, &[1], 1, w)
    });
    let speed = TAU * first.unwrap()[0].frequency / VANES as f64;
    let run =
        |plan: &ResponsePlan| watched(|w| compute_wheel_response_on(&structure, &meshed, plan, w));
    let thin = run(&plan(&structure, speed, 1.2)).unwrap();
    let dense = run(&plan(&structure, speed, 2.4)).unwrap();
    // One motion of 0, 1 and 2 waves, those of 1 both ways.
    assert_eq!(thin.own[0].len(), 4);
    for (a, b) in thin.own[1].iter().zip(&dense.own[1]) {
        assert!(a.damping > DAMPING, "{a:?}");
        near(
            "twice as dense",
            b.damping - DAMPING,
            2.0 * (a.damping - DAMPING),
            0.05,
        );
    }

    // By hand, a blade of even mass that stays stiff: its bending moves the
    // outer half most, so a strip near the tip stands for it all.
    let stands = thin.own[1].iter().find(|w| w.diameters == 2).unwrap();
    let radius = 72.0;
    let half = 0.5 * CHORD;
    let row = Row {
        distance: TAU * radius / 4.0 / half,
        stagger: 0.0,
        step: 0.5 * TAU,
    };
    let quick = TAU * stands.frequency * half / (1.3 * speed * THROUGH.hypot(radius));
    let lift = row.pushes(quick).unwrap().down.lift.im;
    let mass = 7850e-12 * CHORD * THICK;
    let want = 1.2e-12 * half * half * lift / (2.0 * mass * quick * quick);
    near("by hand", stands.damping - DAMPING, want, 0.15);

    // The vanes meet the wave with the turning; the peak goes with one over
    // the damping there and with the density of the stream.
    let [a, b] = [&thin, &dense].map(|f| &f.crossings[0]);
    assert_eq!((a.order, a.diameters, a.runs), (VANES, 1, 1));
    assert!(a.swing > 0.0 && a.damping > DAMPING);
    near(
        "the peaks",
        b.swing * b.damping,
        2.0 * a.swing * a.damping,
        0.05,
    );
    let told = thin.stream.unwrap();
    assert!(told.met > 0.0 && told.of_sound < 1.0 && !thin.too_quick);
}

#[test]
fn a_stream_that_does_not_follow_the_blade_is_refused() {
    let solid = sector();
    let (structure, meshed) = case(&solid);
    let mut own = plan(&structure, 1000.0, 1.2);
    own.stream.as_mut().unwrap().along = 0.2 * THROUGH * 1000.0;
    let found = watched(|w| compute_wheel_response_on(&structure, &meshed, &own, w));
    let Err(AnalysisError::Condition(why)) = found else {
        panic!("not refused");
    };
    assert!(why.contains("does not stay on it"), "{why}");
}
