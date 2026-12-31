// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does something set the level of every temperature? Without it a steady
//! state has no single answer. Design: `docs/design/heat.md`.

use crate::curve::Moment;
use crate::error::HeatError;
use crate::system::System;
use std::collections::BTreeSet;

/// Sets of freedoms that pass heat to each other.
struct Groups(Vec<u32>);

impl Groups {
    fn of(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

impl System<'_> {
    /// Refuses bodies, or loose pieces of one, that nothing holds at a
    /// temperature at `moment`.
    pub(crate) fn need_level(&self, moment: Moment) -> Result<(), HeatError> {
        self.need_level_beside(moment, &[])
    }

    /// The same where the conditions `even` hold their faces at one value
    /// that is not known: they join what they touch and set no level.
    pub(crate) fn need_level_beside(
        &self,
        moment: Moment,
        even: &[usize],
    ) -> Result<(), HeatError> {
        let mut groups = Groups((0..self.size() as u32).collect());
        for c in 0..self.clusters.len() {
            let nodes = self.clusters.of(c);
            nodes[1..].iter().for_each(|n| groups.join(nodes[0], *n));
        }
        let mut level_nodes = Vec::new();
        for (c, (faces, _)) in self.surfaces.iter().enumerate() {
            if even.contains(&c) {
                let mut nodes = faces.iter().map(|f| f.nodes()[0]);
                if let Some(first) = nodes.next() {
                    nodes.for_each(|n| groups.join(first, n));
                }
                continue;
            }
            let firm = faces.iter().filter(|f| self.sets_level(c, moment, f));
            level_nodes.extend(firm.map(|f| f.nodes()[0]));
        }
        for (e, part) in self.enclosures.iter().enumerate() {
            let node = |f: usize| part.faces[f].nodes()[0];
            for (a, b) in part.meetings() {
                groups.join(node(a), node(b));
            }
            if self.model.enclosures[e].surroundings.is_some() {
                let firm = (0..part.faces.len()).filter(|f| part.sees_outside(*f));
                let nodes: Vec<u32> = firm.map(node).collect();
                level_nodes.extend(nodes);
            }
        }
        // Joining moves the heads of the groups, so they are asked last.
        let level: BTreeSet<u32> = level_nodes.into_iter().map(|n| groups.of(n)).collect();
        let mut loose = Vec::new();
        for (b, body) in self.model.bodies.iter().enumerate() {
            let mut own = body.mesh.blocks.iter().flat_map(|b| &b.conn);
            let first = self.offsets[b] as u32;
            if own.any(|n| !level.contains(&groups.of(n + first))) {
                loose.push(body.name.clone());
            }
        }
        if loose.is_empty() {
            Ok(())
        } else {
            Err(HeatError::NoLevel(loose))
        }
    }
}
