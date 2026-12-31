// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eddies that come in with what enters, where the large ones are followed in time.

use super::edges::{Edges, Meets};
use super::medium::Medium;
use super::state::State;
use crate::read::Chance;
use crate::scheme::Cells;
use crate::swarm::{Swarm, LONG};
use crate::{Followed, Place};
use glam::DVec3;
use std::collections::BTreeMap;

/// An eddy is no smaller than so many cells, and no larger than this part of the root of the
/// opening: 0.4 of half its height.
const CELLS: f64 = 2.0;
const PART: f64 = 0.2;

pub(super) struct Arriving {
    ends: Vec<End>,
}

struct Piece {
    /// Of the boundary.
    index: usize,
    at: DVec3,
    size: f64,
    /// On the mean, m/s, and how far each part of it swings.
    mean: DVec3,
    swings: f64,
}

/// One place where fluid enters with a known velocity.
struct End {
    pieces: Vec<Piece>,
    area: f64,
    swarm: Swarm,
    /// m/s.
    goes: DVec3,
}

impl Arriving {
    /// `long`: over which the speed goes together, m.
    pub fn new(cells: &Cells, edges: &Edges, of: &Followed, long: f64) -> Arriving {
        let mut by_place: BTreeMap<Place, Vec<Piece>> = BTreeMap::new();
        for (i, c, s) in cells.outer() {
            let b = &cells.bounds[i];
            let Meets::Velocity(mean) = edges.meets[i] else {
                continue;
            };
            // A wall that blows sends no eddies of the stream.
            if mean.dot(b.area) >= 0.0 || matches!(b.place, Place::Wall(_)) {
                continue;
            }
            by_place.entry(b.place).or_default().push(Piece {
                index: i,
                at: cells.centre[c] + b.offset,
                size: s.size,
                mean,
                swings: edges.entering[i].turbulence * mean.length(),
            });
        }
        let ends = (by_place.into_values().enumerate())
            .filter(|(_, pieces)| pieces.iter().any(|p| p.swings > 0.0))
            .map(|(k, pieces)| {
                let area: f64 = pieces.iter().map(|p| p.size).sum();
                let cell = (area / pieces.len() as f64).sqrt();
                let half = (long / LONG).min(PART * area.sqrt()).max(CELLS * cell);
                let (low, high) = (pieces.iter())
                    .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| {
                        (l.min(p.at), h.max(p.at))
                    });
                let goes = pieces.iter().map(|p| p.mean * p.size).sum::<DVec3>() / area;
                End {
                    swarm: Swarm::new([low, high], half, Chance::of(of.seed, 1 + k as u64)),
                    pieces,
                    area,
                    goes,
                }
            })
            .collect();
        Arriving { ends }
    }

    /// What enters in the next step, which takes `step` s.
    pub fn step(
        &mut self,
        cells: &Cells,
        (edges, state): (&mut Edges, &mut State),
        medium: &Medium,
        step: f64,
    ) {
        for end in &mut self.ends {
            end.swarm.goes_on(end.goes * step);
            let swings: Vec<DVec3> = (end.pieces.iter())
                .map(|p| end.swarm.at(p.at) * p.swings)
                .collect();
            // As much enters as on the mean.
            let all = end.pieces.iter().zip(&swings);
            let more = all.map(|(p, u)| *u * p.size).sum::<DVec3>() / end.area;
            for (p, u) in end.pieces.iter().zip(swings) {
                let (i, v) = (p.index, p.mean + u - more);
                edges.meets[i] = Meets::Velocity(v);
                state.u_at[i] = v;
                state.flux_out[i] = medium.density_at[i] * v.dot(cells.bounds[i].area);
            }
        }
    }
}
