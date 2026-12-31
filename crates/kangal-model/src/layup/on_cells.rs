// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plies on the elements of a shell that lies on the surface of a layup
//! (docs/design/composites.md, "A study takes over a layup").

use super::build::Laid;
use glam::DVec3;
use kangal_analysis::laid::OnCell;
use kangal_layup::{Area, Cloth, LayupError};

/// What lies on every element, and the places where the cloth locks: the
/// directions of the fibres around them are not sure.
#[derive(Clone, Debug, PartialEq)]
pub struct OnCells {
    pub cells: Vec<OnCell>,
    pub locked: Vec<DVec3>,
}

/// `centres`: the middle of each element, which may lie off a curved surface.
/// `cloths` as in [`Laid::with`].
pub fn on_cells(laid: &Laid, cloths: &[Cloth], centres: &[DVec3]) -> Result<OnCells, LayupError> {
    let all = laid.with(cloths);
    let areas: Vec<&Area> = laid.plies.iter().map(|p| &p.area).collect();
    let mut cells = Vec::with_capacity(centres.len());
    for centre in centres {
        let sample = all.sample(laid.skin.at(*centre, None).point);
        let sample = sample.map_err(|e| match cloths.first() {
            Some(cloth) => laid.told(e, &areas, cloth.pieces[0].net.mesh()),
            None => e,
        })?;
        if sample.layers.is_empty() {
            return Err(LayupError::Value(
                "a part of the surface has no plies: make the elements smaller there",
            ));
        }
        cells.push(OnCell {
            stack: sample.stack(&laid.plies),
            plies: sample.layers.iter().map(|m| m.ply).collect(),
            up: sample.spot.normal,
            zero: laid.rosette.zero(&sample.spot)?,
        });
    }
    let mut locked = Vec::new();
    for cloth in cloths {
        locked.extend(cloth.places()?);
    }
    Ok(OnCells { cells, locked })
}
