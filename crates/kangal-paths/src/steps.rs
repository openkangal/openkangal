// SPDX-License-Identifier: AGPL-3.0-or-later
//! A raw piece that is handed on from one tool to the next (docs/design/
//! tool-paths.md, "One program of several paths"): heights on a grid, seen from
//! above. It is a box or any body; what one step took is gone for the next.

use crate::field::Crash;
use crate::grid::{apart, parts};
use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// The most cells along one side.
const MOST: f64 = 320.0;
/// A rapid move less deep in the metal than this is rounding, mm.
const LITTLE: f64 = 0.01;

/// The end of a tool: a flat disc, or a cone `end` high at its whole width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub radius: f64,
    pub end: f64,
}

#[derive(Clone, Debug)]
pub struct Raw {
    lo: DVec2,
    cell: DVec2,
    size: [usize; 2],
    /// Nothing is counted below it.
    bottom: f64,
    /// Where nothing stands it is `bottom`.
    heights: Vec<f64>,
}

impl Raw {
    fn empty(lo: DVec3, hi: DVec2, cell: f64) -> Raw {
        let span = (hi - lo.xy()).max(DVec2::splat(1e-6));
        let (size, cell) = parts(span, cell, MOST);
        Raw {
            lo: lo.xy(),
            cell,
            size,
            bottom: lo.z,
            heights: vec![lo.z; size[0] * size[1]],
        }
    }

    /// A box, in cells of about `cell` or larger ones.
    pub fn block(lo: DVec3, hi: DVec3, cell: f64) -> Raw {
        let mut out = Raw::empty(lo, hi.xy(), cell);
        out.heights.fill(hi.z);
        out
    }

    /// Any closed body of `triangles`; hollows below its top are counted full.
    /// `None`: there is no triangle.
    pub fn body(triangles: &[[DVec3; 3]], cell: f64) -> Option<Raw> {
        let mut all = triangles.iter().flatten();
        let first = *all.next()?;
        let (lo, hi) = all.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let mut out = Raw::empty(lo, hi.xy(), cell);
        for t in triangles {
            out.raise(t);
        }
        Some(out)
    }

    fn middle(&self, i: usize, j: usize) -> DVec2 {
        self.lo + (DVec2::new(i as f64, j as f64) + 0.5) * self.cell
    }

    /// The cells whose middles lie between `lo` and `hi`.
    fn between(&self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = (usize, usize)> {
        let (a, b) = ((lo - self.lo) / self.cell, (hi - self.lo) / self.cell);
        let from = |v: f64| (v - 0.5 - 1e-9).ceil().max(0.0) as usize;
        let to = |v: f64, n: usize| ((v - 0.5 + 1e-9).floor() + 1.0).clamp(0.0, n as f64) as usize;
        let columns = from(a.x)..to(b.x, self.size[0]);
        let rows = from(a.y)..to(b.y, self.size[1]);
        rows.flat_map(move |j| columns.clone().map(move |i| (i, j)))
    }

    /// No cell is lower than the triangle `t` over its middle.
    fn raise(&mut self, t: &[DVec3; 3]) {
        let [a, b, c] = t.map(|p| p.xy());
        let whole = (b - a).perp_dot(c - a);
        // A wall: the top beside it tells the height.
        if whole.abs() < 1e-12 {
            return;
        }
        for (i, j) in self.between(a.min(b).min(c), a.max(b).max(c)) {
            let p = self.middle(i, j);
            let v = (p - a).perp_dot(c - a) / whole;
            let w = (b - a).perp_dot(p - a) / whole;
            if v < -1e-9 || w < -1e-9 || v + w > 1.0 + 1e-9 {
                continue;
            }
            let z = t[0].z + v * (t[1].z - t[0].z) + w * (t[2].z - t[0].z);
            let h = &mut self.heights[j * self.size[0] + i];
            *h = h.max(z);
        }
    }

    /// The highest metal there is.
    pub fn top(&self) -> f64 {
        self.heights.iter().copied().fold(self.bottom, f64::max)
    }

    /// The metal that stands, mm3.
    pub fn volume(&self) -> f64 {
        let high: f64 = self.heights.iter().map(|h| h - self.bottom).sum();
        high * self.cell.x * self.cell.y
    }

    /// The deepest `tip` is in the metal at `at`, which it cuts away.
    fn cut(&mut self, at: DVec3, tip: &Tip) -> f64 {
        let r = tip.radius;
        let mut deep = 0.0f64;
        for (i, j) in self.between(at.xy() - r, at.xy() + r) {
            let far = self.middle(i, j).distance(at.xy());
            if far > r {
                continue;
            }
            let z = (at.z + tip.end * far / r).max(self.bottom);
            let h = &mut self.heights[j * self.size[0] + i];
            deep = deep.max(*h - z);
            *h = h.min(z);
        }
        deep
    }

    /// Cuts along `moves`, from `before` when the tool was somewhere; the rapid
    /// moves that go through metal. A step no longer than half a cell is taken
    /// at a time.
    pub fn run(&mut self, moves: &[Move], tip: &Tip, before: Option<DVec3>) -> Vec<Crash> {
        let top = self.top();
        let mut out = Vec::new();
        let mut at = before;
        for m in plain(moves) {
            let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
            let Some(way) = seen_from_above(&m, was) else {
                continue;
            };
            let to = m.end(was);
            at = Some(to);
            if was.z.min(to.z) >= top {
                continue;
            }
            let n = (way.length() / apart(self.cell)).ceil().max(1.0) as usize;
            let mut worst: Option<Crash> = None;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let place = way.at(t);
                let deep = self.cut(place.extend(was.z + (to.z - was.z) * t), tip);
                let fast = matches!(m, Move::Rapid(_)) && deep > LITTLE;
                if fast && worst.is_none_or(|w| deep > w.deep) {
                    worst = Some(Crash { place, deep });
                }
            }
            out.extend(worst);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const MILL: Tip = Tip {
        radius: 5.0,
        end: 0.0,
    };

    fn line(x: f64, y: f64, z: f64) -> Move {
        Move::Line {
            to: DVec3::new(x, y, z),
            feed: 100.0,
        }
    }

    /// A slot 10 wide and 4 deep along 40, all across, then one 6 deep over it.
    fn slot(z: f64) -> Vec<Move> {
        let far = |x: f64, z: f64| Move::Rapid(DVec3::new(x, 10.0, z));
        vec![
            far(-8.0, 20.0),
            line(-8.0, 10.0, z),
            line(48.0, 10.0, z),
            far(48.0, 20.0),
        ]
    }

    /// 40 x 20 x 10: what both steps take is what the deeper one takes alone,
    /// and a rapid move is free only where the step before it was.
    #[test]
    fn a_step_finds_what_the_one_before_left() {
        let new = || {
            Raw::block(
                DVec3::new(0.0, 0.0, -10.0),
                DVec3::new(40.0, 20.0, 0.0),
                0.125,
            )
        };
        let mut raw = new();
        assert!((raw.volume() - 8000.0).abs() < 1e-6);
        assert!(raw.run(&slot(-4.0), &MILL, None).is_empty());
        assert!((raw.volume() - (8000.0 - 1600.0)).abs() < 1e-6);
        let fast = [
            Move::Rapid(DVec3::new(-8.0, 10.0, -4.0)),
            Move::Rapid(DVec3::new(48.0, 10.0, -4.0)),
        ];
        assert!(raw.run(&fast, &MILL, None).is_empty());
        let found = new().run(&fast, &MILL, None);
        assert!((found[0].deep - 4.0).abs() < 1e-9, "{found:?}");
        assert!(raw.run(&slot(-6.0), &MILL, None).is_empty());
        let mut alone = new();
        alone.run(&slot(-6.0), &MILL, None);
        assert_eq!(raw.volume(), alone.volume());
        assert!((raw.volume() - (8000.0 - 2400.0)).abs() < 1e-6);
        // Cells that do not go into its sides do not make a box larger.
        let odd = Raw::block(DVec3::ZERO, DVec3::new(100.0, 60.0, 12.0), 0.375);
        assert!((odd.volume() - 72_000.0).abs() < 1e-6);
        // The way from one step to the next is looked at, too.
        let next = [Move::Rapid(DVec3::new(20.0, 2.0, 20.0))];
        let from = Some(DVec3::new(20.0, 18.0, -20.0));
        assert!(!new().run(&next, &MILL, from).is_empty());
    }

    /// A cone 3 high and 5 in radius under a hole 6 deep takes pi r2 (6 + 3 / 3).
    #[test]
    fn the_tip_of_a_drill_is_a_cone() {
        let mut raw = Raw::block(
            DVec3::new(0.0, 0.0, -10.0),
            DVec3::new(20.0, 20.0, 0.0),
            0.0,
        );
        let tip = Tip {
            radius: 5.0,
            end: 3.0,
        };
        let moves = [
            Move::Rapid(DVec3::new(10.0, 10.0, 5.0)),
            line(10.0, 10.0, -9.0),
            Move::Rapid(DVec3::new(10.0, 10.0, 5.0)),
        ];
        assert!(raw.run(&moves, &tip, None).is_empty());
        let want = PI * 25.0 * (6.0 + 1.0);
        let got = 4000.0 - raw.volume();
        assert!((got / want - 1.0).abs() < 0.01, "{got} {want}");
    }

    /// A wedge 30 x 10, 0 to 6 high: half a box.
    #[test]
    fn a_body_is_a_raw_piece() {
        let p = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
        let floor = [
            p(0.0, 0.0, 0.0),
            p(30.0, 0.0, 0.0),
            p(30.0, 10.0, 0.0),
            p(0.0, 10.0, 0.0),
        ];
        let roof = [
            p(0.0, 0.0, 0.0),
            p(30.0, 0.0, 6.0),
            p(30.0, 10.0, 6.0),
            p(0.0, 10.0, 0.0),
        ];
        let two = |q: [DVec3; 4]| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]];
        let raw = Raw::body(&[two(floor), two(roof)].concat(), 0.1).unwrap();
        assert!((raw.volume() - 900.0).abs() < 1.0, "{}", raw.volume());
        assert!((raw.top() - 6.0).abs() < 0.02);
        assert!(Raw::body(&[], 0.1).is_none());
    }
}
