// SPDX-License-Identifier: AGPL-3.0-or-later
//! How near the holder comes to the finished part (docs/design/
//! tool-paths-forms.md, "The holder"): at places along the path, how low its disc
//! may stand there. Nothing else is asked. This file stands alone.

use super::check::{places, Fault};
use super::cutter::Cutter;
use super::skin::Skin;
use crate::moves::Move;

/// A round body above the cutter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holder {
    pub radius: f64,
    /// How far above the tip it begins.
    pub from: f64,
}

impl Holder {
    /// Where it stands deepest in the part, by more than `within`.
    pub fn worst(&self, moves: &[Move], skin: &Skin, within: f64) -> Option<Fault> {
        let end = Cutter {
            flat: (self.radius - within).max(0.0),
            round: 0.0,
        };
        let mut out: Option<Fault> = None;
        for p in places(moves, (0.05 * self.radius).clamp(0.02, 0.25)) {
            let z = p.z + self.from;
            if z >= skin.hi.z {
                continue;
            }
            let place = p.truncate();
            let rest = skin.rest(place, &end).map_or(f64::NEG_INFINITY, |r| r.tip);
            let deep = rest - z - within;
            if deep > 1e-9 && out.is_none_or(|w| deep > w.deep) {
                out = Some(Fault { place, deep });
            }
        }
        out
    }
}
