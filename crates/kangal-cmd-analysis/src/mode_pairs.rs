// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modes of two studies beside each other (docs/design/
//! analysis-results-kept.md, "Comparison"): each mode with the one of the
//! other study whose shape is most like it, also from another mesh. Modes
//! can change their order, so their numbers say little.

use crate::analysis_fields::{Fields, Step};
use crate::i18n::tr;
use crate::picture::{Probe, Solved, Words};
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use glam::DVec3;

/// The shapes are compared at about so many points of the skin.
const POINTS: usize = 400;
/// Shapes less alike than this are no pair.
const ALIKE: f64 = 0.5;

/// Where the shapes of both are read.
struct Points<'a> {
    own: &'a Fields,
    other: &'a Fields,
    /// A node of the one and the place in the other.
    at: Vec<(usize, Probe)>,
}

impl<'a> Points<'a> {
    fn of(own: &'a Fields, other: &'a Fields) -> Points<'a> {
        let mut nodes: Vec<u32> = own.skin.triangles.iter().flatten().copied().collect();
        nodes.sort_unstable();
        nodes.dedup();
        let step = nodes.len().div_ceil(POINTS).max(1);
        let place = |n: u32| {
            let n = n as usize;
            Some((n, Probe::nearest(&other.skin, own.skin.nodes[n])?))
        };
        Points {
            at: nodes.into_iter().step_by(step).filter_map(place).collect(),
            own,
            other,
        }
    }

    /// How alike two shapes are, 0 to 1, whatever their size and sign.
    fn alike(&self, own: &Step, other: &Step) -> f64 {
        let (mut both, mut a2, mut b2) = (0.0, 0.0, 0.0);
        for (n, probe) in &self.at {
            let a = own.displacement.get(*n).copied().unwrap_or(DVec3::ZERO);
            let b = probe.place(&self.other.skin, other).by;
            both += a.dot(b);
            a2 += a.length_squared();
            b2 += b.length_squared();
        }
        match a2 * b2 > 0.0 {
            true => both * both / (a2 * b2),
            false => 0.0,
        }
    }

    /// For each mode the most alike one of the other study.
    fn pairs(&self) -> Vec<Option<(usize, f64)>> {
        let pair = |own: &Step| {
            let all = self.other.steps.iter().enumerate();
            let all = all.map(|(i, s)| (i, self.alike(own, s)));
            all.max_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|p| p.1 >= ALIKE)
        };
        self.own.steps.iter().map(pair).collect()
    }
}

/// Mode and frequency here and there, the difference, and how alike the
/// shapes are.
pub(crate) fn table(words: &Words, own: &Solved, other: &Solved) -> Table {
    let (lang, f) = (words.lang, words.format);
    let frequency = head(tr(lang, "ana_col_frequency"), f, Q::Frequency);
    let points = Points::of(&own.fields, &other.fields);
    let row = |(i, pair): (usize, Option<(usize, f64)>)| {
        let here = own.fields.steps[i].at;
        let mut cells = vec![
            Cell::text((i + 1).to_string()),
            Cell::of(f, Q::Frequency, here),
        ];
        match pair {
            Some((k, alike)) => {
                let there = other.fields.steps[k].at;
                cells.extend([
                    Cell::text((k + 1).to_string()),
                    Cell::of(f, Q::Frequency, there),
                    Cell::percent((there - here) / here),
                    Cell::percent(alike),
                ]);
            }
            None => cells.extend((0..4).map(|_| Cell::text("-"))),
        }
        cells
    };
    Table {
        heads: vec![
            tr(lang, "ana_mode").to_owned(),
            frequency.clone(),
            tr(lang, "ana_col_other_mode").to_owned(),
            frequency,
            tr(lang, "ana_col_difference").to_owned(),
            tr(lang, "ana_col_alike").to_owned(),
        ],
        rows: points.pairs().into_iter().enumerate().map(row).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_fields::Skin;
    use std::sync::Arc;

    /// A strip along X in `n` parts whose modes are the bows `waves`.
    fn strip(n: u32, waves: &[f64]) -> Fields {
        let nodes: Vec<DVec3> = (0..=n)
            .flat_map(|i| [0.0, 1.0].map(|y| DVec3::new(f64::from(i) / f64::from(n), y, 0.0)))
            .collect();
        let triangles = (0..n)
            .flat_map(|i| {
                [
                    [2 * i, 2 * i + 2, 2 * i + 1],
                    [2 * i + 1, 2 * i + 2, 2 * i + 3],
                ]
            })
            .collect();
        let bow = |w: &f64| Step {
            at: w * w,
            displacement: (nodes.iter())
                .map(|p| DVec3::Z * (w * std::f64::consts::PI * p.x).sin())
                .collect(),
            ..Step::default()
        };
        Fields {
            steps: waves.iter().map(bow).collect(),
            skin: Arc::new(Skin {
                nodes: nodes.clone(),
                triangles,
                ..Skin::default()
            }),
        }
    }

    #[test]
    fn modes_are_paired_by_shape_also_from_another_mesh_and_order() {
        let (own, other) = (strip(60, &[1.0, 2.0, 5.0]), strip(41, &[2.0, 1.0, 3.0]));
        let pairs = Points::of(&own, &other).pairs();
        let numbers: Vec<_> = pairs.iter().map(|p| p.map(|p| p.0)).collect();
        assert_eq!(numbers, [Some(1), Some(0), None]);
        assert!(pairs[0].unwrap().1 > 0.99);
    }
}
