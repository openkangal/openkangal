// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ply as it is laid: one cloth, or one for each of its pieces.

use crate::area::Area;
use crate::error::LayupError;
use crate::net::{Drape, Net};
use crate::skin::{Skin, Spot};
use glam::DVec3;

#[derive(Clone, Debug)]
pub struct ClothPiece {
    pub area: Area,
    pub net: Net,
}

#[derive(Clone, Debug)]
pub struct Cloth {
    /// At least one.
    pub pieces: Vec<ClothPiece>,
}

impl Cloth {
    /// Lays each piece as `how` says for it.
    pub fn lay(
        skin: &Skin,
        pieces: Vec<Area>,
        how: impl Fn(&Area) -> Result<Drape, LayupError>,
    ) -> Result<Cloth, LayupError> {
        if pieces.is_empty() {
            return Err(LayupError::NoArea);
        }
        let own = pieces.into_iter().map(|area| {
            let net = Net::drape(skin, &area, &how(&area)?)?;
            Ok(ClothPiece { area, net })
        });
        Ok(Cloth {
            pieces: own.collect::<Result<_, LayupError>>()?,
        })
    }

    /// The piece that lies at a place of the ply.
    pub fn at(&self, spot: &Spot) -> &ClothPiece {
        let off = |p: &ClothPiece| match p.area.nearest(spot.point, spot.normal) {
            Some(n) if n.inside => 0.0,
            Some(n) => n.distance,
            None => f64::INFINITY,
        };
        let near = |a: &&ClothPiece, b: &&ClothPiece| off(a).total_cmp(&off(b));
        self.pieces.iter().min_by(near).unwrap_or(&self.pieces[0])
    }

    /// Where the pieces cannot be laid.
    pub fn places(&self) -> Result<Vec<DVec3>, LayupError> {
        let mut out = Vec::new();
        for p in &self.pieces {
            match p.net.pattern(&p.area) {
                Ok(draft) => out.extend(draft.places()),
                Err(LayupError::Locked { places }) => out.extend(places),
                Err(LayupError::NotCovered { at }) => out.push(at),
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    /// The largest shear of all pieces, degrees, and where it is.
    pub fn largest_shear(&self) -> Option<(f64, DVec3)> {
        let all = (self.pieces.iter()).filter_map(|p| p.net.largest_shear(&p.area));
        all.max_by(|a, b| a.0.total_cmp(&b.0))
    }
}
