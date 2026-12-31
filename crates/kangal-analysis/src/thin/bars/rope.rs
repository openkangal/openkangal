// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a bar that only pulls can be held and loaded with
//! (docs/design/frame-case.md, "Ropes").

use super::BarPart;
use crate::{Action, Hold};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::Load as Own;

/// Why this bar cannot be a rope.
pub(super) fn check(part: &BarPart) -> Result<(), &'static str> {
    if !part.shape.is_even() {
        return Err("a rope is drawn straight, with one section from end to end");
    }
    for r in part.restraints.iter().filter(|r| !r.faces.is_empty()) {
        if matches!(r.hold, Hold::Elastic { .. }) {
            return Err("a rope does not lie on an elastic support: hold its ends");
        }
    }
    let on_an_end = |f: &FaceId| part.shape.end_faces.iter().any(|end| end.contains(f));
    for l in &part.loads {
        match l.action {
            Action::Gravity { .. } | Action::Heat { .. } => continue,
            Action::Spin { .. } => return Err("the pull of a turn on a rope is not known"),
            Action::Remote { moment, at, .. } if moment != DVec3::ZERO || at.is_some() => {
                return Err("a rope takes no moment: load it with a force")
            }
            _ => {}
        }
        if !l.faces.iter().all(on_an_end) {
            return Err(
                "a rope is loaded at its ends, by its weight and by heat, not on its side: cut \
                 it where a load hangs",
            );
        }
    }
    Ok(())
}

/// The force of an end face stands on the line: its small moments turn nothing.
pub(super) fn bends_freely(loads: &mut [Own]) {
    for load in loads {
        if let Own::Force { moment, .. } = load {
            *moment = DVec3::ZERO;
        }
    }
}
