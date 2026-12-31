// SPDX-License-Identifier: AGPL-3.0-or-later
//! A way out made shorter (docs/design/way-out.md, "The search"): one found by
//! chance goes about more than it has to.

use super::motion::{Move, Pose};
use super::search::{Chance, Search};

impl Search<'_> {
    /// Fewer and shorter steps: what can be left out is, as long as `late` does
    /// not say stop. Every step stays free.
    pub fn shorter(&self, mut way: Vec<Pose>, late: &(dyn Fn() -> bool + Sync)) -> Vec<Pose> {
        // The first place it leaves straight from ends it.
        for i in 0..way.len().saturating_sub(2) {
            if late() {
                return way;
            }
            if let Some(out) = self.leaves(&way[i]) {
                way.truncate(i + 1);
                way.push(out);
                break;
            }
        }
        let mut chance = Chance::new(7);
        for round in 0..80 {
            if late() || way.len() < 3 {
                break;
            }
            // First whole steps, then any two points of the way.
            if round < 4 {
                self.leave_out(&mut way, late);
                continue;
            }
            let mut two = [0; 2].map(|_| (chance.below(way.len() - 1), chance.draw()));
            two.sort_by(|a, b| (a.0 as f64 + a.1).total_cmp(&(b.0 as f64 + b.1)));
            let [(i, g), (j, h)] = two;
            if i == j {
                continue;
            }
            let on = |i: usize, g| Move::between(way[i], way[i + 1]).at(g);
            let (a, b) = (on(i, g), on(j, h));
            let old = self.far(&a, &way[i + 1])
                + (i + 1..j)
                    .map(|k| self.far(&way[k], &way[k + 1]))
                    .sum::<f64>()
                + self.far(&way[j], &b);
            if self.far(&a, &b) < 0.98 * old && self.scene.goes(&Move::between(a, b)) {
                way.splice(i + 1..=j, [a, b]);
            }
        }
        self.leave_out(&mut way, late);
        way
    }

    /// From each place straight to the last one it gets to.
    fn leave_out(&self, way: &mut Vec<Pose>, late: &(dyn Fn() -> bool + Sync)) {
        let mut i = 0;
        while i + 2 < way.len() {
            for j in (i + 2..way.len()).rev() {
                if late() {
                    return;
                }
                let between = match j > i + 2 {
                    true => self.joins(way[i], way[j]),
                    // One place more would save nothing.
                    false => (self.scene.goes(&Move::between(way[i], way[j]))).then(Vec::new),
                };
                if let Some(between) = between {
                    way.splice(i + 1..j, between);
                    break;
                }
            }
            i += 1;
        }
    }
}
