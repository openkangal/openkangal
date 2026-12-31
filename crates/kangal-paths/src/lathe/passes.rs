// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways of an insert (docs/design/turning-paths.md, "Rough", "Finish"): in
//! even depths along the axis, along the outline, across the front, and off.

use super::insert::{rest, way, Insert};
use super::outline::Outline;
use super::Step;
use glam::DVec2;

/// How far the tool leaves the metal at the end of a cut, mm.
const OFF: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    /// Radius of the raw bar, and how far it stands out before the part.
    pub bar: f64,
    pub before: f64,
    /// Deeper each time, at most.
    pub deep: f64,
    /// Left standing on all sides.
    pub left: f64,
    /// mm a turn.
    pub feed: f64,
    /// The point goes no nearer to the chuck.
    pub to: f64,
    /// Beside the metal when it does not cut.
    pub clear: f64,
    pub sag: f64,
}

/// The equal depths that take `whole` in cuts no deeper than `deep`.
pub fn cuts(whole: f64, deep: f64) -> (usize, f64) {
    let n = (whole / deep - 1e-9).ceil().max(0.0);
    (n as usize, if n > 0.0 { whole / n } else { 0.0 })
}

/// A stretch of the middle of the nose, from the front to the chuck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stretch {
    pub from: f64,
    pub to: f64,
    /// It begins before the part, not behind a wall.
    pub open: bool,
}

/// Where along `from` to `to` (falling) the middle may be at the radius `r`.
pub(super) fn stretches(low: &dyn Fn(f64) -> f64, r: f64, from: f64, to: f64) -> Vec<Stretch> {
    let n = ((from - to) / 0.1).ceil().max(1.0) as usize;
    let is = |z: f64| low(z) <= r + 1e-9;
    let edge = |mut free: f64, mut shut: f64| {
        for _ in 0..50 {
            let m = 0.5 * (free + shut);
            match is(m) {
                true => free = m,
                false => shut = m,
            }
        }
        free
    };
    let at = |k: usize| from + (to - from) * k as f64 / n as f64;
    let mut out = Vec::new();
    let mut open = is(from).then_some((from, true));
    for k in 1..=n {
        match (open, is(at(k))) {
            (None, true) => open = Some((edge(at(k), at(k - 1)), false)),
            (Some((f, o)), false) => {
                out.push(Stretch {
                    from: f,
                    to: edge(at(k - 1), at(k)),
                    open: o,
                });
                open = None;
            }
            _ => {}
        }
    }
    out.extend(open.map(|(from, open)| Stretch { from, to, open }));
    out.retain(|s| s.from - s.to > 1e-6);
    out
}

impl Turning {
    /// Where the middle of the nose begins, before the bar.
    fn start(&self, outline: &Outline, insert: &Insert) -> f64 {
        outline.front() + self.before + self.clear + insert.nose
    }

    /// Along the axis in even depths, then once along the outline to take the
    /// stairs. `can` is what the insert reaches of the part.
    pub fn rough(&self, can: &Outline, insert: &Insert) -> Vec<Step> {
        let round = insert.nose + self.left;
        let low = |z: f64| rest(can, round, z);
        let (from, to) = (self.start(can, insert), self.to + insert.nose);
        // The lowest the point comes to on the part itself.
        let on = way(can, round, can.front(), to, self.sag);
        let least = on.iter().map(|p| p.y).fold(f64::INFINITY, f64::min) - insert.nose;
        let (n, step) = cuts(self.bar - least.max(0.0), self.deep);
        let up = self.bar + self.clear;
        let point = |z: f64, r: f64| insert.point(DVec2::new(z, r + insert.nose));
        let cut = |to: DVec2| Step::Cut {
            to,
            feed: self.feed,
        };
        let mut out = Vec::new();
        for k in 1..=n {
            let r = self.bar - step * k as f64;
            for s in stretches(&low, r + insert.nose, from, to) {
                // Straight out first: aslant it would go through a wall.
                let last = out.last().map(Step::end);
                if let Some(at) = last.filter(|at| at.y < up) {
                    out.push(Step::Rapid(DVec2::new(at.x, up)));
                }
                if s.open {
                    out.push(Step::Rapid(point(s.from, up)));
                    out.push(Step::Rapid(point(s.from, r)));
                } else {
                    // Behind a wall it goes in along what it can reach there.
                    let was = r + step + insert.nose;
                    let mut begin = s.from;
                    while begin < can.front() && low(begin) < was {
                        begin = (begin + 0.02).min(can.front());
                    }
                    let into = way(can, round, begin, s.from, self.sag);
                    out.push(Step::Rapid(point(begin, up)));
                    out.extend(into.into_iter().map(|p| cut(insert.point(p))));
                    out.push(cut(point(s.from, r)));
                }
                out.push(cut(point(s.to, r)));
                let off = DVec2::splat(OFF.min(s.from - s.to));
                let away = point(s.to, r) + off;
                out.push(cut(away));
                if s.open {
                    out.push(Step::Rapid(DVec2::new(point(s.from, r).x, away.y)));
                } else {
                    out.push(Step::Rapid(DVec2::new(away.x, up)));
                }
            }
        }
        out.extend(self.along(can, insert));
        out
    }

    /// Once along the outline, `left` away from it.
    pub fn along(&self, can: &Outline, insert: &Insert) -> Vec<Step> {
        let round = insert.nose + self.left;
        // Just where the nose begins to touch the front edge.
        let first = can.front() + round * (1.0 - 1e-9);
        let points = way(can, round, first, self.to + insert.nose, self.sag);
        let Some(p) = points.first().map(|p| insert.point(*p)) else {
            return Vec::new();
        };
        let up = self.bar + self.clear;
        let start = self.start(can, insert) - insert.nose;
        let mut out = vec![
            Step::Rapid(DVec2::new(start, up)),
            Step::Rapid(DVec2::new(start, p.y)),
        ];
        out.extend(points.iter().map(|p| Step::Cut {
            to: insert.point(*p),
            feed: self.feed,
        }));
        let last = out[out.len() - 1].end();
        out.push(Step::Rapid(DVec2::new(last.x, up)));
        out
    }

    /// Across the front, from outside to the axis, down to `left` before the part.
    pub fn face(&self, can: &Outline, insert: &Insert) -> Vec<Step> {
        let (n, step) = cuts(self.before - self.left, self.deep);
        // One at least: the front is to be flat.
        let (n, step) = if n == 0 { (1, 0.0) } else { (n, step) };
        let top = can.front() + self.left + step * n as f64;
        let up = self.bar + self.clear;
        let mut out = Vec::new();
        for k in 1..=n {
            let z = top - step * k as f64;
            let high = z + step + self.clear;
            out.push(Step::Rapid(DVec2::new(high, up)));
            out.push(Step::Rapid(DVec2::new(z, up)));
            // The middle of the nose has to get to the axis.
            out.push(Step::Cut {
                to: DVec2::new(z, -insert.nose),
                feed: self.feed,
            });
            // Slowly out: a little cone may stand on the axis.
            out.push(Step::Cut {
                to: DVec2::new(high, -insert.nose),
                feed: self.feed,
            });
            out.push(Step::Rapid(DVec2::new(high, up)));
        }
        out
    }

    /// Off the bar behind the part with a straight tool `wide`, its corner next
    /// to the chuck is measured. Slower near the axis.
    pub fn off(&self, back: f64, wide: f64) -> Vec<Step> {
        let z = back - wide;
        let up = self.bar + self.clear;
        let slow = 2.5_f64.min(self.bar);
        vec![
            Step::Rapid(DVec2::new(z, up)),
            Step::Cut {
                to: DVec2::new(z, slow),
                feed: self.feed,
            },
            Step::Cut {
                to: DVec2::new(z, -0.2),
                feed: 0.5 * self.feed,
            },
            Step::Rapid(DVec2::new(z, up)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lathe::bar::{worst, Bar};
    use crate::lathe::outline::tests::shaft;
    use std::f64::consts::PI;

    fn turning() -> Turning {
        Turning {
            bar: 30.0,
            before: 0.0,
            deep: 2.5,
            left: 0.5,
            feed: 0.2,
            to: -120.0,
            clear: 2.0,
            sag: 0.002,
        }
    }

    const SHARP: Insert = Insert {
        nose: 0.0,
        behind: 0.55,
        before: 1.62,
    };

    /// 60 across, 120 long, to 30, 45 and 56: six depths of 2.4167.
    #[test]
    fn the_depths_of_a_stepped_shaft() {
        let t = turning();
        let all = t.rough(&shaft(), &SHARP);
        let mut at = DVec2::ZERO;
        let mut taken = 0.0;
        let mut long = Vec::new();
        let along = t.along(&shaft(), &SHARP).len();
        for s in &all[..all.len() - along] {
            let to = s.end();
            let level = matches!(s, Step::Cut { .. }) && (to.y - at.y).abs() < 1e-9;
            if level {
                let own = -to.x;
                let was = to.y + 14.5 / 6.0;
                taken += PI * (was * was - to.y * to.y) * own;
                long.push(own);
            }
            at = to;
        }
        assert_eq!(long.len(), 6, "{long:?}");
        // At 22.75 the round of 0.5 about the edge at 22.5 lets it go farther.
        let more = 0.5 - 0.1875f64.sqrt();
        for (a, b) in long.iter().zip([79.5, 79.5, 39.5 + more, 39.5, 39.5, 39.5]) {
            assert!((a - b).abs() < 1e-6, "{long:?}");
        }
        let was = 22.75 + 14.5 / 6.0;
        let want = 115_377.13 + PI * (was * was - 22.75 * 22.75) * more;
        assert!((taken - want).abs() < 0.01, "{taken}");
    }

    /// Rough and finish with a round nose: the bar comes down to the shaft but for
    /// the rounds at its shoulders, and no way goes into it.
    #[test]
    fn a_shaft_comes_out_of_its_bar() {
        let insert = Insert {
            nose: 0.8,
            behind: 34f64.to_radians(),
            before: 93f64.to_radians(),
        };
        let part = shaft();
        let can = insert.reaches(&part);
        let t = Turning {
            before: 3.0,
            ..turning()
        };
        let last = Turning { left: 0.0, ..t };
        let mut all = t.face(&can, &insert);
        all.extend(t.rough(&can, &insert));
        all.extend(last.face(&can, &insert));
        all.extend(last.along(&can, &insert));
        assert_eq!(worst(&all, &part, &insert, 0.01), None);
        let mut bar = Bar::new(30.0, 3.0, -120.0, 0.05);
        assert_eq!(bar.run(&all, &insert), None);
        let rounds = 0.8 * 0.8 * (1.0 - PI / 4.0) * 2.0 * PI * (15.2 + 22.7);
        let want = 148_880.08 + PI * 900.0 * 3.0 - rounds;
        assert!(
            (bar.removed() / want - 1.0).abs() < 2e-3,
            "{}",
            bar.removed()
        );
    }

    #[test]
    fn a_groove_is_entered_along_what_the_insert_reaches() {
        let p = [
            (0.0, 20.0),
            (-10.0, 20.0),
            (-10.0, 15.0),
            (-30.0, 15.0),
            (-30.0, 20.0),
            (-40.0, 20.0),
        ];
        let part = Outline::new(p.map(DVec2::from).to_vec());
        let insert = Insert {
            nose: 0.4,
            behind: 34f64.to_radians(),
            before: 93f64.to_radians(),
        };
        let can = insert.reaches(&part);
        let t = Turning {
            bar: 20.5,
            deep: 1.0,
            left: 0.2,
            to: -40.0,
            ..turning()
        };
        let all = t.rough(&can, &insert);
        assert_eq!(worst(&all, &part, &insert, 0.01), None);
        let mut bar = Bar::new(20.5, 0.0, -40.0, 0.05);
        assert_eq!(bar.run(&all, &insert), None);
        assert!((bar.radius(-25.0) - 15.2).abs() < 0.01);
    }
}
