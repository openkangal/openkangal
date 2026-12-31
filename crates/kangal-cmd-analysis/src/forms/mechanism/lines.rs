// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of the dialog: the joints of the mechanisms of the product, each
//! with the settings its kind has.

use crate::analysis_mechanism::MechanismNow;
use crate::analysis_source::Source;
use crate::forms::Entry;
use crate::kinematics::{Joint, JointKind};
use kangal_motion::Along;

const OF_TURN: &[&str] = &[
    "turn_speed",
    "turn_by",
    "torque",
    "idle_turn",
    "damping_turn",
    "spring_turn",
    "start_turn",
];
const OF_SLIDE: &[&str] = &[
    "slide_speed",
    "slide_by",
    "force",
    "idle_slide",
    "damping_slide",
    "spring_slide",
    "start_slide",
];
const OF_BOTH: &[&str] = &["moves", "within"];
const OF_PLAY: &[&str] = &["play", "play_stiffness", "play_bounce"];
const OF_FRICTION: &[&str] = &["coefficient", "radius", "length"];

/// What joint `j` is asked for; empty: nothing.
fn asks(j: &Joint) -> Vec<&'static str> {
    if j.kind == JointKind::Rigid || j.kind.couples().is_some() || j.kind.on_curve() {
        return Vec::new();
    }
    let mut out = Vec::new();
    match super::setting::main_motion(j) {
        Some(Along::Turn) => out.extend([OF_BOTH, OF_TURN].concat()),
        Some(Along::Slide) => out.extend([OF_BOTH, OF_SLIDE].concat()),
        None => out.push("damping_turn"),
    }
    out.extend(OF_FRICTION);
    if matches!(
        j.kind,
        JointKind::Revolute | JointKind::Cylindrical | JointKind::Spherical
    ) {
        out.extend(OF_PLAY);
    }
    if matches!(j.kind, JointKind::Revolute | JointKind::Cylindrical) {
        out.push("wear");
    }
    if !j.stops.is_empty() {
        out.push("bounce");
    }
    out
}

/// The joints of a mechanism the list shows, in its order.
pub(super) fn listed(now: &MechanismNow) -> Vec<&Joint> {
    let all = now.mechanism.joints.iter();
    all.filter(|j| !asks(j).is_empty()).collect()
}

pub(super) fn joints(source: &Source) -> Vec<Entry> {
    let several = source.mechanisms.len() > 1;
    let of = |m: &MechanismNow| -> Vec<Entry> {
        let line = |j: &Joint| {
            let asks = asks(j);
            (!asks.is_empty()).then(|| Entry {
                id: j.id.to_string(),
                name: match several {
                    true => format!("{}\\{}", m.mechanism.name, j.name),
                    false => j.name.clone(),
                },
                asks,
            })
        };
        m.mechanism.joints.iter().filter_map(line).collect()
    };
    source.mechanisms.iter().flat_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::MECHANISM;

    /// Every setting of the list is asked for by some joint, and there is
    /// none a joint asks for that the list does not have.
    #[test]
    fn joints_ask_for_what_there_is() {
        let rest: &[&str] = &["bounce", "wear"];
        let of = [OF_BOTH, OF_TURN, OF_SLIDE, OF_FRICTION, OF_PLAY, rest].concat();
        let settings = MECHANISM.list.as_ref().unwrap().settings;
        for s in settings {
            assert!(of.contains(&s.id), "no joint asks for {}", s.id);
        }
        assert_eq!(of.len(), settings.len());
    }
}
