// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does a cutter of any form go into the part (docs/design/
//! tool-paths-forms.md, "Into the part")? Looked at along every move, rapid ones
//! too, without asking how the path was made.

use super::cutter::Cutter;
use super::skin::Skin;
use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3};

/// A place where something stands in the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    pub place: DVec2,
    /// How much too low it is, mm.
    pub deep: f64,
}

/// The cutter without a skin of `by`: what is still in the part then is in it by
/// more than that.
fn thinner(c: &Cutter, by: f64) -> Cutter {
    let round = (c.round - by).max(0.0);
    Cutter {
        round,
        flat: (c.flat - (by - (c.round - round))).max(0.0),
    }
}

/// Places along `moves`, no farther than `step` from each other seen from above.
pub(super) fn places(moves: &[Move], step: f64) -> Vec<DVec3> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    for m in plain(moves) {
        let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
        let Some(way) = seen_from_above(&m, was) else {
            continue;
        };
        let to = m.end(was);
        at = Some(to);
        let n = (way.length() / step).ceil().max(1.0) as usize;
        out.extend((0..=n).map(|k| {
            let t = k as f64 / n as f64;
            way.at(t).extend(was.z + (to.z - was.z) * t)
        }));
    }
    out
}

/// The worst place along `moves`; what is less than `within` in the part does
/// not count.
pub fn worst(moves: &[Move], skin: &Skin, cutter: &Cutter, within: f64) -> Option<Fault> {
    let own = thinner(cutter, within);
    let mut out: Option<Fault> = None;
    for p in places(moves, (0.1 * cutter.radius()).clamp(0.02, 0.25)) {
        if p.z >= skin.hi.z {
            continue;
        }
        let place = p.truncate();
        let rest = skin.rest(place, &own).map_or(f64::NEG_INFINITY, |r| r.tip);
        let deep = rest - p.z - within;
        if deep > 1e-9 && out.is_none_or(|w| deep > w.deep) {
            out = Some(Fault { place, deep });
        }
    }
    out
}
