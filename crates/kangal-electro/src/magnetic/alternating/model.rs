// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computation at one frequency is made of.

use super::circuits::{self, Circuit};
use super::core::CoreLoss;
use super::faces::Coat;
use super::wound::{RoundWire, DENSEST};
use crate::magnetic::model::MagneticMaterial;
use crate::magnetic::Remanence;
use crate::{ElectroError, ElectroMesh, Outside};
use kangal_field::vec3::V3;
use kangal_linsolve::c64;

#[derive(Clone, Debug)]
pub struct AlternatingModel<'a> {
    pub mesh: &'a ElectroMesh,
    /// Of each region of the mesh, the room first; without a remanence. Iron
    /// with a curve is taken as straight in each element, so that it holds as
    /// much energy at the peak of the swing as the curve does.
    pub materials: Vec<MagneticMaterial>,
    /// S/mm of each region in which currents can go around; 0: none do.
    pub conductivity: Vec<f64>,
    /// Of each region, when it is a stack of thin sheets. Its conductivity
    /// above is 0.
    pub sheets: Vec<Option<Sheets>>,
    /// Of each region, when it is ferrite or powder whose loss is known.
    pub cores: Vec<Option<CoreLoss>>,
    pub drives: Vec<Drive>,
    /// Faces of one voltage each, where currents come into metal or leave.
    pub ends: Vec<[u32; 3]>,
    pub outside: Outside,
    /// Hz.
    pub frequency: f64,
    /// Regions of solid metal that go by their skin: nothing is computed
    /// inside. They touch no other metal and have a straight law.
    pub by_skin: Vec<u32>,
    pub coats: Vec<Coat>,
    /// Give the currents of the drives in them.
    pub circuits: Vec<Circuit>,
}

/// Sheets that no current crosses, and along which the flux runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheets {
    /// mm.
    pub thickness: f64,
    /// S/mm.
    pub conductivity: f64,
}

/// A coil or conductor with a known current.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub name: String,
    /// A, effective, in one turn.
    pub current: c64,
    pub way: DriveWay,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DriveWay {
    /// Many thin wires: the density (1/mm²) for 1 A in all turns together.
    Wound {
        turns: f64,
        density: Vec<(u32, V3)>,
        /// `None`: wires so thin that they lose as with steady current.
        wire: Option<RoundWire>,
    },
    Solid(SolidDrive),
}

/// One solid conductor, in which the current spreads as the field lets it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolidDrive {
    /// The field of 1 V between its ends or once around it, 1/mm.
    pub field: Vec<(u32, V3)>,
    /// How 1 A goes on through the room where the conductor ends inside of
    /// it, 1/mm².
    pub closing: Vec<(u32, V3)>,
    /// The net current along a column of 1 A in it.
    pub net: f64,
}

impl AlternatingModel<'_> {
    pub(super) fn check(&self) -> Result<(), ElectroError> {
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        self.mesh.check(self.materials.len())?;
        let regions = self.materials.len();
        let lists = [self.conductivity.len(), self.sheets.len(), self.cores.len()];
        if lists != [regions; 3] {
            return bad("the conductivities");
        }
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if !positive(self.frequency) {
            return bad("a frequency that is not above 0");
        }
        if self
            .materials
            .iter()
            .any(|m| m.remanence != Remanence::None)
        {
            return bad("a magnet in an alternating field");
        }
        if !self.conductivity.iter().all(|k| *k == 0.0 || positive(*k)) {
            return bad("a conductivity below 0");
        }
        let good = |s: &Sheets| positive(s.thickness) && positive(s.conductivity);
        if !self.sheets.iter().flatten().all(good) {
            return bad("the thickness of the sheets");
        }
        if !self.cores.iter().flatten().all(CoreLoss::is_usable) {
            return bad("the loss of a core");
        }
        let is_solid = |r: &u32| self.conductivity.get(*r as usize).is_some_and(|k| *k > 0.0);
        if !self.by_skin.iter().all(is_solid) {
            return bad("a body without currents that goes by its skin");
        }
        // The way on of a current that ends inside the room leads through all
        // of it, and nothing leads through metal that is not computed.
        let open = |d: &&Drive| matches!(&d.way, DriveWay::Solid(s) if !s.closing.is_empty());
        if let Some(d) = self
            .drives
            .iter()
            .find(open)
            .filter(|_| !self.by_skin.is_empty())
        {
            return Err(ElectroError::NoWay(format!(
                "{}: its current begins or ends inside the room, which cannot be computed beside \
                 metal that goes by its skin. Let the conductor reach two flat ends of the room, \
                 or mesh the inside of the metal",
                d.name
            )));
        }
        if !(self.coats.iter()).all(|c| positive(c.sheet) && (c.region as usize) < regions) {
            return bad("the thickness or conductivity of a coat");
        }
        circuits::check(self)?;
        let count = self.mesh.tets.len();
        for d in &self.drives {
            if let DriveWay::Wound {
                turns,
                density,
                wire: Some(w),
            } = &d.way
            {
                if !(positive(w.diameter) && positive(w.conductivity) && w.strands >= 1.0) {
                    return bad(&format!("the wire of {}", d.name));
                }
                let sizes = density.iter().map(|(_, j)| kangal_field::vec3::norm(*j));
                let mean = sizes.sum::<f64>() / density.len().max(1) as f64;
                if turns * w.section() * mean > DENSEST {
                    return bad(&format!(
                        "the wire of {}, which has more metal than the coil has room for,",
                        d.name
                    ));
                }
            }
            let lists = match &d.way {
                DriveWay::Wound { density, .. } => [density.as_slice(), &[]],
                DriveWay::Solid(s) => [s.field.as_slice(), &s.closing],
            };
            let there =
                |(t, j): &(u32, V3)| (*t as usize) < count && j.iter().all(|v| v.is_finite());
            if !(d.current.re.is_finite() && d.current.im.is_finite())
                || !lists.into_iter().flatten().all(there)
            {
                return bad(&format!("the current of {}", d.name));
            }
        }
        Ok(())
    }

    /// S/mm where currents are computed inside of region `r`, else 0.
    pub(super) fn inside(&self, r: u32) -> f64 {
        match self.by_skin.contains(&r) {
            true => 0.0,
            false => self.conductivity[r as usize],
        }
    }

    /// By element: do currents go around in it?
    pub(super) fn is_metal(&self) -> Vec<bool> {
        let of: Vec<bool> = (0..self.conductivity.len() as u32)
            .map(|r| self.inside(r) > 0.0)
            .collect();
        self.mesh.region.iter().map(|r| of[*r as usize]).collect()
    }

    /// By element: is nothing computed in it?
    pub(super) fn is_hollow(&self) -> Vec<bool> {
        let of = |r: &u32| self.by_skin.contains(r);
        self.mesh.region.iter().map(of).collect()
    }

    /// 1/s: how fast the phase turns.
    pub(super) fn turning(&self) -> f64 {
        std::f64::consts::TAU * self.frequency
    }
}
