// SPDX-License-Identifier: AGPL-3.0-or-later
//! Materials that follow the field late: each edge in them keeps the part of its charge
//! that has not come to rest yet (J. B. Schneider, 10.27 to 10.36, with the charge kept in
//! place of its current).

/// One late part at one edge.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Late {
    /// What of the held charge is left after a step.
    pub keep: f64,
    /// How much a field adds in half a step.
    pub takes: f64,
    pub held: f64,
}

struct Edge {
    of: usize,
    at: usize,
    /// The field before the step.
    before: f64,
    /// The end of its parts in the list of all.
    until: usize,
}

#[derive(Default)]
pub(crate) struct Slow {
    edges: Vec<Edge>,
    parts: Vec<Late>,
}

impl Slow {
    /// The edge `at` of the component `of`; edges of one component come one after another.
    pub fn add(&mut self, of: usize, at: usize, parts: impl IntoIterator<Item = Late>) {
        self.parts.extend(parts);
        self.edges.push(Edge {
            of,
            at,
            before: 0.0,
            until: self.parts.len(),
        });
    }

    pub fn before(&mut self, e: &[Vec<f64>; 3]) {
        for edge in &mut self.edges {
            edge.before = e[edge.of][edge.at];
        }
    }

    /// `by`: what a charge, over the step `dt`, adds to the field.
    pub fn after(&mut self, e: &mut [Vec<f64>; 3], by: &[Vec<f64>; 3], dt: f64) {
        let mut first = 0;
        for edge in &self.edges {
            let own = &mut self.parts[first..edge.until];
            let freed: f64 = own.iter().map(|p| (1.0 - p.keep) * p.held).sum();
            let field = &mut e[edge.of][edge.at];
            *field += by[edge.of][edge.at] / dt * freed;
            for p in own {
                p.held = p.keep * p.held + p.takes * (*field + edge.before);
            }
            first = edge.until;
        }
    }
}
