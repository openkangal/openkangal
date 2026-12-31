// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds at the boundaries of the region: the openings with the planes
//! that close them, the sides of the box of a stream, and the walls.

mod ends;
mod openings;
mod walls;

pub(super) use openings::{width, Closed, Shut};

use super::case::{FlowCase, FluidPlace};
use super::skins::{Rows, Skins};
use super::zones::Zones;
use crate::AnalysisError;
use kangal_field::WallState;
use kangal_flow::{Condition, Place};

/// Every boundary with its condition.
pub(super) fn all(
    case: &FlowCase,
    closed: &Closed,
    rows: &Rows,
    skins: &Skins,
    zones: &Zones,
    found: Option<&WallState>,
) -> Result<Vec<(Place, Condition)>, AnalysisError> {
    let mut out: Vec<(Place, Condition)> = (closed.openings.iter())
        .map(|o| (Place::Opening(o.plane.id), ends::at_end(case, closed, o)))
        .collect();
    if let FluidPlace::Around(s) = case.place {
        out.extend(ends::sides(&s));
    }
    let walls = walls::walls(case, rows, skins, zones, found)?;
    out.extend(
        walls
            .into_iter()
            .map(|(w, own)| (Place::Wall(w), Condition::Wall(own))),
    );
    // They stand last, for the last one named holds.
    out.extend(walls::blowing(case, rows, skins)?);
    Ok(out)
}

/// Of what passes an end, kg/m³.
fn density_of(case: &FlowCase, o: &Shut) -> f64 {
    let end = &case.ends[o.end];
    density(case, o.fluid, end.share, end.temperature) * case.air.lighter(&end.gases)
}

/// `fluid`: its number in the case.
fn density(case: &FlowCase, fluid: usize, share: f64, celsius: f64) -> f64 {
    let fire = case.fire.map(|f| f.density(share, celsius));
    fire.unwrap_or_else(|| case.fluid_of(fluid).density(celsius))
}
