// SPDX-License-Identifier: AGPL-3.0-or-later
//! What turning holes get to know of the room beside a disc they begin or end
//! at: how fast its fluid turns.

use super::system::System;
use crate::part::Part;

impl System<'_> {
    /// The rooms beside a disc that turning holes begin or end at: the link of
    /// the room, which edge of it, and which end of the holes.
    pub(super) fn rooms_at(&self, link: usize) -> Vec<(usize, usize, usize)> {
        let own = &self.net.links[link];
        if !matches!(own.part, Part::Holes(_)) {
            return Vec::new();
        }
        let mut all = Vec::new();
        for (room, l) in self.net.links.iter().enumerate() {
            if !matches!(l.part, Part::Cavity(_)) {
                continue;
            }
            for (edge, at) in [l.from, l.to].into_iter().enumerate() {
                for (end, node) in [own.from, own.to].into_iter().enumerate() {
                    if at == node {
                        all.push((room, edge, end));
                    }
                }
            }
        }
        all
    }

    /// How fast the fluid turns at the ends of holes that are the edge of a
    /// room. Where several rooms meet, as what they bring together does.
    pub(super) fn rooms(&self, x: &[f64], link: usize, time: f64) -> [Option<f64>; 2] {
        // A room that brings nothing still turns what is there, kg/s.
        const STILL: f64 = 1e-9;
        let mut sums = [[0.0; 2]; 2];
        for (room, edge, end) in self.rooms_at(link) {
            let Part::Cavity(c) = &self.net.links[room].part else {
                continue;
            };
            let flow = self.at.flow(x, room);
            let round = c.round(&self.ends(x, room), flow, self.turned(x, room, time))[edge];
            let brings = [-flow, flow][edge].max(0.0) + STILL;
            sums[end][0] += brings * round;
            sums[end][1] += brings;
        }
        sums.map(|[moved, all]| (all > 0.0).then(|| moved / all))
    }
}
