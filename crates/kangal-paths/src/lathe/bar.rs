// SPDX-License-Identifier: AGPL-3.0-or-later
//! The raw bar as its radius over the axis, cut move by move, and whether the
//! insert goes into the part (docs/design/turning-paths.md, "Watching the cut").

use super::insert::{rest, Insert};
use super::outline::Outline;
use super::Step;
use glam::DVec2;
use std::f64::consts::PI;

/// A place where something is wrong, and by how much, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    /// (z, r) of the measured point.
    pub at: DVec2,
    pub deep: f64,
}

#[derive(Clone, Debug)]
pub struct Bar {
    whole: f64,
    front: f64,
    cell: f64,
    /// At the middle of each cell from the front.
    radii: Vec<f64>,
}

/// The places along a step, close enough for `cell`.
fn places(from: DVec2, to: DVec2, cell: f64) -> impl Iterator<Item = DVec2> {
    let n = (from.distance(to) / cell).ceil().max(1.0) as usize;
    (0..=n).map(move |k| from.lerp(to, k as f64 / n as f64))
}

impl Bar {
    pub fn new(radius: f64, front: f64, back: f64, cell: f64) -> Bar {
        let n = ((front - back) / cell).ceil().max(1.0);
        Bar {
            whole: radius,
            front,
            cell: (front - back) / n,
            radii: vec![radius; n as usize],
        }
    }

    pub fn radius(&self, z: f64) -> f64 {
        let k = ((self.front - z) / self.cell).max(0.0) as usize;
        self.radii[k.min(self.radii.len() - 1)]
    }

    fn cut(&mut self, middle: DVec2, insert: &Insert) -> f64 {
        let mut deep = 0.0f64;
        for (k, r) in self.radii.iter_mut().enumerate() {
            let z = self.front - (k as f64 + 0.5) * self.cell;
            let Some(low) = insert.low(z - middle.x) else {
                continue;
            };
            let own = (middle.y + low).max(0.0);
            deep = deep.max(*r - own);
            *r = r.min(own);
        }
        deep
    }

    /// Cuts along `steps`; the worst rapid move through metal.
    pub fn run(&mut self, steps: &[Step], insert: &Insert) -> Option<Fault> {
        let mut at: Option<DVec2> = None;
        let mut out: Option<Fault> = None;
        for s in steps {
            let to = s.end();
            let from = at.unwrap_or(to);
            at = Some(to);
            for p in places(from, to, 2.0 * self.cell) {
                let deep = self.cut(insert.middle(p), insert);
                let crash = matches!(s, Step::Rapid(_)) && deep > 0.05;
                if crash && out.is_none_or(|w| deep > w.deep) {
                    out = Some(Fault { at: p, deep });
                }
            }
        }
        out
    }

    /// mm3.
    pub fn removed(&self) -> f64 {
        let one = |r: &f64| self.whole * self.whole - r * r;
        PI * self.cell * self.radii.iter().map(one).sum::<f64>()
    }
}

/// Where nose or edges are deepest in `part` along `steps`, rapid ones too; less
/// than `within` does not count.
pub fn worst(steps: &[Step], part: &Outline, insert: &Insert, within: f64) -> Option<Fault> {
    let touched = insert.touches(part);
    // The nose without a skin of `within`; what a sharper one has not of it is
    // taken off the depth.
    let nose = (insert.nose - within).max(0.0);
    let sharp = (within - insert.nose).max(0.0);
    let mut at: Option<DVec2> = None;
    let mut out: Option<Fault> = None;
    for s in steps {
        let to = s.end();
        let from = at.unwrap_or(to);
        at = Some(to);
        for p in places(from, to, 0.05) {
            let m = insert.middle(p);
            let deep = rest(&touched, nose, m.x) - m.y - sharp;
            // Before the front nothing is there to be cut into.
            let beside = m.x - nose >= part.front();
            if !beside && deep > 1e-9 && out.is_none_or(|w| deep > w.deep) {
                out = Some(Fault { at: p, deep });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lathe::outline::tests::shaft;

    #[test]
    fn a_way_into_the_part_and_a_rapid_one_through_metal_are_found() {
        let insert = Insert {
            nose: 0.4,
            behind: 0.6,
            before: 1.62,
        };
        let steps = [
            Step::Rapid(DVec2::new(3.0, 14.9)),
            Step::Cut {
                to: DVec2::new(-30.0, 14.9),
                feed: 0.2,
            },
        ];
        let found = worst(&steps, &shaft(), &insert, 0.01).unwrap();
        assert!((found.deep - 0.1).abs() < 0.012, "{found:?}");
        let fast = [steps[0].clone(), Step::Rapid(DVec2::new(-30.0, 14.9))];
        let mut bar = Bar::new(30.0, 0.0, -120.0, 0.1);
        let crash = bar.run(&fast, &insert).unwrap();
        assert!((crash.deep - 15.1).abs() < 0.2, "{crash:?}");
    }
}
