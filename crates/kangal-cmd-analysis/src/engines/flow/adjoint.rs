// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a flow changes with the shape, for the study of it
//! (docs/design/adjoint.md).

use super::{input, zones, BodyOf, Job};
use crate::engines::adjoint::Sought;
use kangal_analysis::flow::{flow_sensitivity, FlowSought};
use kangal_analysis::{AnalysisError, Watch};
use kangal_field::Sensitivity;

pub(in crate::engines) fn sensitivity(
    job: &Job,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let sought = match sought {
        Sought::PressureLoss => FlowSought::PressureLoss,
        Sought::WallForce(way) => FlowSought::WallForce(way),
        Sought::Unevenness => FlowSought::Unevenness,
        Sought::Swirl => FlowSought::Swirl,
        Sought::WallMoment { at, way } => FlowSought::WallMoment { at, way },
        Sought::OutflowTemperature => FlowSought::OutflowTemperature,
        Sought::UnevenTemperature => FlowSought::UnevenTemperature,
        Sought::HottestWall => FlowSought::HottestWall,
        Sought::WallHeat => FlowSought::WallHeat,
        _ => return Err(AnalysisError::BadInput("the result of a flow")),
    };
    let (kept, zones) = zones::parted_as_drawn(job, bodies)?;
    let walls: Vec<BodyOf> = kept.iter().map(|b| bodies[*b].clone()).collect();
    let case = input::case(job, &walls, zones)?;
    let mut out = flow_sensitivity(&case, sought, watch)?;
    // Others know the bodies by their place in the study.
    for piece in &mut out.pieces {
        piece.body = kept[piece.body as usize] as u32;
    }
    for (body, _) in &mut out.held {
        *body = kept[*body as usize] as u32;
    }
    Ok(out)
}
