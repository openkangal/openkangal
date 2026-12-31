// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long a path takes (docs/design/tool-paths.md, "Time"): the way of each
//! move by its own feed, and the waits.

use crate::moves::{plain, seen_from_above, Move};
use glam::DVec3;

/// Seconds for `moves`, without the changes of tools. `rapid`: how fast the
/// rapid moves go, mm/min.
pub fn seconds(moves: &[Move], rapid: f64) -> f64 {
    let mut at: Option<DVec3> = None;
    let mut out = 0.0;
    for m in plain(moves) {
        let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
        let to = m.end(was);
        let feed = match &m {
            Move::Rapid(_) => rapid,
            Move::Line { feed, .. } | Move::Arc { feed, .. } => *feed,
            Move::Wait(seconds) => {
                out += seconds;
                continue;
            }
            Move::Tool { .. } | Move::Turn { .. } | Move::Hole { .. } | Move::Note(_) => {
                continue;
            }
        };
        at = Some(to);
        let flat = seen_from_above(&m, was).map_or(0.0, |w| w.length());
        out += flat.hypot(to.z - was.z) / feed * 60.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;
    use std::f64::consts::PI;

    #[test]
    fn the_way_by_the_feed_and_the_waits() {
        let line = |x: f64, y: f64, z: f64, feed: f64| Move::Line {
            to: DVec3::new(x, y, z),
            feed,
        };
        let mut all = vec![
            // Where it begins is not known: no time for that.
            Move::Rapid(DVec3::ZERO),
            Move::Rapid(DVec3::new(100.0, 0.0, 0.0)),
            line(100.0, 30.0, -40.0, 600.0),
        ];
        // 100 at 6000 and 50 at 600.
        assert!((seconds(&all, 6000.0) - 6.0).abs() < 1e-9);
        // Faster rapid moves change only their own share.
        assert!((seconds(&all, 3000.0) - 7.0).abs() < 1e-9);
        // Half a turn of radius 10, then a wait.
        all.push(Move::Arc {
            to: DVec3::new(100.0, 50.0, -40.0),
            centre: DVec2::new(100.0, 40.0),
            ccw: true,
            feed: 300.0,
        });
        all.push(Move::Wait(1.5));
        let want = 6.0 + 10.0 * PI / 5.0 + 1.5;
        assert!((seconds(&all, 6000.0) - want).abs() < 1e-9);
    }
}
