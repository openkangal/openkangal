// SPDX-License-Identifier: AGPL-3.0-or-later
//! What boils and what moves, as the tables and curves of the study.

use super::outcome::{highest, Found};
use crate::analysis::{FormCell, Line};
use kangal_network::{Mover, Moves};

/// mm in a m.
const MM: f64 = 1000.0;

fn is_rod(m: &Mover) -> bool {
    matches!(m.what, Moves::Rod(_))
}

impl Found<'_> {
    /// Of the points whose fluid may boil: how much of it is vapour, where it boils, how far
    /// it is from that, and its heat content.
    pub(super) fn boiling_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let row = |(n, name): (usize, &str)| {
            let now = &last.nodes[n];
            let above = now.above?;
            Some(vec![
                FormCell::from(name.to_owned()),
                FormCell::from(now.vapour?),
                FormCell::from(now.temperature - above),
                FormCell::from(above),
                FormCell::from(now.enthalpy / 1000.0),
            ])
        };
        self.points().filter_map(row).collect()
    }

    /// m/s of the fastest moment of mover `m`.
    fn fastest_of(&self, m: usize) -> Option<f64> {
        highest(self.over(move |now| now.movers[m].speed.abs()))
    }

    pub(super) fn rod_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let all = self.asked.net.movers.iter().enumerate();
        all.filter(|(_, m)| is_rod(m))
            .map(|(i, m)| {
                let now = &last.movers[i];
                vec![
                    FormCell::from(m.name.clone()),
                    FormCell::from(MM * now.place),
                    FormCell::from(MM * now.speed),
                    FormCell::from(MM * self.fastest_of(i).unwrap_or(0.0)),
                    FormCell::from(now.pushed),
                ]
            })
            .collect()
    }

    /// mm/s of the fastest rod, when there is one.
    pub(super) fn fastest_rod(&self) -> Option<f64> {
        let all = self.asked.net.movers.iter().enumerate();
        let rods = all.filter(|(_, m)| is_rod(m));
        highest(rods.filter_map(|(i, _)| self.fastest_of(i))).map(|v| MM * v)
    }

    /// Courses of the vapour at each point, and of the rods.
    pub(super) fn moving_charts(&self) -> [(&'static str, Vec<Line>); 3] {
        let vapour = |(n, name): (usize, &str)| {
            self.last()?.nodes[n].vapour?;
            let own = self.over(move |m| [m.time, m.nodes[n].vapour.unwrap_or(0.0)]);
            Some((name.to_owned(), own.collect::<Vec<_>>()))
        };
        let rod = |fast: bool| -> Vec<Line> {
            let all = self.asked.net.movers.iter().enumerate();
            all.filter(|(_, m)| is_rod(m))
                .map(|(i, m)| {
                    let own = self.over(move |now| {
                        let at = &now.movers[i];
                        [now.time, MM * if fast { at.speed } else { at.place }]
                    });
                    (m.name.clone(), own.collect::<Vec<_>>())
                })
                .collect()
        };
        [
            ("vapour", self.points().filter_map(vapour).collect()),
            ("rod", rod(false)),
            ("rod_speed", rod(true)),
        ]
    }

    /// Is there a room with both phases, or a pipe they run through together?
    pub(super) fn has_wet(&self) -> bool {
        let nodes = self.ran.moments.iter().flat_map(|m| &m.nodes);
        nodes.filter_map(|n| n.vapour).any(|x| x > 0.0 && x < 1.0)
    }
}
