// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cuts of an outer thread with flanks of 60 degrees (docs/design/
//! turning-paths.md, "Thread"): each takes the same area, along one flank.

use super::outline::Outline;
use super::Step;
use glam::DVec2;

/// The flank along which it goes in, half a degree inside the thread's own.
const FLANK: f64 = 29.5 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    /// Outer radius.
    pub radius: f64,
    pub pitch: f64,
    pub starts: usize,
    /// Where it begins and ends on the axis.
    pub from: f64,
    pub to: f64,
    pub cuts: usize,
    /// Cuts at the last depth once more.
    pub again: usize,
}

/// How deep an outer thread of the usual root is: 17/24 of the sharp height.
pub fn depth(pitch: f64) -> f64 {
    17.0 / 24.0 * 3f64.sqrt() / 2.0 * pitch
}

/// The depths of `cuts` that take the same area each.
pub fn depths(whole: f64, cuts: usize) -> Vec<f64> {
    let one = |k: usize| whole * (k as f64 / cuts as f64).sqrt();
    (1..=cuts).map(one).collect()
}

impl Thread {
    /// The way before it in which the slide gets to its speed.
    pub fn run_in(&self) -> f64 {
        3.0 * self.pitch * self.starts as f64
    }

    /// The way behind it in which the slide stops and the tool goes out.
    pub fn run_out(&self) -> f64 {
        2.0 * self.pitch * self.starts as f64
    }

    /// Is there room for the tool before and behind the thread on `part`?
    pub fn has_room(&self, part: &Outline) -> bool {
        let root = self.radius - depth(self.pitch);
        let before = self.from + self.run_in() + self.starts as f64 * self.pitch;
        // The tool is about as wide as a pitch.
        let behind = self.to - self.run_out() - self.pitch;
        part.most(self.from, before) <= root + 1e-6
            && part.most(behind, self.to) <= self.radius + 1e-6
    }

    /// All cuts; `clear` is how far over the bar the tool goes back.
    pub fn steps(&self, clear: f64) -> Vec<Step> {
        let sound = self.pitch > 0.0
            && self.starts > 0
            && self.cuts > 0
            && self.from > self.to
            && depth(self.pitch) < self.radius;
        if !sound {
            return Vec::new();
        }
        let whole = depth(self.pitch);
        let lead = self.pitch * self.starts as f64;
        let mut all = depths(whole, self.cuts);
        all.extend(std::iter::repeat_n(whole, self.again));
        let up = self.radius + clear;
        let end = self.to - self.run_out();
        let mut out = Vec::new();
        for start in 0..self.starts {
            let begin = self.from + self.run_in() + start as f64 * self.pitch;
            for deep in &all {
                // Nearer to the chuck the deeper it is.
                let z = begin + (whole - deep) * FLANK.tan();
                let r = self.radius - deep;
                out.push(Step::Rapid(DVec2::new(z, up)));
                out.push(Step::Rapid(DVec2::new(z, r)));
                out.push(Step::Thread {
                    to: DVec2::new(end, r),
                    lead,
                });
                out.push(Step::Rapid(DVec2::new(end, up)));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_cuts_of_a_thread_of_one_and_a_half() {
        let deep = depth(1.5);
        assert!((deep - 0.920_152).abs() < 1e-6);
        let want = [0.3757, 0.5312, 0.6506, 0.7513, 0.8400, 0.9202];
        for (a, b) in depths(deep, 6).iter().zip(want) {
            assert!((a - b).abs() < 5e-5, "{a}");
        }
        assert!((deep * FLANK.tan() - 0.5206).abs() < 5e-5);
    }

    #[test]
    fn every_cut_goes_down_the_same_flank() {
        let t = Thread {
            radius: 5.0,
            pitch: 1.5,
            starts: 2,
            from: 0.0,
            to: -20.0,
            cuts: 6,
            again: 1,
        };
        let all = t.steps(2.0);
        assert_eq!(all.len(), 2 * 7 * 4);
        let starts: Vec<DVec2> = all.chunks(4).map(|c| c[1].end()).collect();
        for p in starts[..6].windows(2) {
            let (z, r) = (p[0].x - p[1].x, p[0].y - p[1].y);
            assert!((z / r - FLANK.tan()).abs() < 1e-9);
        }
        // The second start lies one pitch beside the first.
        assert!((starts[7].x - starts[0].x - 1.5).abs() < 1e-12);
        assert!(matches!(all[2], Step::Thread { lead, .. } if lead == 3.0));
        assert_eq!(all[2].end().x, -26.0);
        // Behind it: 20 of thread, 6 to run out, a pitch for the tool.
        let pin = |long: f64| {
            let p = [(0.0, 5.0), (-long, 5.0), (-long, 9.0), (-60.0, 9.0)];
            Outline::new(p.map(DVec2::from).to_vec())
        };
        assert!(t.has_room(&pin(28.0)) && !t.has_room(&pin(27.0)));
        assert!(Thread { cuts: 0, ..t }.steps(2.0).is_empty());
    }
}
