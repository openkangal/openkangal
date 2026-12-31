// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a load gains while the structure moves: the pull of a turning, and a
//! pressure that turns with its face (docs/design/loaded-states.md).

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold, Material, Meshed};
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use std::f64::consts::{PI, TAU};

const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];

/// A bar 200 by 6 by 6, clamped where the axis is.
fn blade(solid: &Solid) -> Structure<'_> {
    let steel = Material {
        young: 200_000.0,
        poisson: 0.3,
    };
    let mut s = Structure {
        bodies: vec![body("Blade", solid, steel, 5.0)],
        ..Structure::default()
    };
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 3.0, 3.0], LEFT)])];
    s
}

fn turning(direction: DVec3, rpm: f64) -> [Load; 1] {
    [Load::Spin {
        point: DVec3::new(0.0, 3.0, 3.0),
        direction,
        speed: rpm * TAU / 60.0,
        spin_up: 0.0,
    }]
}

/// A slender beam with the equations of Euler, held at the axis (Southwell and
/// Gough 1921; Wright and others 1982): by its bending and its tension, in Hz.
/// In the plane of turning the square is less by that of the speed.
#[test]
fn a_blade_under_the_loads_of_a_turning_is_softer_in_its_plane() {
    let solid = cuboid([0.0; 3], [200.0, 6.0, 6.0]);
    let s = blade(&solid);
    let own = watched(|w| mesh_structure(&s, w)).unwrap();
    let own: Vec<&Meshed> = own.iter().collect();
    let run = |s: &Structure, direction: DVec3, rpm: f64| {
        let loads = turning(direction, rpm);
        let state = watched(|w| compute_structure_on(s, &own, &loads, w)).unwrap();
        let r = watched(|w| compute_loaded_modes_on(s, &own, &loads, &state, 2, w)).unwrap();
        assert!(r.notes.iter().any(|n| n.contains("Coriolis")));
        // The same in a response by modes.
        let shakes = [Shake::Base(DVec3::Z)];
        let under = Some((&loads[..], &state));
        let basis = watched(|w| modal_basis_on(s, &own, &shakes, 2, under, w)).unwrap();
        let both = [0, 1].map(|n| r.field.modes[n].frequency);
        for (a, b) in both.iter().zip(&basis.frequencies) {
            near("the response", *b, *a, 1e-5);
        }
        both
    };
    for (rpm, out, within) in [
        (1000.0, 123.65, 122.53),
        (4170.0, 143.88, 125.98),
        (8000.0, 189.48, 134.63),
    ] {
        let [low, high] = run(&s, DVec3::Z, rpm);
        near("in the plane", low, within, 5e-3);
        near("out of it", high, out, 5e-3);
        // The same bending on the same mesh, once in the plane and once out.
        let [_, other] = run(&s, DVec3::Y, rpm);
        let square = (rpm / 60.0).powi(2);
        near(
            "between both",
            (other * other - low * low) / square,
            1.0,
            0.01,
        );
    }
    // A mass at the tip is pulled out as well.
    for place in [
        MassPlace::Spread,
        MassPlace::Point {
            at: None,
            inertia: DVec3::ZERO,
        },
    ] {
        let mut s = blade(&solid);
        s.masses = vec![CarriedMass {
            name: "Tip".into(),
            faces: vec![flat(&s, 0, [200.0, 3.0, 3.0], RIGHT)],
            mass: 0.03,
            place,
        }];
        let [low, _] = run(&s, DVec3::Z, 4170.0);
        let [_, other] = run(&s, DVec3::Y, 4170.0);
        let square = (4170.0f64 / 60.0).powi(2);
        near(
            "with a mass",
            (other * other - low * low) / square,
            1.0,
            0.01,
        );
    }
}

fn sliding(s: &Structure, p: [f64; 3], n: [f64; 3]) -> Restraint {
    hold(Hold::Slide, vec![flat(s, 0, p, n)])
}

/// A long tube of middle radius 100 with a wall of 2 under pressure from
/// outside gives way in `n` waves at `(n² - 1) E I / R³` with `E / (1 - nu²)`
/// (Levy 1884; Timoshenko and Gere): the pressure stays square to the wall. A
/// quarter of it, cut where it stays its own mirror, has two waves; a sixth
/// has three.
#[test]
fn a_tube_under_outside_pressure_buckles_as_a_ring_does() {
    let whole = ring(99.0, 101.0, 0.0, 4.0);
    let half = cuboid([-200.0, 0.0, -1.0], [200.0, 200.0, 5.0]);
    let away = |angle: f64| {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, angle).unwrap();
        half.transformed(&turn)
    };
    let below = subtract(&whole, &away(PI));
    for waves in [2.0f64, 3.0] {
        let angle = PI / waves;
        let solid = subtract(&below, &away(angle));
        let mut s = Structure {
            bodies: vec![body("Tube", &solid, STEEL, 4.0)],
            ..Structure::default()
        };
        let (sin, cos) = angle.sin_cos();
        let (sin_half, cos_half) = (0.5 * angle).sin_cos();
        let middle = |z: f64| [100.0 * cos_half, 100.0 * sin_half, z];
        s.restraints = vec![
            sliding(&s, [100.0, 0.0, 2.0], [0.0, -1.0, 0.0]),
            sliding(&s, [100.0 * cos, 100.0 * sin, 2.0], [-sin, cos, 0.0]),
            sliding(&s, middle(0.0), [0.0, 0.0, -1.0]),
            sliding(&s, middle(4.0), [0.0, 0.0, 1.0]),
        ];
        let case = BucklingCase {
            growing: vec![Load::Faces {
                action: Action::Pressure(1.0),
                faces: round(&s, 0, 101.0),
            }],
            positive: 1,
            ..BucklingCase::default()
        };
        let own = watched(|w| mesh_structure(&s, w)).unwrap();
        let own: Vec<&Meshed> = own.iter().collect();
        let r = watched(|w| compute_buckling_on(&s, &own, &case, w)).unwrap();
        let bending = STEEL.young / (1.0 - STEEL.poisson.powi(2)) * 8.0 / 12.0;
        // The pressure acts on the outer radius, the ring is its middle line.
        let want = (waves * waves - 1.0) * bending / 100f64.powi(3) / 1.01;
        near("the pressure", r.first().unwrap(), want, 0.03);
        assert!(!r.notes.iter().any(|n| n.contains("rim")), "{:?}", r.notes);
    }
}

/// A column pressed on its free end: a pressure that turned with it would have
/// no balance, and its symmetric half would let the column stand four times the
/// load of Euler. The lower factor is told, that of a load which keeps its
/// direction.
#[test]
fn a_pressure_on_the_free_end_of_a_column_buckles_it_as_a_force_does() {
    let solid = cuboid([0.0; 3], [100.0, 10.0, 6.0]);
    let mut s = Structure {
        bodies: vec![body("Column", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 5.0, 3.0], LEFT)])];
    let end = vec![flat(&s, 0, [100.0, 5.0, 3.0], RIGHT)];
    let own = watched(|w| mesh_structure(&s, w)).unwrap();
    let own: Vec<&Meshed> = own.iter().collect();
    let run = |action: Action| {
        let case = BucklingCase {
            growing: vec![Load::Faces {
                action,
                faces: end.clone(),
            }],
            positive: 1,
            ..BucklingCase::default()
        };
        watched(|w| compute_buckling_on(&s, &own, &case, w)).unwrap()
    };
    let pressed = run(Action::Pressure(10.0));
    let pushed = run(Action::Force(DVec3::X * -600.0));
    let factor = pressed.first().unwrap();
    near("the factor", factor, pushed.first().unwrap(), 1e-4);
    assert!(pressed.notes.iter().any(|n| n.contains("rim")));
}
