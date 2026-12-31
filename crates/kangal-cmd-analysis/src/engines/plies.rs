// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study takes over from a layup (docs/design/composites.md, "A study takes
//! over a layup"): the cloths as they lie, the plies on each element and what the
//! user should know of them. For walls and for solids.

use crate::analysis::Settings;
use crate::analysis_layups::LaidBody;
use crate::layup::{cloths, on_cells, Cloth, Laid, LayupError};
use glam::DVec3;
use kangal_analysis::laid::OnCell;
use kangal_analysis::AnalysisError;
use kangal_composite::failure::{not_judged, Criterion};
use kangal_composite::{Kind, PlyMaterial, Surroundings};
use std::sync::Arc;

fn refused(e: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

/// What failure is judged by.
pub(crate) fn criterion(asked: &Settings) -> Criterion {
    match asked.chosen("criterion") {
        "hashin" => Criterion::Hashin,
        "tsai_wu" => Criterion::TSAI_WU,
        "tsai_hill" => Criterion::TsaiHill,
        "stress" => Criterion::LargestStress,
        "strain" => Criterion::LargestStrain,
        "larc03" => Criterion::Larc03 { held: false },
        "larc03_held" => Criterion::Larc03 { held: true },
        _ => Criterion::Puck,
    }
}

/// Kelvin above the temperature the plies hardened at.
pub(crate) fn warmer(asked: &Settings) -> f64 {
    asked.get("warmer")
}

/// The materials its plies are cut from.
fn used(laid: &Laid) -> impl Iterator<Item = &PlyMaterial> {
    let own = |(n, _): &(usize, &PlyMaterial)| laid.plies.iter().any(|p| p.layer.material == *n);
    laid.materials.iter().enumerate().filter(own).map(|m| m.1)
}

/// What is not judged of the plies of `body`, since a strength is missing: the
/// materials, and what of each.
pub(crate) fn left_out(laid: &Laid) -> Vec<(String, &'static str)> {
    not_judged(used(laid))
}

/// The materials of its plies without any strength.
pub(crate) fn without_strength(laid: &Laid) -> Vec<String> {
    let none = |m: &&PlyMaterial| m.strength.is_none() && m.kind != Kind::Core;
    used(laid).filter(none).map(|m| m.name.clone()).collect()
}

/// The plies of a body as they lie, for any mesh of it.
pub(crate) struct Laying {
    pub(crate) laid: Arc<Laid>,
    /// Its name in the tree.
    name: String,
    cloths: Vec<Cloth>,
    /// What the plies went through since they hardened.
    pub(crate) around: Surroundings,
}

impl Laying {
    pub(crate) fn new(body: &LaidBody, asked: &Settings) -> Result<Laying, AnalysisError> {
        let laid = body.laid.clone().map_err(refused)?;
        let cloths = match asked.is_on("draped") {
            true => cloths(&laid, laid.start(), laid.mesh()).map_err(refused)?,
            false => Vec::new(),
        };
        let shrunk = used(&laid).any(|m| m.lamina.shrink != [0.0; 2]);
        Ok(Laying {
            name: body.name.clone(),
            cloths,
            around: Surroundings {
                warmer: warmer(asked),
                shrunk,
                ..Surroundings::default()
            },
            laid,
        })
    }

    /// The plies over each place of `centres`, and what the user should know of
    /// them, in words.
    pub(crate) fn on(
        &self,
        centres: &[DVec3],
    ) -> Result<(Vec<OnCell>, Vec<String>), AnalysisError> {
        let on = on_cells(&self.laid, &self.cloths, centres).map_err(|e| match e {
            // The study can go on without the cloth; the layup says why it
            // cannot be laid.
            LayupError::NotCovered { .. } | LayupError::TooCoarse { .. } => refused(format!(
                "{}: {e}. The Ply Book shows it. Or switch Directions of the draped cloth off: \
                 every ply keeps its written angle then",
                self.name
            )),
            e => refused(e),
        })?;
        let mut notes = Vec::new();
        if let Some(p) = on.locked.first() {
            notes.push(format!(
                "the cloth of {} locks at {} places, the first at ({:.1}, {:.1}, {:.1}): the \
                 directions of the fibres behind them are not sure",
                self.name,
                on.locked.len(),
                p.x,
                p.y,
                p.z
            ));
        }
        let woven = on.cells.iter().flat_map(|c| &c.stack.layers);
        let mut woven: Vec<&str> = woven
            .map(|l| (&self.laid.materials[l.material], l.shear))
            .filter(|(m, shear)| m.stays_woven(*shear))
            .map(|(m, _)| m.name.as_str())
            .collect();
        woven.sort_unstable();
        woven.dedup();
        notes.extend(woven.into_iter().map(|name| {
            format!(
                "{name} is sheared where it is draped, but its stiffness is taken as woven: its \
                 warp and weft are too different for the way it is worked out"
            )
        }));
        Ok((on.cells, notes))
    }
}
