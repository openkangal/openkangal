// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies of a flow are walls, and which only mark a part of its room.

use super::input::{stands_on, LITRES};
use super::{wheels, BodyOf, Job};
use crate::analysis::{FlowZone, Load};
use crate::analysis_case::per_second;
use crate::analysis_symbols::axis_of;
use glam::DVec3;
use kangal_analysis::flow::{InZone, ZoneDoes};
use kangal_analysis::AnalysisError;

/// As [`parted`], for a study that computes wheels only as they are drawn.
pub(in crate::engines) fn parted_as_drawn<'a>(
    job: &Job,
    bodies: &[BodyOf<'a>],
) -> Result<(Vec<usize>, Vec<InZone<'a>>), AnalysisError> {
    match wheels::positions(job, bodies)? {
        Some(asked) => Err(AnalysisError::Condition(format!(
            "{}: several positions of a wheel are computed by a flow alone, not here: ask for one",
            asked.name
        ))),
        None => parted(job, bodies),
    }
}

/// The numbers of the bodies that are walls, and the zones.
pub(super) fn parted<'a>(
    job: &Job,
    bodies: &[BodyOf<'a>],
) -> Result<(Vec<usize>, Vec<InZone<'a>>), AnalysisError> {
    let mut is_zone = vec![false; bodies.len()];
    let mut zones = Vec::new();
    for l in &job.study.loads {
        if !l.what.is_zone() {
            continue;
        }
        for (b, body) in bodies.iter().enumerate() {
            if !stands_on(job, l, body) {
                continue;
            }
            is_zone[b] = true;
            zones.push(InZone {
                solid: &body.solid.solid,
                does: match (l.what, wheels::disc_of(l)) {
                    (Load::Zone(what), _) => does(what, body),
                    (_, Some(s)) => wheels::bladed(l, &s, body),
                    _ => continue,
                }
                .map_err(|why| {
                    let name = &l.name;
                    AnalysisError::Condition(format!("{name}: {why}"))
                })?,
            });
        }
    }
    let walls: Vec<usize> = (0..bodies.len()).filter(|b| !is_zone[*b]).collect();
    if walls.is_empty() {
        let why = "every body is a zone: none is left to be a wall";
        return Err(AnalysisError::Condition(why.into()));
    }
    Ok((walls, zones))
}

fn does(zone: FlowZone, body: &BodyOf) -> Result<ZoneDoes, &'static str> {
    Ok(match zone {
        FlowZone::Filter { linear, square } => ZoneDoes::Holds { linear, square },
        FlowZone::Fan { rise, toward } => ZoneDoes::Blows {
            rise,
            along: DVec3::from(toward.direction()),
        },
        FlowZone::Rotor { turns, .. } => {
            let faces = 0..body.solid.solid.faces.len();
            let axis = faces.filter_map(|f| axis_of(body.solid, f)).next();
            let (through, along) =
                axis.ok_or("its body has no round face, so there is no axis to turn about")?;
            ZoneDoes::Turns(through, along.normalize_or_zero() * per_second(turns))
        }
        FlowZone::Heater(heat) => ZoneDoes::Warms(heat),
        FlowZone::Bed { grain, open } => {
            if grain == 0.0 {
                return Err("its grains have no size yet");
            }
            ZoneDoes::Bed { grain, open }
        }
        FlowZone::Plate { open, toward } => ZoneDoes::Plate {
            open,
            along: DVec3::from(toward.direction()),
        },
        FlowZone::Honeycomb {
            linear,
            square,
            across,
            toward,
        } => ZoneDoes::Guides {
            linear,
            square,
            across,
            along: DVec3::from(toward.direction()),
        },
        FlowZone::Curve {
            rise,
            most,
            turns,
            toward,
        } => {
            if most == 0.0 {
                return Err("type what the fan moves when nothing holds the flow back");
            }
            ZoneDoes::BlowsBy {
                rise,
                most: most * LITRES,
                turns,
                along: DVec3::from(toward.direction()),
            }
        }
    })
}
