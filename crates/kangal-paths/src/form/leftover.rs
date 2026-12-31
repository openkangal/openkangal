// SPDX-License-Identifier: AGPL-3.0-or-later
//! Only where a larger cutter left something (docs/design/tool-paths-forms.md,
//! "What a larger cutter left"): the skins both would leave are laid side by
//! side on a grid. This file stands alone.

use super::chain::Chain;
use super::cutter::Cutter;
use super::skin::Over;
use super::stock::Stock;
use super::stretches;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// Where the smaller cutter still meets metal, node by node.
pub struct Leftover {
    grid: Stock,
    meets: Vec<bool>,
}

/// What a cutter leaves that goes everywhere it can.
fn skin_of(on: &Over, lo: DVec2, hi: DVec2, cell: f64) -> Stock {
    let top = on.skin.hi.z.max(on.lowest) + on.cutter.radius() + 1.0;
    let mut out = Stock::new(lo, hi, top, cell);
    for j in 0..out.size[1] {
        for i in 0..out.size[0] {
            let p = out.place(i, j);
            out.cut(p.extend(on.tip(p)), &on.cutter);
        }
    }
    out
}

impl Leftover {
    /// `on` is the smaller cutter; `before` left as much on the part as it does.
    /// Less than `least` (mm) does not count.
    pub fn new(on: &Over, before: Cutter, least: f64, lo: DVec2, hi: DVec2) -> Leftover {
        let radius = on.cutter.radius();
        let cell = (radius / 8.0).max(0.05);
        let more = before.radius();
        let (lo, hi) = (lo - more, hi + more);
        let own = skin_of(on, lo, hi, cell);
        let larger = Over {
            cutter: before,
            ..*on
        };
        let was = skin_of(&larger, lo, hi, cell);
        let mut meets = vec![false; own.heights.len()];
        let reach = (DVec2::splat(radius) / own.cell).ceil();
        let (across, along) = (reach.x as i64, reach.y as i64);
        let size = own.size.map(|n| n as i64);
        for (k, (is, had)) in own.heights.iter().zip(&was.heights).enumerate() {
            if had - is <= least {
                continue;
            }
            let (i, j) = (k as i64 % size[0], k as i64 / size[0]);
            for y in (j - along).max(0)..=(j + along).min(size[1] - 1) {
                for x in (i - across).max(0)..=(i + across).min(size[0] - 1) {
                    meets[(y * size[0] + x) as usize] = true;
                }
            }
        }
        Leftover { grid: own, meets }
    }

    pub fn meets(&self, p: DVec2) -> bool {
        let at = ((p - self.grid.lo) / self.grid.cell).round();
        let [x, y] = [at.x, at.y].map(|v| v.max(0.0) as usize);
        let [n, m] = self.grid.size;
        self.meets[y.min(m - 1) * n + x.min(n - 1)]
    }

    /// What of `chains` still cuts.
    pub fn parted(&self, chains: Vec<Chain>) -> Vec<Chain> {
        let holds = |p: DVec3| self.meets(p.xy());
        stretches::of(chains, self.grid.cell.min_element(), 0.0, &holds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::finish::by_lines;
    use crate::form::skin::Skin;

    /// Two slopes of 45 degrees that meet in a groove at x 0. A ball of 5 stops
    /// 5 (sqrt 2 - 1) above it; it touches both 5 / sqrt 2 beside it, and
    /// farther out it leaves nothing.
    #[test]
    fn a_smaller_ball_goes_only_along_the_groove() {
        let c = |x: f64, y: f64| DVec3::new(x, y, x.abs());
        let half = |s: f64| {
            let [a, b, e, f] = [
                c(0.0, 0.0),
                c(20.0 * s, 0.0),
                c(20.0 * s, 30.0),
                c(0.0, 30.0),
            ];
            [[a, b, e], [a, e, f]]
        };
        let skin = Skin::new(half(1.0).into_iter().chain(half(-1.0)));
        let on = Over {
            skin: &skin,
            cutter: Cutter::ball(1.0),
            left: 0.0,
            away: None,
            lowest: 0.0,
        };
        let (lo, hi) = (DVec2::new(-15.0, 5.0), DVec2::new(15.0, 25.0));
        let left = Leftover::new(&on, Cutter::ball(5.0), 0.02, lo, hi);
        assert!(left.meets(DVec2::new(0.0, 15.0)));
        assert!(!left.meets(DVec2::new(8.0, 15.0)));
        let ways = left.parted(by_lines(&on, lo, hi, 0.0, 1.0, 0.01));
        assert!(ways.len() >= 20);
        for p in ways.iter().flat_map(|c| &c.points) {
            assert!(p.x.abs() < 5.0 / 2f64.sqrt() + 1.5, "{p}");
        }
    }
}
