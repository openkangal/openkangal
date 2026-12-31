// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds, connectors, glue and uneven warming in a nonlinear case
//! (docs/design/nonlinear.md, "Joints"). With elastic bodies and small
//! displacements it must give what the linear case gives.

use crate::fastened::{bracket, bracket_solids};
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear, compute_nonlinear_on, Behaviour, Between, Ending, Nonlinear,
    NonlinearResult, Stage, Wear,
};
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Axes, Hold, Meshed};
use std::sync::Arc;

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];
const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];

fn elastic(bodies: usize) -> Nonlinear {
    Nonlinear {
        behaviours: vec![Behaviour::Elastic; bodies],
        ..Nonlinear::default()
    }
}

fn stepped(
    s: &Structure,
    loads: &[Load],
    how: &Nonlinear,
) -> Result<NonlinearResult, AnalysisError> {
    watched(|w| compute_nonlinear(s, loads, how, w, &mut |_| true))
}

/// The seams of a bracket carry in every piece what they carry in the linear
/// case.
#[test]
fn welds_carry_the_same_as_in_the_linear_case() {
    let solids = bracket_solids();
    let s = bracket(&solids, 10.0);
    let top = vec![flat(&s, 1, [0.0, 30.0, 60.0], UP)];
    let loads = [Load::Faces {
        action: Action::Force(DVec3::new(2_000.0, 0.0, 0.0)),
        faces: top,
    }];
    let still = run(&s, &loads).unwrap();
    let r = stepped(&s, &loads, &elastic(2)).unwrap();
    assert_eq!(r.ending, Ending::Complete);
    let got = &r.steps[0].fastened.welds;
    assert_eq!(got.len(), 2);
    for (got, want) in got.iter().zip(&still.fastened.welds) {
        let largest = (want.pieces.iter()).fold(0.0f64, |m, p| m.max(p.force.length()));
        for (a, b) in got.pieces.iter().zip(&want.pieces) {
            let off = (a.force - b.force).length();
            assert!(off < 2e-3 * largest, "error: {a:?} is not {b:?}");
        }
    }

    // They turn with the parts when these go far; here they hardly do.
    let far = Nonlinear {
        large: true,
        ..elastic(2)
    };
    let r = stepped(&s, &loads, &far).unwrap();
    assert_eq!(r.ending, Ending::Complete);
    let sum = |w: &WeldResult| -> DVec3 { w.pieces.iter().map(|p| p.force * p.length).sum() };
    let turned = &r.steps[r.steps.len() - 1].fastened.welds;
    for (got, want) in turned.iter().zip(&still.fastened.welds) {
        let off = (sum(got) - sum(want)).length();
        assert!(off < 0.02 * sum(want).length(), "error: {off} N");
    }
}

fn halves() -> [kangal_geom::brep::Solid; 2] {
    [
        cuboid([0.0; 3], [30.0, 10.0, 10.0]),
        cuboid([30.0, 0.0, 0.0], [60.0, 10.0, 10.0]),
    ]
}

/// Two halves of a bar, held at both ends.
fn bar(solids: &[kangal_geom::brep::Solid; 2], how: FaceJoint) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Left", &solids[0], STEEL, 5.0),
            body("Right", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let faces = [
        flat(&s, 0, [30.0, 5.0, 5.0], RIGHT),
        flat(&s, 1, [30.0, 5.0, 5.0], LEFT),
    ];
    s.joints = vec![joint("Seam", vec![faces[0]], vec![faces[1]], how)];
    let ends = [
        flat(&s, 0, [0.0, 5.0, 5.0], LEFT),
        flat(&s, 1, [60.0, 5.0, 5.0], RIGHT),
    ];
    s.restraints = ends.map(|e| hold(Hold::Clamp, vec![e])).to_vec();
    s
}

/// Bodies warmer in one place than in another: the push on the supports and
/// the stress are those of the linear case. Were the warming taken as forces
/// only, the stress would count the strain the body wants to take.
#[test]
fn uneven_warming_gives_the_stress_of_the_linear_case() {
    let solids = halves();
    let s = bar(&solids, FaceJoint::Bonded);
    let meshed = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = meshed.iter().collect();
    // From nothing at one end to 100 K at the other.
    let wants = |m: &Meshed| -> Vec<f64> {
        let places = m.places().into_iter();
        places.map(|p| 12e-6 * 100.0 * p.x / 60.0).collect()
    };
    let loads = [Load::Warmed {
        strain: Arc::new(meshed.iter().map(wants).collect()),
    }];
    let still = watched(|w| compute_structure_on(&s, &on, &loads, w)).unwrap();
    let r = watched(|w| compute_nonlinear_on(&s, &on, &loads, &elastic(2), w, &mut |_| true));
    let r = r.unwrap();
    let got = &r.steps[0].field;
    let push = |f: &kangal_analysis::StaticResult| f.reactions[0].force.x;
    near("the push", push(got), push(&still.field), 1e-3);
    // In the middle, away from the corners of the clamps: the bar wants to
    // be longer by the mean strain.
    let middle = |f: &kangal_analysis::StaticResult| {
        let at = DVec3::new(30.0, 5.0, 5.0);
        let nodes = f.nodes.iter().enumerate();
        let near = nodes.min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)));
        f.stress[near.unwrap().0][0]
    };
    near("the stress", middle(got), middle(&still.field), 0.02);
    // The clamps hold the ends sideways too: near them the bar can only grow
    // along itself, a third of its width for both ends together.
    let by_hand = -STEEL.young * 6e-4 * (1.0 + 0.3 * 10.0 / 60.0);
    near("by hand", middle(got), by_hand, 0.02);
}

/// Glue between the halves, drawn apart until it is used by a part.
#[test]
fn glue_is_used_as_in_the_linear_case() {
    let solids = halves();
    let glue = Glue::layer(2_000.0, 0.4, 0.2, [20.0, 25.0]);
    let mut s = bar(&solids, FaceJoint::Glued(glue));
    let end = s.restraints.pop().unwrap();
    let loads = [Load::Faces {
        action: Action::Force(DVec3::new(800.0, 0.0, 0.0)),
        faces: end.faces,
    }];
    let still = run(&s, &loads).unwrap();
    let r = stepped(&s, &loads, &elastic(2)).unwrap();
    let (got, want) = (r.steps[0].fastened.glue[0], still.fastened.glue[0]);
    near("what holds", got.holds, want.holds, 1e-6);
    near("used", got.used, want.used, 1e-2);
    assert_eq!(got.gone, 0.0);
}

/// A pin of 4 x 4 pressed on a plate with 5 MPa slides 1 mm, and that a million times:
/// 1e-5 mm³ for each N and m take 0.05 mm off it. The pressure on its top ends at no
/// edge of the joint, so it cannot enter there; that on its side does.
#[test]
fn a_pin_wears_and_a_pressure_enters_beside_it() {
    let solids = [
        cuboid([0.0; 3], [10.0, 4.0, 2.0]),
        cuboid([2.0, 0.0, 2.0], [6.0, 4.0, 6.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Plate", &solids[0], STEEL, 1.5),
            body("Pin", &solids[1], STEEL, 1.5),
        ],
        ..Structure::default()
    };
    let foot = flat(&s, 1, [4.0, 2.0, 2.0], [0.0, 0.0, -1.0]);
    let plate = flat(&s, 0, [4.0, 2.0, 2.0], UP);
    let how = FaceJoint::Touching;
    s.joints = vec![joint("Track", vec![foot], vec![plate], how)];
    let top = flat(&s, 1, [4.0, 2.0, 6.0], UP);
    let drawn = Hold::Directions {
        axes: Axes::Part,
        values: [Some(1.0), Some(0.0), None],
    };
    let under = flat(&s, 0, [5.0, 2.0, 0.0], [0.0, 0.0, -1.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![under]), hold(drawn, vec![top])];
    let pressure = |on: BodyFace, by: f64| Load::Faces {
        action: Action::Pressure(by),
        faces: vec![on],
    };
    let between = |wear, enters| Nonlinear {
        between: vec![Between {
            joint: 0,
            wear,
            enters,
        }],
        ..elastic(2)
    };
    let wear = Wear {
        numbers: [1e-8, 0.0],
        repeats: 1e6,
    };
    let way = |moved: f64| Stage::all("Way", 1, 1.0).with_supports(moved);
    let how = Nonlinear {
        stages: vec![way(0.0), way(1.0)],
        ..between(Some(wear), None)
    };
    let loads = [pressure(top, 5.0)];
    let r = stepped(&s, &loads, &how).unwrap();
    assert_eq!(r.ending, Ending::Complete);
    let worn = r.steps[1].contacts[0].worn.clone().unwrap();
    println!("{:?} mm, {:?} mm³", worn.depth, worn.volume);
    near("the volume", worn.volume[0], 0.05 * 16.0, 0.02);
    near("the depth", worn.depth[0], 0.05, 0.1);
    assert_eq!(worn.depth[1], 0.0);

    let refused = stepped(&s, &loads, &between(None, Some(1.0))).unwrap_err();
    assert!(refused.to_string().contains("Track"), "{refused}");
    // Held at its top nothing presses the pin down, so all of it goes in.
    s.restraints[1].hold = Hold::Clamp;
    let side = flat(&s, 1, [2.0, 2.0, 4.0], LEFT);
    let r = stepped(&s, &[pressure(side, 20.0)], &between(None, Some(1.0))).unwrap();
    let state = &r.steps[0].contacts[0];
    let entered = state.entered.unwrap();
    println!("{entered:?}, {:?}", state.force);
    // The side bends the pin: a little of the foot on the far side may still press.
    assert!(entered.area > 8.0 && entered.area < 16.01, "{entered:?}");
    near("its force", entered.force, 20.0 * entered.area, 1e-6);
}
