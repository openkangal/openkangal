// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural frequencies of several bodies.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{compute_frequency, mesh, Action, FrequencyCase, Hold, MeshSpec};
use kangal_geom::brep::Solid;

const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];

/// A bar 100 by 10 by 6 in two pieces, joined end to end by `how`.
fn halves() -> [Solid; 2] {
    [
        cuboid([0.0, 0.0, 0.0], [45.0, 10.0, 6.0]),
        cuboid([45.0, 0.0, 0.0], [100.0, 10.0, 6.0]),
    ]
}

fn bar(solids: &[Solid; 2], how: FaceJoint) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Root", &solids[0], STEEL, 4.0),
            body("Tip", &solids[1], STEEL, 3.5),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [45.0, 5.0, 3.0], RIGHT),
        flat(&s, 1, [45.0, 5.0, 3.0], LEFT),
    );
    s.joints.push(joint("Weld", vec![a], vec![b], how));
    s
}

fn modes(s: &Structure, count: usize) -> StructureModes {
    let r = watched(|w| compute_structure_modes(s, count, w)).unwrap();
    let f: Vec<f64> = r.field.modes.iter().map(|m| m.frequency).collect();
    println!("on {f:.1?} Hz, {} kg, {:?}", r.field.mass, r.notes);
    r
}

/// Welded end to end, held or free: the frequencies of the bar in one piece.
#[test]
fn a_welded_bar_vibrates_like_a_whole_one() {
    let solids = halves();
    let whole = cuboid([0.0, 0.0, 0.0], [100.0, 10.0, 6.0]);
    let root = crate::common::plane_face(&whole, [0.0, 5.0, 3.0], LEFT);
    for held in [true, false] {
        let mut s = bar(&solids, FaceJoint::Bonded);
        let mut restraints = Vec::new();
        if held {
            s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 5.0, 3.0], LEFT)])];
            restraints.push(kangal_analysis::Restraint {
                hold: Hold::Clamp,
                faces: vec![root],
                narrow: Vec::new(),
            });
        }
        let r = modes(&s, 5);
        let case = FrequencyCase {
            solid: &whole,
            material: STEEL,
            density: 7850.0,
            mesh: MeshSpec::of_size(3.5),
            restraints,
            modes: 5,
        };
        let one = watched(|w| {
            let meshed = mesh(&whole, &case.mesh, w)?;
            compute_frequency(&meshed, &case, w)
        })
        .unwrap();
        near("the mass", r.field.mass, one.mass, 1e-9);
        for (a, b) in r.field.modes.iter().zip(&one.modes) {
            near("a frequency", a.frequency, b.frequency, 5e-3);
            for (x, y) in a.participation.iter().zip(b.participation) {
                assert!(
                    (x - y).abs() < 5e-3,
                    "error in the part of the mass: {x} {y}"
                );
            }
        }
    }
}

/// A joint that can slide has no frequency of its own along the slide, and
/// says so.
#[test]
fn a_free_motion_between_bodies_is_no_mode() {
    let solids = halves();
    let mut s = bar(&solids, FaceJoint::Touching);
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 5.0, 3.0], LEFT)])];
    let r = modes(&s, 3);
    // Two shifts and a turn in the plane of the seat.
    assert!(
        r.notes.iter().any(|n| n.contains("3 way")),
        "error: {:?}",
        r.notes
    );
    assert!(
        r.notes.iter().any(|n| n.contains("Weld")),
        "error: {:?}",
        r.notes
    );
    assert!(r.field.modes[0].frequency > 100.0);
}

/// Euler and Bernoulli with an axial force: the lowest frequency goes with
/// `sqrt(1 + F / Fk)`, about, `Fk` being the buckling load.
#[test]
fn tension_raises_and_pressure_lowers_a_frequency() {
    let solids = halves();
    let mut s = bar(&solids, FaceJoint::Bonded);
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 5.0, 3.0], LEFT)])];
    let buckling =
        std::f64::consts::PI.powi(2) * STEEL.young * 10.0 * 216.0 / 12.0 / (4.0 * 10_000.0);
    let end = flat(&s, 1, [100.0, 5.0, 3.0], RIGHT);
    let meshed = watched(|w| mesh_structure(&s, w)).unwrap();
    let meshed: Vec<_> = meshed.iter().collect();
    let first = |force: f64| {
        let loads = [Load::Faces {
            action: Action::Force(DVec3::X * force),
            faces: vec![end],
        }];
        let state = watched(|w| compute_structure_on(&s, &meshed, &loads, w)).unwrap();
        watched(|w| compute_loaded_modes_on(&s, &meshed, &loads, &state, 1, w))
            .map(|r| r.field.modes[0].frequency)
    };
    let plain = watched(|w| compute_structure_modes_on(&s, &meshed, 1, w)).unwrap();
    let plain = plain.field.modes[0].frequency;
    near("without load", first(0.0).unwrap(), plain, 1e-9);
    // The mode of a cantilever is not quite the shape it buckles in: the
    // slope of the square is 0.95 instead of 1.
    for part in [0.4, -0.4] {
        let got = (first(part * buckling).unwrap() / plain).powi(2);
        near("the square of the frequency", got, 1.0 + part, 0.05);
    }
    let e = first(-1.1 * buckling).unwrap_err().to_string();
    println!("on {e}");
    assert!(e.contains("buckle"), "error: {e}");
}
