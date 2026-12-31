// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the next step is.

use super::Way;
use crate::record::middle;
use crate::vec3::{dot, sub};
use crate::{Ending, Peak};

/// The stable step is worked out again after this many steps, or when the
/// nodes of an element have moved against each other by this part of its size.
const RECHECK: usize = 100;
const MOVED: f64 = 0.05;
/// A step may shrink to this part of the first one before an element counts
/// as crushed.
const SHRUNK: f64 = 1e-3;

impl Way<'_> {
    /// The largest part of its size by which the nodes of one element move
    /// against each other, per second. A body that turns or flies as a whole
    /// keeps the step its elements allow.
    pub(super) fn spread(&self) -> f64 {
        let mut out = 0.0f64;
        let bends = self.bodies.solids.iter().zip(&self.state.cells);
        for (solid, cells) in bends.filter(|s| !s.0.rigid) {
            for (e, _) in cells.iter().enumerate().filter(|c| c.1.whole) {
                let nodes = solid.particles.element(e);
                let v = |n: u32| self.state.v[solid.first + n as usize];
                let first = v(nodes[0]);
                let far = nodes[1..].iter().map(|&n| {
                    let off = sub(v(n), first);
                    dot(off, off)
                });
                let far = far.fold(0.0, kangal_field::larger).sqrt();
                out = out.max(far / solid.length(e));
            }
        }
        kangal_field::larger(out, self.thin.spread(&self.bodies, &self.state))
    }

    /// The longest step the elements allow, after those are taken out that ask for a
    /// shorter one than their body may.
    fn without_short(&mut self) -> f64 {
        let safety = self.study.settings.safety;
        let least = |b: &crate::Body| b.failure.step.map_or(0.0, |s| s * self.first / safety);
        let least: Vec<f64> = self.study.bodies.iter().map(least).collect();
        let each = self.steps.each(&self.bodies, &self.state);
        let (mut longest, mut short) = (f64::INFINITY, Vec::new());
        for (b, (own, least)) in each.into_iter().zip(least).enumerate() {
            for (e, step) in own.into_iter().enumerate() {
                if step < least {
                    short.push([b, e]);
                } else {
                    longest = longest.min(step);
                }
            }
        }
        if !short.is_empty() {
            let mut energy = 0.0;
            for [b, e] in &short {
                let cell = &mut self.state.cells[*b][*e];
                cell.whole = false;
                energy += cell.elastic;
            }
            self.short += short.len();
            self.without_broken(energy);
        }
        longest
    }

    pub(super) fn choose_step(&mut self, end: f64) -> Option<Ending> {
        if self.since >= RECHECK || self.moved > MOVED {
            let longest = self.without_short();
            let ends = self.bound.followers();
            let longest = (self.thin).longest(&self.bodies, &self.state, ends, longest);
            self.whole = self.study.settings.safety * longest;
            self.since = 0;
            self.moved = 0.0;
            if self.whole.is_nan() || self.whole <= SHRUNK * self.first {
                return Some(self.worst());
            }
        }
        let near = 1e-6 * self.first;
        while self.corners.last().is_some_and(|c| *c <= self.time + near) {
            self.corners.pop();
        }
        let left = end - self.time;
        let safety = self.study.settings.safety;
        // The springs of the contacts belong to the first step.
        let whole = (self.rooms).longest(&self.bodies, self.whole, safety);
        self.step = whole.min(self.first);
        // A room that is pressed to next to nothing.
        if self.step <= SHRUNK * self.first {
            return Some(Ending::Unstable);
        }
        self.range[0] = self.range[0].min(self.step);
        if left < self.step {
            self.step = left.max(near);
        }
        // Not two steps of which one is next to nothing.
        if let Some(corner) = self.corners.last().filter(|c| **c < end) {
            let way = corner - self.time;
            if way <= self.step {
                self.step = way;
                self.landing = Some(*corner);
            } else if way < 1.5 * self.step {
                self.step = 0.5 * way;
            }
        }
        None
    }

    /// The element that lost most of its volume.
    fn worst(&self) -> Ending {
        let mut out = Peak {
            value: f64::INFINITY,
            ..Peak::default()
        };
        for (body, cells) in self.state.cells.iter().enumerate() {
            for (element, cell) in cells.iter().enumerate().filter(|c| c.1.whole) {
                if cell.ratio < out.value {
                    out = Peak {
                        value: cell.ratio,
                        body,
                        element,
                        at: middle(&self.bodies, body, element),
                    };
                }
            }
        }
        if let Some(([body, element], left)) = self.thin.flattest(&self.bodies, &self.state) {
            if left < out.value {
                out = Peak {
                    value: left,
                    body,
                    element,
                    at: middle(&self.bodies, body, element),
                };
            }
        }
        Ending::Crushed(out)
    }
}
