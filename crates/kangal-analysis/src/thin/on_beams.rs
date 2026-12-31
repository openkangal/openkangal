// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of beams on the skin of their sections, for frames and for bars.

use super::in_words;
use super::studies::longest_one;
use crate::compute::largest;
use crate::frequency::Mode;
use crate::structure::BucklingShape;
use crate::{AnalysisError, Reaction, StaticResult};
use glam::DVec3;
use kangal_shell::view::{beam_skin, BeamSkin};
use kangal_shell::{Buckled, Model, Rest, Vibrations};

/// The fields of a model at rest. The stress is that along the beams.
pub(super) fn at_rest(
    model: &Model,
    rest: &Rest,
    skin: &BeamSkin,
    reactions: Vec<Reaction>,
) -> StaticResult {
    let stress: Vec<[f64; 6]> = (skin.stress.iter().zip(&skin.beams))
        .map(|(s, beam)| {
            let [a, b] = model.beams[*beam as usize].ends;
            let d = (model.points[b as usize] - model.points[a as usize]).normalize();
            [
                d.x * d.x,
                d.y * d.y,
                d.z * d.z,
                d.y * d.z,
                d.x * d.z,
                d.x * d.y,
            ]
            .map(|v| v * s)
        })
        .collect();
    let von_mises: Vec<f64> = skin.stress.iter().map(|s| s.abs()).collect();
    let (points, moved) = (&skin.points, &skin.moved);
    StaticResult {
        max_displacement: largest(points, moved.iter().map(|d| d.length())),
        max_von_mises: largest(points, von_mises.iter().copied()),
        energy: rest.energy,
        applied: rest.load,
        reaction: rest.support,
        reactions,
        // Beams are exact for these loads.
        error: Some(0.0),
        skin: skin.triangles.clone(),
        elements: model.beams.len(),
        nodes: skin.points.clone(),
        displacement: skin.moved.clone(),
        von_mises,
        stress,
    }
}

/// The skin of a model that does not move.
pub(super) fn still(model: &Model, pieces: usize) -> Result<BeamSkin, AnalysisError> {
    beam_skin(model, &vec![0.0; model.unknowns()], &[], pieces).map_err(in_words)
}

fn shape(model: &Model, values: &[f64], pieces: usize) -> Result<Vec<DVec3>, AnalysisError> {
    let own = beam_skin(model, values, &[], pieces).map_err(in_words)?;
    Ok(longest_one(own.moved))
}

pub(super) fn modes(
    model: &Model,
    found: &Vibrations,
    pieces: usize,
) -> Result<Vec<Mode>, AnalysisError> {
    let one = |m: &kangal_shell::Mode| {
        Ok(Mode {
            frequency: m.frequency,
            shape: shape(model, &m.shape, pieces)?,
            participation: m.share.to_array(),
        })
    };
    found.modes.iter().map(one).collect()
}

pub(super) fn factors(
    model: &Model,
    found: &Buckled,
    pieces: usize,
) -> Result<Vec<BucklingShape>, AnalysisError> {
    let one = |m: &kangal_shell::BucklingMode| {
        Ok(BucklingShape {
            factor: m.factor,
            shape: shape(model, &m.shape, pieces)?,
            remainder: m.remainder,
        })
    };
    found.modes.iter().map(one).collect()
}

/// `found`, unless the loads strain nothing: then there is nothing to buckle under.
pub(super) fn strained(found: Buckled) -> Result<Buckled, AnalysisError> {
    match found.modes.is_empty() && found.beyond.is_infinite() {
        true => Err(AnalysisError::Condition(crate::NO_STRAIN.into())),
        false => Ok(found),
    }
}

/// What a factor of buckling rests on.
pub(super) fn grounds(model: &Model) -> Vec<String> {
    let mut out = vec![
        "the factor is that of straight members without faults and of a material that does not \
         yield; a load stays on its point and keeps its direction"
            .to_string(),
    ];
    if model.bars.iter().any(|b| b.section.warping > 0.0) {
        out.push(
            "members with an open section give way sideways later when their ends cannot warp: \
             check what is said about the ends"
                .into(),
        );
    }
    out
}
