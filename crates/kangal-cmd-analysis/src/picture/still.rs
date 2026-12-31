// SPDX-License-Identifier: AGPL-3.0-or-later
//! A result without the movement of all its bodies as one: what is left is
//! how the part deforms.

use super::Solved;
use glam::DVec3;
use kangal_post::RigidMove;
use std::sync::Arc;

impl Solved {
    /// The movement of all nodes as one body in `step`; `None` without
    /// displacements and where no turn fits best.
    pub(crate) fn whole_move(&self, step: usize) -> Option<RigidMove> {
        let moved = &self.fields.steps.get(step)?.displacement;
        RigidMove::of(&self.fields.skin.nodes, moved)
    }

    /// The same result with the displacements of `step` less that movement.
    /// Its stresses stay those that were computed.
    pub(crate) fn still(&self, step: usize) -> Option<Solved> {
        let whole = self.whole_move(step)?;
        let mut out = self.clone();
        let nodes = self.fields.skin.nodes.iter();
        let fields = Arc::make_mut(&mut out.fields);
        let moved = &mut fields.steps.get_mut(step)?.displacement;
        for (p, d) in nodes.zip(moved.iter_mut()) {
            *d = whole.left(*p, *d);
        }
        // Those of single elements are worked out from the displacements, for
        // small turns: they are not read from these.
        out.means_alone = Some("ana_means_still");
        for p in &mut out.parts {
            p.inside = p.inside.take().map(|i| i.with_means_alone());
        }
        Some(out)
    }
}

/// How far `turn` goes, degrees, and about which direction.
pub(crate) fn turned(whole: &RigidMove) -> (f64, DVec3) {
    let (axis, angle) = whole.turn.to_axis_angle();
    // The short way round.
    match angle > std::f64::consts::PI {
        true => ((std::f64::consts::TAU - angle).to_degrees(), -axis),
        false => (angle.to_degrees(), axis),
    }
}
