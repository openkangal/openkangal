// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the restraints of the parts mean in a blow.

use super::refuse;
use crate::AnalysisError;
use glam::DVec3;
use kangal_shell::{Hold as Held, Model, Place, TURN_X};
use std::collections::BTreeMap;

/// The directions in which each place cannot move, and those about which it
/// cannot turn.
#[derive(Default)]
pub(super) struct Stands {
    pub moves: BTreeMap<Place, Vec<DVec3>>,
    pub turns: BTreeMap<u32, Vec<DVec3>>,
}

impl Stands {
    pub fn of(model: &Model) -> Result<Stands, AnalysisError> {
        if !model.springs.is_empty() {
            return refuse(
                "a support that gives way is not followed in a blow: hold the part firmly, or \
                 leave the support out",
            );
        }
        let mut out = Stands::default();
        let axes = [DVec3::X, DVec3::Y, DVec3::Z];
        let mut put = |place: Place, turn: bool, direction: DVec3, value: f64| {
            if value != 0.0 {
                return refuse(
                    "a support that moves its face is not followed in a blow on thin parts: hold \
                     it at rest",
                );
            }
            match (place, turn) {
                (_, false) => out.moves.entry(place).or_default().push(direction),
                (Place::Point(p), true) => out.turns.entry(p).or_default().push(direction),
                // The nodes of a solid have no turning of their own.
                (Place::Solid { .. }, true) => {}
            }
            Ok(())
        };
        for Held {
            place,
            unknown,
            value,
        } in &model.holds
        {
            put(*place, *unknown >= TURN_X, axes[unknown % 3], *value)?;
        }
        for rail in &model.rails {
            put(rail.place, rail.turn, rail.direction, rail.value)?;
        }
        Ok(out)
    }

    /// Can point `p` not turn about `axis`?
    pub fn is_still(&self, p: u32, axis: DVec3) -> bool {
        let Some(own) = self.turns.get(&p) else {
            return false;
        };
        let mut square: Vec<DVec3> = Vec::new();
        let mut left = axis;
        for d in own {
            let d = square.iter().fold(*d, |d, s| d - d.dot(*s) * *s);
            if d.length() > 1e-6 {
                let d = d.normalize();
                left -= left.dot(d) * d;
                square.push(d);
            }
        }
        left.length() < 1e-3
    }
}
