// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block on a spring that a disc draws along, by hand
//! (docs/design/response-by-modes.md, "Squeal").

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Hold, Material, Meshed};
use std::f64::consts::TAU;

/// Its own give is a thousandth of that of the spring. Not stiffer: what keeps a body
/// whose joints can part in place is a part of its Young's modulus, and has to stay far
/// below the spring.
const STIFF: Material = Material {
    young: 2e5,
    poisson: 0.0,
};
/// N, N/mm, t and mm/s.
const PUSH: f64 = 1000.0;
const SPRING: f64 = 1000.0;
const MASS: f64 = 1e-3;
const SPEED: f64 = 100.0;
/// So far from the axis the disc goes straight on.
const FAR: f64 = 1e5;

/// The block of 10 mm on the disc; `how` its faces do.
fn squeal(how: FaceJoint, friction: f64, falls: f64) -> Result<SquealResult, AnalysisError> {
    let solids = [
        cuboid([0.0, 0.0, -5.0], [20.0, 20.0, 0.0]),
        cuboid([5.0, 5.0, 0.0], [15.0, 15.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Disc", &solids[0], STIFF, 10.0),
            body("Block", &solids[1], STIFF, 10.0),
        ],
        ..Structure::default()
    };
    // t/mm³ in kg/m³.
    s.bodies[1].density = Some(MASS / 1000.0 * 1e12);
    let (top, up) = (flat(&s, 1, [10.0, 10.0, 10.0], [0.0, 0.0, 1.0]), DVec3::Z);
    let sides = vec![
        flat(&s, 1, [10.0, 5.0, 5.0], [0.0, -1.0, 0.0]),
        flat(&s, 1, [10.0, 15.0, 5.0], [0.0, 1.0, 0.0]),
    ];
    let below = flat(&s, 0, [10.0, 10.0, -5.0], [0.0, 0.0, -1.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![below]), hold(Hold::Slide, sides)];
    let on = flat(&s, 0, [10.0, 10.0, 0.0], [0.0, 0.0, 1.0]);
    let under = flat(&s, 1, [10.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    s.joints = vec![
        joint("Rubs", vec![under], vec![on], how),
        Joint {
            name: "Spring".into(),
            kind: JointKind::Spring(Spring {
                ends: [vec![top], Vec::new()],
                stiffness: DVec3::X * SPRING,
                turning: DVec3::ZERO,
            }),
        },
    ];
    let loads = [Load::Faces {
        action: Action::Force(-PUSH * up),
        faces: vec![top],
    }];
    let made = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = made.iter().collect();
    let case = SquealCase {
        loads: &loads,
        turning: vec![0],
        point: DVec3::new(10.0, 10.0 - FAR, 0.0),
        direction: DVec3::Z,
        speed: SPEED / FAR,
        frictions: vec![friction],
        falls,
        narrowed: 0,
        damping: 0.0,
        dampers: &[],
        highest: 500.0,
        most: 4,
    };
    watched(|w| compute_squeal_on(&s, &on, &case, w))
}

/// The disc goes against x where the block is. It takes the block along by `f N / k`,
/// and friction that falls by `f'` feeds it with `N f' / 2 m`.
#[test]
#[ignore = "known fault: a block that friction draws along goes too far"]
fn a_block_is_drawn_along_and_fed_by_falling_friction() {
    let (friction, falls) = (0.1, 1e-4);
    let r = squeal(FaceJoint::Friction(0.3), friction, falls).unwrap();
    let at = &r.at[0];
    let block = r.shape.bodies[1].nodes.clone();
    let count = block.len() as f64;
    let along: DVec3 = at.pressed.displacement[block].iter().sum::<DVec3>() / count;
    near(
        "the way it is drawn",
        -along.x,
        friction * PUSH / SPRING,
        0.02,
    );
    let (_, push, area, _) = at.pressed.faces[0].clone();
    near("the push", push, PUSH, 0.02);
    near("the faces", area, 100.0, 0.02);
    let own = (SPRING / MASS).sqrt();
    let slow = |r: &SquealResult| {
        let off = |m: &&SquealMotion| (TAU * m.frequency - own).abs();
        let all = r.at[0].motions.iter();
        let m = all.min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
        (m.frequency, m.growth)
    };
    let (frequency, growth) = slow(&r);
    near("the frequency", frequency, own / TAU, 0.02);
    near("the growth", growth, PUSH * falls / (2.0 * MASS), 0.03);
    assert!(at.squeals() && r.limit() == (None, Some(friction)));
    // The same friction at every speed feeds nothing.
    let r = squeal(FaceJoint::Friction(0.3), friction, 0.0).unwrap();
    assert!(slow(&r).1.abs() < 0.5, "{:?}", slow(&r));
}

#[test]
fn faces_that_hold_together_do_not_squeal() {
    let e = squeal(FaceJoint::Bonded, 0.1, 0.0).unwrap_err();
    assert!(e.to_string().contains("Rubs"), "{e}");
}
