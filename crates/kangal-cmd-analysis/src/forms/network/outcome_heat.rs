// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metal of a network, the gases mixed in it and the clearances that
//! follow it, as tables.

use super::outcome::{highest, lowest, Found};
use crate::analysis::FormCell;

fn text(v: &str) -> FormCell {
    FormCell::from(v.to_owned())
}

/// Less of a gas than this is none.
const TRACE: f64 = 1e-6;

impl Found<'_> {
    pub(super) fn metal_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let row = |(b, own): (usize, &kangal_network::Body)| {
            let all = || self.over(move |m| m.bodies[b]);
            let hottest = highest(all()).unwrap_or(own.start);
            let when = self.ran.moments.iter().find(|m| m.bodies[b] == hottest);
            vec![
                text(&own.name),
                FormCell::from(last.bodies[b]),
                FormCell::from(lowest(all()).unwrap_or(own.start)),
                FormCell::from(hottest),
                FormCell::from(when.map_or(0.0, |m| m.time)),
            ]
        };
        self.asked.net.bodies.iter().enumerate().map(row).collect()
    }

    pub(super) fn path_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let row = |own: &std::ops::Range<usize>| {
            let heat: f64 = last.contacts[own.clone()].iter().sum();
            let name = &self.asked.net.contacts[own.start].name;
            vec![text(name), FormCell::from(heat)]
        };
        self.asked.paths.iter().map(row).collect()
    }

    /// Each gas that is mixed in at each point.
    pub(super) fn gas_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let guests = &self.asked.net.guests;
        let of_point = |(n, name): (usize, &str)| {
            let there = last.shares[n].iter().zip(guests);
            let some = there.filter(|(y, _)| **y > TRACE);
            let row = |(y, g): (&f64, &kangal_network::Guest)| {
                vec![text(name), text(&g.name), FormCell::from(*y)]
            };
            some.map(row).collect::<Vec<_>>()
        };
        self.points().flat_map(of_point).collect()
    }

    pub(super) fn gap_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let row = |(l, link): (usize, &kangal_network::Link)| {
            let now = last.links[l].gap?;
            let least = lowest(self.over(move |m| m.links[l].gap.unwrap_or(f64::MAX)))?;
            Some(vec![
                text(&link.name),
                FormCell::from(1000.0 * now),
                FormCell::from(1000.0 * least),
            ])
        };
        let links = self.asked.net.links.iter().enumerate();
        links.filter_map(row).collect()
    }
}
