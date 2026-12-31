// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the metal of a weld is, for the centre of gravity and the inertia of a
//! product (docs/design/welds.md): straight lines through the middle of its
//! section. Its section turns about nothing of its own.

use super::{Now, Run, Seam};
use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// A straight piece of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub ends: [DVec3; 2],
    /// mm3.
    pub volume: f64,
}

/// The metal of one weld.
#[derive(Clone, Debug, PartialEq)]
pub struct Metal {
    /// What it joins; of a weld in the document of a sub-product, the component
    /// that shows it.
    pub components: Vec<ComponentId>,
    /// kg/m3.
    pub density: f64,
    pub bars: Vec<Bar>,
}

impl Run {
    /// From where to where along its path there is metal, `start` and `end` left
    /// free, in pieces of `piece` when it is broken.
    pub fn metal(&self, start: f64, end: f64, piece: Option<f64>) -> Vec<[f64; 2]> {
        let (start, end) = if self.closed {
            (0.0, 0.0)
        } else {
            (start, end)
        };
        // Along the chords of an arc a little less than along itself.
        let drawn: f64 = self.path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let part = drawn / self.length;
        let whole = [start * part, (self.length - end) * part];
        let Some((row, piece)) = self.row.zip(piece) else {
            return vec![whole];
        };
        let at = |k: usize| start + row.rest + k as f64 * (piece + row.gap);
        let one = |k: usize| [at(k) * part, (at(k) + piece) * part];
        (0..row.count).map(one).collect()
    }

    /// Its metal through the middle of the section.
    fn bars(&self, w: &Seam) -> Vec<Bar> {
        let metal = self.metal(w.start, w.end, w.pieces.map(|p| p.length));
        let mut out = Vec::new();
        let mut at = 0.0;
        for (s, face) in self.path.windows(2).zip(&self.face) {
            let long = s[0].distance(s[1]);
            // The face of the bead and the corner are the section.
            let middle = [
                (s[0] + face[0] + face[1]) / 3.0,
                (s[1] + face[2] + face[3]) / 3.0,
            ];
            for [a, b] in &metal {
                let (a, b) = (a.max(at) - at, b.min(at + long) - at);
                if b > a && long > 0.0 {
                    let ends = [a, b].map(|t| middle[0].lerp(middle[1], t / long));
                    let volume = ends[0].distance(ends[1]);
                    out.push(Bar { ends, volume });
                }
            }
            at += long;
        }
        // Every mm holds the same.
        let long: f64 = out.iter().map(|b| b.volume).sum();
        out.iter_mut().for_each(|b| b.volume *= self.volume / long);
        out
    }
}

impl Metal {
    /// The metal of `w` as it lies `now`; `None`: it does not weigh or is
    /// nowhere.
    pub fn of(w: &Seam, now: &Now) -> Option<Metal> {
        if !now.weighs || now.volume <= 0.0 {
            return None;
        }
        let mut components: Vec<ComponentId> = w.elements().map(|r| r.component).collect();
        components.sort_unstable();
        components.dedup();
        Some(Metal {
            components,
            density: w.density,
            bars: now.runs.iter().flat_map(|r| r.bars(w)).collect(),
        })
    }

    /// The same in a product that shows its product as `component`, moved by
    /// `t`.
    pub fn below(&self, component: ComponentId, t: &Transform) -> Metal {
        let moved = |b: &Bar| Bar {
            ends: b.ends.map(|p| t.point(p)),
            ..*b
        };
        Metal {
            components: vec![component],
            density: self.density,
            bars: self.bars.iter().map(moved).collect(),
        }
    }
}
