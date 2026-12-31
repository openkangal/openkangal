// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known of the temperature at the boundary, and what heat means there.

use crate::solve::Edges;
use crate::{Case, Condition, Place, WallHeat};
use glam::DVec3;

/// What lies behind a piece of the boundary. Temperatures in K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Behind {
    Holds(f64),
    /// W/m² into the gas.
    Gives(f64),
    Loses {
        film: f64,
        outside: f64,
    },
    /// Gas enters or may enter; how warm.
    Open(f64),
}

/// `zero`: what makes the temperatures of the case absolute.
pub(super) fn behind(
    bounds: &[(Place, DVec3)],
    edges: &Edges,
    case: &Case,
    zero: f64,
) -> Vec<Behind> {
    let at_wall = |place: Place, at: DVec3| match case.condition(place) {
        Some(Condition::Wall(w)) => match &w.heat {
            WallHeat::Insulated => Behind::Gives(0.0),
            WallHeat::Temperature(t) => Behind::Holds(t + zero),
            WallHeat::TemperatureBy(t) => Behind::Holds((t.0)(at) + zero),
            WallHeat::Flux(q) => Behind::Gives(*q),
            WallHeat::FluxBy(q) => Behind::Gives((q.0)(at)),
            WallHeat::Film(film, outside) => Behind::Loses {
                film: *film,
                outside: outside + zero,
            },
        },
        _ => Behind::Gives(0.0),
    };
    (bounds.iter().zip(&edges.meets).zip(&edges.entering))
        .map(|(((place, at), meets), e)| {
            if meets.is_opening() {
                Behind::Open(e.temperature + zero)
            } else {
                at_wall(*place, *at)
            }
        })
        .collect()
}
