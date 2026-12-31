// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block slides on a level guide until friction has taken its speed:
//! `v² / (2 mu g)`, in the time `v / (mu g)`. The program lets friction grow
//! to its full size over a small speed, so the block comes to rest a little
//! later.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::sliding_distance;
use kangal_motion::Friction;

const SPEED: f64 = 1000.0;
const FRICTION: f64 = 0.3;

pub fn problem() -> Problem {
    Problem {
        id: "sliding-block",
        title: "Block that slides to rest",
        physics: Physics::Motion,
        about: "A block on a level guide starts with 1 m/s and is stopped by friction.",
        source: Source::ClosedForm("Coulomb friction, even deceleration"),
        inputs: vec![
            Input::new("speed", SPEED, "mm/s"),
            Input::new("coefficient of friction", FRICTION, ""),
            Input::new("gravity", GRAVITY, "mm/s²"),
        ],
        checks: vec![
            Check::theory(
                "way",
                "mm",
                sliding_distance(SPEED, FRICTION, GRAVITY),
                1e-3,
            ),
            Check::theory("energy found over that at the start", "", 1.0, 1e-3),
        ],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mut guide = Joint::new("Guide", JointKind::Prismatic, [0, 1], DVec3::ZERO, DVec3::X);
    guide.friction = Some(Friction {
        coefficient: FRICTION,
        ..Friction::default()
    });
    let model = Model {
        bodies: vec![Body::ground("Floor"), lump("Block", 1e-3, DVec3::ZERO)],
        joints: vec![guide],
        gravity: DVec3::NEG_Z * GRAVITY,
        start: vec![at_start(0, Along::Slide, None, SPEED)],
        ..Model::default()
    };
    let time = 1.5 * SPEED / (FRICTION * GRAVITY);
    let out = follow(&model, time, 20, size)?;
    let way = last(&out).joints[0].values[1];
    Ok(measured(
        &model,
        &out,
        vec![way, 1.0 + out.quality.imbalance],
    ))
}
