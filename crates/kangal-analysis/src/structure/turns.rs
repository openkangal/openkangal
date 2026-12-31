// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a small motion about a loaded state meets beside the stress, where the
//! loads turn the bodies about a line (docs/design/loaded-states.md, "Under
//! load and while turning"): a mass that moves out is pulled further out.

use super::check::refuse;
use super::masses::Pull;
use super::Load;
use crate::{Action, AnalysisError};
use glam::DVec3;
use kangal_fe::coupling::RigidMotion;

/// A motion may lie beside the axis by this part of its size, by rounding.
const BESIDE: f64 = 1e-6;

/// The lines body `b` turns about.
fn lines(loads: &[Load], b: usize) -> impl Iterator<Item = Pull> + '_ {
    let turns = |p: &Pull| p.speed != DVec3::ZERO;
    loads
        .iter()
        .filter_map(move |l| Pull::of(l, b))
        .filter(turns)
}

/// [`kangal_fe::Prestress::pull`] of body `b`.
pub(super) fn softening(loads: &[Load], b: usize) -> [f64; 9] {
    let mut out = [0.0; 9];
    for line in lines(loads, b) {
        let (w, square) = (line.speed, line.speed.length_squared());
        for (at, v) in out.iter_mut().enumerate() {
            let even = if at % 4 == 0 { square } else { 0.0 };
            *v += w[at / 3] * w[at % 3] - even;
        }
    }
    out
}

/// Does something turn?
pub(super) fn turns(loads: &[Load]) -> bool {
    let speed = |l: &Load| match l {
        Load::Spin { speed, .. } | Load::Turning { speed, .. } => *speed,
        _ => 0.0,
    };
    loads.iter().any(|l| speed(l) != 0.0)
}

/// Refuses motions nothing holds that leave the axis: turning throws the parts
/// out, so they have no place to vibrate about.
pub(super) fn check_free(
    loads: &[Load],
    motions: &[Vec<RigidMotion>],
) -> Result<(), AnalysisError> {
    let stays = |m: &RigidMotion, line: &Pull| {
        let axis = line.speed.normalize_or_zero();
        let (shift, turn) = (DVec3::from(m.shift), DVec3::from(m.turn));
        let arm = line.about - DVec3::from(m.about);
        let size = shift.length() + turn.length() * (1.0 + arm.length());
        let along = |v: DVec3| v.cross(axis).length() <= BESIDE * size;
        along(turn) && along(shift + turn.cross(arm))
    };
    let all = motions.iter().flat_map(|m| m.iter().enumerate());
    for (b, m) in all {
        if !lines(loads, b).all(|line| stays(m, &line)) {
            return Err(refuse(
                "what turns can move away from its axis without any resistance, so it has no \
                 place to vibrate about: hold it across the axis"
                    .into(),
            ));
        }
    }
    Ok(())
}

/// What a vibration about the state under `loads` leaves out.
pub(super) fn left_out(loads: &[Load], notes: &mut Vec<String>) {
    if turns(loads) {
        notes.push(
            "seen from what turns: the pull outwards and what it takes from the stiffness in the \
             plane of turning count, the forces of Coriolis do not; for a shaft take a rotor study"
                .into(),
        );
    }
    let presses = |l: &Load| match l {
        Load::Faces { action, .. } => matches!(action, Action::Pressure(_) | Action::Liquid { .. }),
        Load::Pressed(_) | Load::Spread(_) => true,
        _ => false,
    };
    if loads.iter().any(presses) {
        notes.push(
            "a pressure keeps its direction in a vibration: near the pressure that buckles a wall \
             its lowest frequencies are lower than told"
                .into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spin(speed: f64) -> Load {
        Load::Spin {
            point: DVec3::new(5.0, 0.0, 0.0),
            direction: DVec3::Z * 3.0,
            speed,
            spin_up: 0.0,
        }
    }

    #[test]
    fn a_turning_takes_from_what_lies_across_its_axis() {
        let own = softening(&[spin(2.0)], 0);
        assert_eq!(own, [-4.0, 0.0, 0.0, 0.0, -4.0, 0.0, 0.0, 0.0, 0.0]);
        let other = Load::Turning {
            bodies: vec![1],
            point: DVec3::ZERO,
            direction: DVec3::X,
            speed: 1.0,
        };
        assert_eq!(softening(std::slice::from_ref(&other), 0), [0.0; 9]);
        assert!(turns(&[other]) && !turns(&[spin(0.0)]));
    }

    #[test]
    fn only_motions_on_the_axis_may_be_free() {
        let motion = |shift: DVec3, turn: DVec3, about: DVec3| {
            let own = RigidMotion {
                shift: shift.into(),
                turn: turn.into(),
                about: about.into(),
            };
            check_free(&[spin(2.0)], &[vec![own]])
        };
        // Along the axis, about it, and the same seen from another point.
        assert!(motion(DVec3::Z, DVec3::ZERO, DVec3::ZERO).is_ok());
        assert!(motion(DVec3::ZERO, DVec3::Z, DVec3::X * 5.0).is_ok());
        assert!(motion(DVec3::Y * -5.0, DVec3::Z, DVec3::ZERO).is_ok());
        assert!(motion(DVec3::ZERO, DVec3::Z, DVec3::ZERO).is_err());
        assert!(motion(DVec3::X, DVec3::ZERO, DVec3::ZERO).is_err());
        assert!(motion(DVec3::ZERO, DVec3::X, DVec3::X * 5.0).is_err());
    }
}
