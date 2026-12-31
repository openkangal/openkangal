// SPDX-License-Identifier: AGPL-3.0-or-later
//! What passes with the flow as each cell sees it. A cell of a zone that turns sees the flow
//! past itself: what turns along brings nothing and takes nothing with it, be it heat, a
//! substance or turbulence (docs/design/flow-core.md, "What a turning zone carries").

use super::edges::Edges;
use super::medium::Medium;
use super::state::State;
use super::zones::ZoneShares;

#[derive(Default)]
pub(crate) struct Passing {
    /// kg/s through each face as its first and its second cell see it; empty where no zone
    /// turns: as the flow itself.
    pub seen: Vec<[f64; 2]>,
    /// kg/s out through each piece of the boundary. Nothing passes a wall, also one that
    /// pushes the fluid away.
    pub out: Vec<f64>,
}

impl Passing {
    pub fn new(s: &State, edges: &Edges, medium: &Medium, zones: &ZoneShares) -> Passing {
        let seen = match zones.frames().is_empty() {
            true => Vec::new(),
            false => (s.flux.iter().zip(&medium.density_face).enumerate())
                .map(|(i, (flux, density))| zones.seen(i, *flux, *density))
                .collect(),
        };
        let out = (edges.meets.iter().zip(&s.flux_out).enumerate())
            .map(|(i, (meets, flux))| match meets.is_opening() {
                true => zones.seen_out(i, *flux, medium.density_at[i]),
                false => 0.0,
            })
            .collect();
        Passing { seen, out }
    }
}

#[cfg(test)]
#[path = "../turning_carries_tests.rs"]
mod tests;
