// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sees when the elements of a run are to be put right.

use super::super::newton::State;
use super::super::setup::{moved_by, Ready};
use super::super::solid::Solid;
use super::places::Shapes;
use super::{can_be_carried, PutRight, Why};

pub(in super::super) struct Eye {
    how: PutRight,
    /// Steps that are still taken without a look.
    wait: usize,
    /// By body what every point had gathered when this leg began.
    gathered: Vec<Vec<f64>>,
}

impl Eye {
    pub fn new(how: PutRight, wait: usize) -> Eye {
        Eye {
            how,
            wait,
            gathered: Vec::new(),
        }
    }

    /// The leg begins in `state`.
    pub fn begin(&mut self, state: &State) {
        let bodies = state.memories.iter();
        self.gathered = bodies
            .map(|own| own.iter().map(|m| m.gathered).collect())
            .collect();
    }

    /// Looks at a balanced step.
    pub fn look(&mut self, ready: &Ready, state: &State) -> Option<Why> {
        self.wait = self.wait.saturating_sub(1);
        if self.wait > 0 {
            return None;
        }
        let (mut worst, mut squeezed) = (f64::INFINITY, f64::INFINITY);
        let mut gained = 0.0;
        for (b, solid) in ready.solids.iter().enumerate() {
            if !can_be_carried(&solid.law) {
                continue;
            }
            let mesh = moved_by(&ready.meshes[b], &state.u[ready.layout.of_body(b)]);
            worst = worst.min(Shapes::of(&mesh).worst(&mesh, &mesh.nodes));
            for e in 0..solid.elements() {
                let moved = solid.moved(&state.u, e);
                for p in 0..solid.points(e).len() {
                    let f = solid.place(e, p).gradient(&moved);
                    squeezed = squeezed.min(Solid::swelling(&f, true));
                }
            }
            for (now, was) in state.memories[b].iter().zip(&self.gathered[b]) {
                gained = kangal_field::larger(gained, now.gathered - was);
            }
        }
        if worst < self.how.worst {
            Some(Why::Shape(worst))
        } else if squeezed < self.how.squeezed {
            Some(Why::Squeezed(squeezed))
        } else if gained > self.how.gained {
            Some(Why::Gained(gained))
        } else {
            None
        }
    }
}
