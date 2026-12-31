// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines only where the part is flat, heights only where it is steep (docs/
//! design/tool-paths-forms.md, "Flat and steep"). This file stands alone: without
//! it both go over the whole part.

use super::chain::Chain;
use super::skin::Over;
use super::stretches;
use glam::{DVec2, Vec3Swizzles};

/// How steep the way of the tip is at `x`, radians.
pub fn slope(on: &Over, x: DVec2) -> f64 {
    let d = 0.02 * on.cutter.radius();
    let rise = |way: DVec2| (on.tip(x + way * d) - on.tip(x - way * d)) / (2.0 * d);
    DVec2::new(rise(DVec2::X), rise(DVec2::Y)).length().atan()
}

/// What of `chains` lies no steeper than `limit`, or with `steep` no flatter, and
/// `more` beyond.
pub fn parted(chains: Vec<Chain>, on: &Over, limit: f64, steep: bool, more: f64) -> Vec<Chain> {
    let holds = |p: glam::DVec3| {
        let own = slope(on, p.xy());
        if steep {
            own >= limit
        } else {
            own <= limit
        }
    };
    stretches::of(chains, on.cutter.radius() / 6.0, more, &holds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::cutter::Cutter;
    use crate::form::finish::by_lines;
    use crate::form::skin::Skin;
    use glam::DVec3;

    /// Flat for 20, then up at 60 degrees for 10.
    #[test]
    fn a_floor_and_a_slope_come_apart() {
        let up = 10.0 * 3f64.sqrt();
        let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
        let four = |x: [f64; 2], z: [f64; 2]| {
            let c = [
                at(x[0], 0.0, z[0]),
                at(x[1], 0.0, z[1]),
                at(x[1], 10.0, z[1]),
                at(x[0], 10.0, z[0]),
            ];
            [[c[0], c[1], c[2]], [c[0], c[2], c[3]]]
        };
        let floor = four([0.0, 20.0], [0.0, 0.0]);
        let slope_ = four([20.0, 30.0], [0.0, up]);
        let skin = Skin::new(floor.into_iter().chain(slope_));
        let on = Over {
            skin: &skin,
            cutter: Cutter::ball(2.0),
            left: 0.0,
            away: None,
            lowest: 0.0,
        };
        // The ball leaves the floor r tan 30 before the corner.
        let turns = 20.0 - 2.0 * 30f64.to_radians().tan();
        let (lo, hi) = (DVec2::new(0.0, 5.0), DVec2::new(28.0, 5.1));
        let all = || by_lines(&on, lo, hi, 0.0, 1.0, 0.005);
        let limit = 45f64.to_radians();
        for c in parted(all(), &on, limit, false, 0.0) {
            let end = c.points.iter().map(|p| p.x).fold(0.0, f64::max);
            assert!((end - turns).abs() < 0.5, "{end} {turns}");
        }
        for c in parted(all(), &on, limit, true, 0.0) {
            let from = c.points.iter().map(|p| p.x).fold(99.0, f64::min);
            assert!((from - turns).abs() < 0.5, "{from} {turns}");
        }
        assert!((slope(&on, DVec2::new(24.0, 5.0)).to_degrees() - 60.0).abs() < 1e-6);
    }
}
