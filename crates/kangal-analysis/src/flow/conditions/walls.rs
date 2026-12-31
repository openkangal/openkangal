// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds at the walls: how they move, how warm they are, what they blow in.

use super::density;
use crate::flow::case::{Blows, Does, FlowCase, Passes};
use crate::flow::skins::{Rows, Skins};
use crate::flow::zones::Zones;
use crate::flow::{wall_temperature, KELVIN, PER_MM};
use crate::AnalysisError;
use kangal_field::WallState;
use kangal_flow::{Axis, Condition, Entering, Motion, Place, Wall, WallHeat};
use std::collections::BTreeMap;

/// The faces through which fluid is blown in, each with its part of it.
pub(super) fn blowing(
    case: &FlowCase,
    rows: &Rows,
    skins: &Skins,
) -> Result<Vec<(Place, Condition)>, AnalysisError> {
    const LOST: AnalysisError = AnalysisError::BadInput("a face that blows");
    let mut out = Vec::new();
    for w in &case.walls {
        let Does::Blows(b) = w.does else { continue };
        let area = |f: &crate::structure::BodyFace| skins.area(f.body, f.face);
        let whole: f64 = w.faces.iter().map(area).sum();
        let volume = volume_of(case, &b, whole)?;
        let enters = Entering {
            temperature: b.temperature,
            substance: b.share,
            gases: b.gases,
            ..Entering::default()
        };
        for f in &w.faces {
            let place = Place::Wall(rows.wall(f.body, f.face).ok_or(LOST)?);
            let own = volume * area(f) / whole;
            out.push((place, Condition::VolumeFlow(own, enters)));
        }
    }
    Ok(out)
}

/// What a wall of `area` m² blows in, m³/s.
fn volume_of(case: &FlowCase, b: &Blows, area: f64) -> Result<f64, AnalysisError> {
    let volume = match b.passes {
        Passes::Speed(v) => v * area,
        Passes::Volume(q) => q,
        Passes::Mass(m) => {
            m / (density(case, 0, b.share, b.temperature) * case.air.lighter(&b.gases))
        }
        Passes::Open(_) => f64::NAN,
    };
    if volume.is_finite() && volume >= 0.0 {
        return Ok(volume);
    }
    Err(AnalysisError::Condition(
        "a wall can blow fluid in, not draw it out: say how much, not below 0".into(),
    ))
}

/// The walls that are more than still, smooth and insulated.
pub(super) fn walls(
    case: &FlowCase,
    rows: &Rows,
    skins: &Skins,
    zones: &Zones,
    found: Option<&WallState>,
) -> Result<BTreeMap<u32, Wall>, AnalysisError> {
    const LOST: AnalysisError = AnalysisError::BadInput("a face of a wall");
    let mut out: BTreeMap<u32, Wall> = BTreeMap::new();
    for (body, solid) in case.bodies.iter().enumerate() {
        for face in 0..solid.faces.len() {
            let turns = zones.turning(skins, body, face);
            if let Some((axis, wall)) = turns.zip(rows.wall(body, face)) {
                out.entry(wall).or_default().motion = Motion::Turning(axis);
            }
        }
    }
    if let Some(state) = found {
        for (body, solid) in case.bodies.iter().enumerate() {
            for face in 0..solid.faces.len() {
                let known = wall_temperature(state, body as u32, face as u32, KELVIN);
                if let Some((heat, wall)) = known.zip(rows.wall(body, face)) {
                    out.entry(wall).or_default().heat = heat;
                }
            }
        }
    }
    for w in &case.walls {
        let area = |f: &crate::structure::BodyFace| skins.area(f.body, f.face);
        let whole: f64 = w.faces.iter().map(area).sum();
        for f in &w.faces {
            let wall = out
                .entry(rows.wall(f.body, f.face).ok_or(LOST)?)
                .or_default();
            match w.does {
                Does::Temperature(t) => wall.heat = WallHeat::Temperature(t),
                Does::Flux(q) => wall.heat = WallHeat::Flux(q),
                Does::Heat(q) => wall.heat = WallHeat::Flux(q / whole),
                Does::Film(film, around) => wall.heat = WallHeat::Film(film, around),
                Does::Turns(through, rate) => {
                    wall.motion = Motion::Turning(Axis {
                        through: through * PER_MM,
                        rate,
                    });
                }
                Does::Still => wall.motion = Motion::Still,
                Does::Slips => wall.motion = Motion::Slip,
                Does::Slides(v) => wall.motion = Motion::Sliding(v),
                Does::Rough(height) => wall.roughness = height * PER_MM,
                // A wall no more, but an opening; and what is told in `shine.rs`.
                Does::Blows(_) | Does::Shines { .. } => {}
            }
        }
    }
    Ok(out)
}
