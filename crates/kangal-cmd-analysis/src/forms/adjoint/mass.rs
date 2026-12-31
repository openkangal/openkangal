// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mass, whose change follows from the skin alone: the density of the
//! body for every mm³ added.

use super::refuse;
use super::skin::OnSkin;
use crate::engines::{BodyOf, Job};
use kangal_analysis::AnalysisError;
use kangal_field::{Sensitivity, WallPiece};

/// g in a kg.
const TO_GRAM: f64 = 1000.0;
/// The skin of a body holds its volume up to this part; else it is no skin.
const NEAR: f64 = 0.05;

pub(super) fn sensitivity(
    of: &Job,
    bodies: &[BodyOf],
    skin: &OnSkin,
) -> Result<Sensitivity, AnalysisError> {
    if bodies.is_empty() {
        return Err(refuse("no body takes part"));
    }
    let mut held = vec![0.0; bodies.len()];
    for t in 0..skin.skin.triangles.len() {
        held[skin.body[t] as usize] += skin.below(t) / 6.0;
    }
    let mut density = Vec::with_capacity(bodies.len());
    let mut value = 0.0;
    for (b, held) in bodies.iter().zip(held) {
        let material = b.material.as_ref();
        let own = material.map_or(0.0, |m| TO_GRAM * m.density_per_mm3());
        if !(own > 0.0) {
            return Err(refuse(format!(
                "{} has no density: give it a material",
                b.name
            )));
        }
        let volume = of.source.volume(b.solid.feature).unwrap_or(0.0);
        if !((held / volume - 1.0).abs() < NEAR) {
            return Err(refuse(format!(
                "{} does not show the surface of {}: walls and bars are computed by their \
                 middles there, or it takes no part",
                of.study.name, b.name
            )));
        }
        value += own * volume;
        density.push(own);
    }
    let piece = |t: usize| WallPiece {
        body: skin.body[t],
        face: skin.face(t).map_or(u32::MAX, |f| f.1),
        centre: skin.middle(t).to_array(),
        area: skin.area(t).to_array(),
    };
    let pieces: Vec<WallPiece> = (0..skin.skin.triangles.len()).map(piece).collect();
    Ok(Sensitivity {
        raw: pieces.iter().map(|p| density[p.body as usize]).collect(),
        pieces,
        value,
        unit: "g",
        ..Sensitivity::default()
    })
}
