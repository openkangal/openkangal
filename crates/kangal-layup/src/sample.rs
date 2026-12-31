// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is met when the part is drilled at a point.

use crate::cloth::Cloth;
use crate::error::LayupError;
use crate::rosette::Rosette;
use crate::skin::{Skin, Spot};
use crate::zones::LaidPly;
use glam::DVec3;
use kangal_composite::{Kind, Layer, PlyMaterial, Stack};

/// A layer at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    pub ply: usize,
    /// Lower and upper side above the skin.
    pub z: [f64; 2],
    /// Degrees from the rosette there: the real one with a cloth, else that of the
    /// ply.
    pub angle: f64,
    /// Of the cloth from the right angle, degrees; 0 without a cloth.
    pub shear: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub spot: Spot,
    pub layers: Vec<Met>,
}

impl Sample {
    pub fn thickness(&self) -> f64 {
        self.layers.last().map_or(0.0, |l| l.z[1])
    }

    /// The laminate there with its real directions, for a calculation.
    pub fn stack(&self, plies: &[LaidPly]) -> Stack {
        let layer = |m: &Met| Layer {
            material: plies[m.ply].layer.material,
            angle: m.angle,
            thickness: Some(m.z[1] - m.z[0]),
            shear: m.shear,
        };
        Stack::new(self.layers.iter().map(layer).collect())
    }
}

/// The plies of a part with what is known of them.
pub struct Laid<'a> {
    pub skin: &'a Skin,
    pub plies: &'a [LaidPly],
    pub materials: &'a [PlyMaterial],
    pub rosette: &'a Rosette,
    /// One for each ply, or none at all.
    pub cloths: &'a [Cloth],
    /// A sheared cloth gets thicker as it gets narrower.
    pub thicker_by_shear: bool,
    /// Of the edges of a core against the skin, degrees; 0: upright.
    pub slant: f64,
}

/// A core lower than this share of its height is none.
const GONE: f64 = 0.05;

impl Laid<'_> {
    fn material(&self, ply: &LaidPly) -> Result<&PlyMaterial, LayupError> {
        let unknown = LayupError::Value("a layer names a material that is not there");
        self.materials.get(ply.layer.material).ok_or(unknown)
    }

    /// Of a ply as it is cured, away from its edges.
    pub(crate) fn height(&self, ply: &LaidPly) -> Result<f64, LayupError> {
        let own = self.material(ply)?.thickness;
        Ok(ply.layer.thickness.unwrap_or(own))
    }

    /// Is it a core with an edge of its own? One that ends with the part is cut
    /// with it.
    pub(crate) fn is_slanted(&self, ply: &LaidPly) -> bool {
        let core = self.material(ply).is_ok_and(|m| m.kind == Kind::Core);
        core && !ply.area.is_whole()
    }

    /// The layers at a point of the skin, from the skin up.
    pub fn sample(&self, p: DVec3) -> Result<Sample, LayupError> {
        self.sample_at(self.skin.on(p)?)
    }

    pub(crate) fn sample_at(&self, spot: Spot) -> Result<Sample, LayupError> {
        let mut layers = Vec::new();
        let mut z = 0.0;
        for (n, ply) in self.plies.iter().enumerate() {
            if !ply.area.contains(spot.point, spot.normal) {
                continue;
            }
            let mut t = self.height(ply)?;
            if self.slant > 0.0 && self.is_slanted(ply) {
                let near = ply.area.nearest(spot.point, spot.normal);
                let rise = near.map_or(0.0, |n| n.distance) * self.slant.to_radians().tan();
                if rise < GONE * t {
                    continue;
                }
                t = t.min(rise);
            }
            let (mut angle, mut shear) = (ply.layer.angle, 0.0);
            if let Some(cloth) = self.cloths.get(n) {
                let net = &cloth.at(&spot).net;
                let missed = LayupError::NotCovered { at: spot.point };
                let (cell, _) = net.flat(spot.point).ok_or(missed)?;
                shear = cell.shear;
                let wanted = self.rosette.direction(&spot, angle)?;
                angle += net.deviation(&spot, wanted).unwrap_or(0.0);
                if self.thicker_by_shear {
                    t /= shear.to_radians().cos();
                }
            }
            layers.push(Met {
                ply: n,
                z: [z, z + t],
                angle,
                shear,
            });
            z += t;
        }
        Ok(Sample { spot, layers })
    }

    /// Samples along a row of points: a section through the plies.
    pub fn section(&self, points: &[DVec3]) -> Result<Vec<Sample>, LayupError> {
        points.iter().map(|p| self.sample(*p)).collect()
    }

    /// The point above the skin where the last layer ends.
    pub fn top(&self, p: DVec3) -> Result<DVec3, LayupError> {
        let s = self.sample(p)?;
        Ok(s.spot.point + s.spot.normal * s.thickness())
    }
}
