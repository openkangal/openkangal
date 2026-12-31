// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tube held against the dies and the clamp of the shop, and the wall that
//! is left at the outside of its bends.

use super::{Piece, Table, Tube};
use crate::finding::{sorted, Finding, Place, Rule, Weight};
use crate::shop::{Limit, Shop, Unit};
use glam::DVec3;

/// Radii so near are of one die, mm.
const SAME: f64 = 1e-2;

/// What is known of a bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    /// The wall at its outside and at its inside, mm; `None` in a solid bar.
    pub walls: Option<[f64; 2]>,
    /// What the machine is set to, so that it springs back to its angle.
    pub set: f64,
    /// A point to look at.
    pub at: DVec3,
}

#[derive(Clone, Debug)]
pub struct Tubed {
    pub findings: Vec<Finding>,
    pub table: Table,
    /// For every row of the table.
    pub bends: Vec<Bent>,
    /// The start, the corners and the end; `None`: no corner there.
    pub points: Vec<Option<DVec3>>,
}

/// The wall outside and inside of a bend of `radius`: the material that is
/// stretched outside and pressed together inside keeps its volume, and the
/// middle line its length.
pub fn walls(diameter: f64, wall: f64, radius: f64) -> [f64; 2] {
    let lean = 0.5 * (diameter - wall) / radius;
    [wall / (1.0 + lean), wall / (1.0 - lean).max(1e-6)]
}

pub fn check(tube: &Tube, shop: &Shop) -> Tubed {
    let table = tube.table();
    let get = |l: Limit| shop.get(l);
    let spots: Vec<DVec3> = (tube.pieces.iter())
        .filter_map(|p| match p {
            Piece::Bend {
                center,
                axis,
                from,
                angle,
            } => Some(*center + super::turned(*from - *center, *axis, 0.5 * angle)),
            Piece::Straight { .. } => None,
        })
        .collect();
    let mut found = Vec::new();
    let mut say = |rule, weight, at, values, unit| {
        let place = Place::faces(Vec::new(), at);
        found.push(Finding::new(rule, weight, place, values, unit));
    };
    // The table of dies goes before the six radii.
    let own = shop.tube_dies(tube.diameter, tube.wall);
    let dies: Vec<f64> = match &own {
        Some(dies) => dies.iter().map(|d| d.radius).collect(),
        None => Limit::TUBE_DIES
            .map(get)
            .into_iter()
            .filter(|r| *r > 0.0)
            .collect(),
    };
    let tight = get(Limit::TubeRadius) * tube.diameter;
    let thin = get(Limit::TubeThin);
    let usual_clamp = get(Limit::TubeClamp) * tube.diameter;
    let clamp_of = |radius: f64| {
        let dies = own.iter().flatten();
        let mut fitting = dies.filter(|d| (d.radius - radius).abs() < SAME);
        let straight = fitting.next().map_or(0.0, |d| d.straight);
        if straight > 0.0 {
            straight
        } else {
            usual_clamp
        }
    };
    for (i, (row, at)) in table.rows.iter().zip(&spots).enumerate() {
        if row.radius < tight - SAME {
            say(
                Rule::TightTube,
                Weight::Cannot,
                *at,
                [row.radius, tight],
                Unit::Length,
            );
        }
        let off = |r: &f64| (r - row.radius).abs();
        let near = dies
            .iter()
            .copied()
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        let none_fits = || own.as_ref().map(|_| 0.0);
        if let Some(near) = near.or_else(none_fits).filter(|r| off(r) > SAME) {
            say(
                Rule::NoDie,
                Weight::Cannot,
                *at,
                [row.radius, near],
                Unit::Length,
            );
        }
        if let Some(wall) = tube.wall {
            let lost = 100.0 * (1.0 - walls(tube.diameter, wall, row.radius)[0] / wall);
            if lost > thin {
                say(
                    Rule::ThinBend,
                    Weight::Costly,
                    *at,
                    [lost, thin],
                    Unit::Percent,
                );
            }
        }
        // At the ends more tube can be left on and cut off afterwards.
        let weight = match i {
            0 => Weight::Costly,
            _ => Weight::Cannot,
        };
        let clamp = clamp_of(row.radius);
        if row.push < clamp - SAME {
            say(
                Rule::ShortStraight,
                weight,
                *at,
                [row.push, clamp],
                Unit::Length,
            );
        }
    }
    let clamp = table
        .rows
        .last()
        .map_or(usual_clamp, |r| clamp_of(r.radius));
    if let Some(at) = spots.last().filter(|_| table.rest < clamp - SAME) {
        let values = [table.rest, clamp];
        say(
            Rule::ShortStraight,
            Weight::Costly,
            *at,
            values,
            Unit::Length,
        );
    }
    let mut radii: Vec<f64> = Vec::new();
    for r in table.rows.iter().map(|r| r.radius) {
        if radii.iter().all(|o| (o - r).abs() > SAME) {
            radii.push(r);
        }
    }
    if radii.len() > 1 {
        let at = spots.first().copied().unwrap_or_default();
        let values = [radii.len() as f64, 1.0];
        say(Rule::ManyDies, Weight::Costly, at, values, Unit::Count);
    }
    let spring = 1.0 + 0.01 * get(Limit::TubeSpring);
    let bends = table.rows.iter().zip(spots).map(|(row, at)| Bent {
        walls: tube.wall.map(|w| walls(tube.diameter, w, row.radius)),
        set: row.angle * spring,
        at,
    });
    Tubed {
        bends: bends.collect(),
        points: super::table::corners(&tube.pieces),
        findings: sorted(found),
        table,
    }
}
