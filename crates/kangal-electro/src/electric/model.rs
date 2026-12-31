// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an electrostatic computation is made of.

use crate::{ElectroError, ElectroMesh, Outside};
use kangal_field::vec3::{times, V3};

/// Bodies, what they are made of and what charges them.
#[derive(Clone, Debug)]
pub struct ElectricModel<'a> {
    pub mesh: &'a ElectroMesh,
    /// Of each region of the mesh, the room first.
    pub permittivity: Vec<Permittivity>,
    pub conductors: Vec<Conductor>,
    pub charges: Vec<Charge>,
    pub outside: Outside,
}

/// How much better than empty space a material carries the field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permittivity {
    Same(f64),
    /// By rows, in the axes of the mesh; symmetric.
    Tensor([V3; 3]),
}

impl Permittivity {
    pub(crate) fn times(&self, v: V3) -> V3 {
        match self {
            Permittivity::Same(e) => v.map(|v| e * v),
            Permittivity::Tensor(m) => times(m, v),
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        match self {
            Permittivity::Same(e) => *e > 0.0 && e.is_finite(),
            Permittivity::Tensor(m) => {
                let size = m.iter().flatten().fold(0.0f64, |s, v| s.max(v.abs()));
                let same = |i: usize, j: usize| (m[i][j] - m[j][i]).abs() <= 1e-9 * size;
                let det2 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
                let det3 = kangal_field::vec3::dot(m[0], kangal_field::vec3::cross(m[1], m[2]));
                size.is_finite()
                    && same(0, 1)
                    && same(1, 2)
                    && same(2, 0)
                    && m[0][0] > 0.0
                    && det2 > 0.0
                    && det3 > 0.0
            }
        }
    }
}

/// Where the voltage is the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Conductor {
    pub name: String,
    pub on: ConductorOn,
    pub drive: Drive,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConductorOn {
    /// Whole regions, inside which there is no field.
    pub regions: Vec<u32>,
    /// Triangles of the mesh: a thin coating.
    pub faces: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drive {
    /// V.
    Voltage(f64),
    /// C; 0 for a conductor that hangs free.
    Charge(f64),
}

/// Charge that sits in an insulator.
#[derive(Clone, Debug, PartialEq)]
pub struct Charge {
    pub name: String,
    pub on: ChargeOn,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChargeOn {
    /// C/mm³.
    Region { region: u32, density: f64 },
    /// C/mm².
    Faces { faces: Vec<[u32; 3]>, density: f64 },
}

impl ElectricModel<'_> {
    pub(crate) fn check(&self) -> Result<(), ElectroError> {
        let bad = |what: String| Err(ElectroError::BadValue(what));
        self.mesh.check(self.permittivity.len())?;
        if let Some(r) = self.permittivity.iter().position(|e| !e.is_usable()) {
            return bad(format!("the permittivity of region {r}"));
        }
        if !(self.outside.radius > 0.0 && self.outside.radius.is_finite()) {
            return bad("the size of the room".into());
        }
        let regions = self.permittivity.len() as u32;
        let count = self.mesh.nodes.len() as u32;
        let there = |f: &[u32; 3]| f.iter().all(|v| *v < count);
        for c in &self.conductors {
            let (Drive::Voltage(v) | Drive::Charge(v)) = c.drive;
            if !v.is_finite() {
                return bad(format!("the value of {}", c.name));
            }
            if c.on.regions.is_empty() && c.on.faces.is_empty()
                || c.on.regions.iter().any(|r| *r >= regions)
                || !c.on.faces.iter().all(there)
            {
                return bad(format!("the place of {}", c.name));
            }
        }
        for c in &self.charges {
            let good = match &c.on {
                ChargeOn::Region { region, density } => *region < regions && density.is_finite(),
                ChargeOn::Faces { faces, density } => {
                    density.is_finite() && faces.iter().all(there)
                }
            };
            if !good {
                return bad(format!("the charge {}", c.name));
            }
        }
        Ok(())
    }

    /// Is a region part of a conductor?
    pub(crate) fn conducting(&self) -> Vec<bool> {
        let mut out = vec![false; self.permittivity.len()];
        for r in self.conductors.iter().flat_map(|c| &c.on.regions) {
            out[*r as usize] = true;
        }
        out
    }
}
