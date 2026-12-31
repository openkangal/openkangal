// SPDX-License-Identifier: AGPL-3.0-or-later
//! Straight in with a tool of even width (docs/design/turning-paths.md, "Groove"):
//! where the turning insert left metal. The measured corner is the one next to
//! the chuck, so the tool stands over `z` to `z + wide`.

use super::bar::Fault;
use super::outline::Outline;
use super::passes::{stretches, Turning};
use super::Step;
use glam::DVec2;

/// Of the width from one cut to the next, at most.
const NEXT: f64 = 0.8;

#[derive(Clone, Debug, PartialEq)]
pub struct Grooves {
    pub steps: Vec<Step>,
    pub count: usize,
    /// The most that stays standing in them, mm.
    pub stays: f64,
}

/// The cuts wherever `can`, what the insert before could make, is higher than
/// `part` by more than `least`.
pub fn grooves(part: &Outline, can: &Outline, wide: f64, least: f64, t: &Turning) -> Grooves {
    let floor = |z: f64| part.most(z, z + wide);
    let over = |z: f64| {
        let r = |o: &Outline| o.radius(z).unwrap_or(0.0);
        r(part) - r(can) + least
    };
    let up = t.bar + t.clear;
    let mut out = Grooves {
        steps: Vec::new(),
        count: 0,
        stays: 0.0,
    };
    for s in stretches(&over, 0.0, part.front(), part.back()) {
        out.count += 1;
        let long = s.from - s.to;
        let mut at = Vec::new();
        if long <= wide {
            // Against that end where it gets deeper.
            let (a, b) = (s.from - wide, s.to);
            at.push(if floor(b) < floor(a) { b } else { a });
        } else {
            let n = ((long - wide) / (NEXT * wide)).ceil().max(1.0);
            let next = (long - wide) / n;
            at.extend((0..=n as usize).map(|k| s.from - wide - next * k as f64));
        }
        for z in &at {
            out.steps.push(Step::Rapid(DVec2::new(*z, up)));
            out.steps.push(Step::Cut {
                to: DVec2::new(*z, floor(*z)),
                feed: t.feed,
            });
            out.steps.push(Step::Rapid(DVec2::new(*z, up)));
        }
        let n = (long / 0.05).ceil().max(1.0) as usize;
        for k in 0..n {
            let z = s.from - long * (k as f64 + 0.5) / n as f64;
            let under = at.iter().filter(|a| (**a..=**a + wide).contains(&z));
            let low = under.map(|a| floor(*a)).fold(f64::INFINITY, f64::min);
            let was = can.radius(z).unwrap_or(0.0);
            let stays = low.min(was) - part.radius(z).unwrap_or(0.0);
            out.stays = out.stays.max(stays);
        }
    }
    out
}

/// How deep the tool goes into the part along `steps`, where that is most.
pub fn into(steps: &[Step], part: &Outline, wide: f64, within: f64) -> Option<Fault> {
    let mut at: Option<DVec2> = None;
    let mut out: Option<Fault> = None;
    for s in steps {
        let to = s.end();
        let from = at.unwrap_or(to);
        at = Some(to);
        let (lo, hi) = (from.x.min(to.x), from.x.max(to.x));
        let deep = part.most(lo, hi + wide) - from.y.min(to.y) - within;
        // Beside the part there is nothing to go into.
        let beside = lo >= part.front() || hi + wide <= part.back() + 1e-9;
        if !beside && deep > 1e-9 && out.is_none_or(|w| deep > w.deep) {
            out = Some(Fault { at: to, deep });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lathe::insert::Insert;

    fn groove(long: f64) -> Outline {
        let p = [
            (0.0, 20.0),
            (-10.0, 20.0),
            (-10.0, 15.0),
            (-10.0 - long, 15.0),
            (-10.0 - long, 20.0),
            (-60.0, 20.0),
        ];
        Outline::new(p.map(DVec2::from).to_vec())
    }

    const TURNING: Turning = Turning {
        bar: 21.0,
        before: 0.0,
        deep: 1.0,
        left: 0.0,
        feed: 0.05,
        to: -60.0,
        clear: 2.0,
        sag: 0.002,
    };

    #[test]
    fn the_triangle_behind_the_insert_is_taken_out() {
        let insert = Insert {
            nose: 0.8,
            behind: 34f64.to_radians(),
            before: 93f64.to_radians(),
        };
        let part = groove(20.0);
        let can = insert.reaches(&part);
        let all = grooves(&part, &can, 3.0, 0.02, &TURNING);
        assert_eq!(all.count, 1);
        assert!(all.stays < 1e-9, "{all:?}");
        assert_eq!(into(&all.steps, &part, 3.0, 0.01), None);
        let at: Vec<f64> = all.steps.chunks(3).map(|c| c[1].end().x).collect();
        assert!((at[0] + 13.0).abs() < 1e-6, "{at:?}");
        assert!(at.windows(2).all(|p| p[0] - p[1] <= 2.4 + 1e-9));
        // 8.002 wide, less where it is lower than 0.02.
        let want = -18.002 + 0.02 / 32f64.to_radians().tan();
        assert!((at[at.len() - 1] - want).abs() < 1e-2, "{at:?}");
    }

    #[test]
    fn a_groove_narrower_than_the_tool_stays_and_is_told() {
        let part = groove(2.0);
        let can = Outline::new(vec![DVec2::new(0.0, 20.0), DVec2::new(-60.0, 20.0)]);
        let all = grooves(&part, &can, 3.0, 0.02, &TURNING);
        assert_eq!(all.count, 1);
        assert!((all.stays - 5.0).abs() < 1e-9);
        assert_eq!(into(&all.steps, &part, 3.0, 0.01), None);
        let wrong = [Step::Rapid(DVec2::new(-12.0, 19.0))];
        let found = into(&wrong, &part, 3.0, 0.01).unwrap();
        assert!((found.deep - 0.99).abs() < 1e-9);
    }
}
