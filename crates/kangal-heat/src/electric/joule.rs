// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat of a current. It is summed at the same points as the equations of
//! the potential, so all of it together is what the terminals bring in.

use crate::element::Element;
use crate::system::System;
use crate::vec3::{add, dot, times};

/// mW in a W.
const MILLI: f64 = 1000.0;

impl System<'_> {
    /// The heat (mW) at each freedom with the potential `volts`, the nodes
    /// having the temperatures `warm`.
    pub(crate) fn joule(&self, volts: &[f64], warm: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        for (b, body) in self.model.bodies.iter().enumerate() {
            let law = &body.material.conductivity;
            for (e, _, conn) in body.mesh.elements() {
                let element = Element::of(&body.mesh, e);
                let nodes = conn.iter().map(|n| *n as usize + self.offsets[b]);
                for (l, w) in law.rule_of(&element) {
                    let Some(p) = element.at(l) else { continue };
                    let (mut slope, mut t) = ([0.0; 3], 0.0);
                    for (a, n) in nodes.clone().enumerate() {
                        add(&mut slope, volts[n], p.gradient[a]);
                        t += p.n[a] * warm[n];
                    }
                    let k = law.tensor(t, element.place(l));
                    let current = times(&k, slope);
                    let made = MILLI * w * p.volume * dot(current, slope);
                    for (a, n) in nodes.clone().enumerate() {
                        out[n] += made * p.n[a];
                    }
                }
            }
        }
        for c in &self.contacts {
            c.each_power(self.model, &self.clusters, volts, warm, |n, power| {
                out[n as usize] += MILLI * power;
            });
        }
        out
    }
}
