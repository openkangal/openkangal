// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a magnetostatic computation is made of.

use super::laws::{even, straight, Answer, Law};
use crate::{ElectroError, ElectroMesh, Outside, MU_0};
use kangal_field::vec3::{add, dot, norm, sub, V3};

/// Bodies, what they are made of, and the currents in them.
#[derive(Clone, Debug)]
pub struct MagneticModel<'a> {
    pub mesh: &'a ElectroMesh,
    /// Of each region of the mesh, the room first.
    pub materials: Vec<MagneticMaterial>,
    pub windings: Vec<Winding>,
    pub outside: Outside,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MagneticMaterial {
    pub law: Law,
    /// Only with a straight law or that of a magnet, which needs one: its
    /// size there is that of the law.
    pub remanence: Remanence,
}

impl MagneticMaterial {
    /// Empty space, and all that hardly differs from it.
    pub const EMPTY: MagneticMaterial = MagneticMaterial::straight(1.0);

    pub const fn straight(permeability: f64) -> MagneticMaterial {
        MagneticMaterial {
            law: Law::Straight(permeability),
            remanence: Remanence::None,
        }
    }
}

/// The flux density (V·s/mm²) a magnet keeps when nothing pulls at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Remanence {
    #[default]
    None,
    Along(V3),
    /// Away from a line; below 0 towards it.
    Radial {
        point: V3,
        axis: V3,
        size: f64,
    },
}

impl Remanence {
    /// Its value at a place.
    pub fn at(&self, p: V3) -> V3 {
        match *self {
            Remanence::None => [0.0; 3],
            Remanence::Along(b) => b,
            Remanence::Radial { point, axis, size } => {
                let mut out = sub(p, point);
                let along = dot(out, axis);
                add(&mut out, -along, axis);
                let far = norm(out);
                match far > 0.0 {
                    true => out.map(|v| v * size / far),
                    false => [0.0; 3],
                }
            }
        }
    }

    fn is_usable(&self) -> bool {
        match self {
            Remanence::None => true,
            Remanence::Along(b) => b.iter().all(|v| v.is_finite()),
            Remanence::Radial { point, axis, size } => {
                (norm(*axis) - 1.0).abs() < 1e-9
                    && size.is_finite()
                    && point.iter().all(|v| v.is_finite())
            }
        }
    }
}

/// A coil or a conductor with a known current.
#[derive(Clone, Debug, PartialEq)]
pub struct Winding {
    pub name: String,
    /// In one turn, A.
    pub current: f64,
    pub turns: f64,
    /// The current density (1/mm²) for 1 A in all turns together, by
    /// element ([`super::ring`], [`super::between`]).
    pub density: Vec<(u32, V3)>,
}

impl MagneticMaterial {
    /// `kept`: the remanence there; `share`: what is left of it.
    pub(super) fn answer(&self, b: V3, kept: V3, share: f64) -> Answer {
        match &self.law {
            Law::Straight(permeability) => {
                // From the remanence on, where H is 0.
                straight(&even(1.0 / (MU_0 * permeability)), sub(b, kept))
            }
            Law::Magnet(curve) => curve.answer(b, kept, share),
            law => law.answer(b),
        }
    }

    fn is_usable(&self) -> bool {
        let is_magnet = self.remanence != Remanence::None;
        let fits = match &self.law {
            Law::Straight(_) => true,
            Law::Magnet(_) => is_magnet,
            _ => !is_magnet,
        };
        fits && self.law.is_usable() && self.remanence.is_usable()
    }
}

impl MagneticModel<'_> {
    pub(super) fn check(&self) -> Result<(), ElectroError> {
        let bad = |what: String| Err(ElectroError::BadValue(what));
        self.mesh.check(self.materials.len())?;
        for (r, m) in self.materials.iter().enumerate() {
            if !m.is_usable() {
                return bad(format!("the magnetic values of region {r}"));
            }
        }
        if !(self.outside.radius > 0.0 && self.outside.radius.is_finite()) {
            return bad("the size of the room".into());
        }
        let count = self.mesh.tets.len();
        for w in &self.windings {
            let there =
                |(t, j): &(u32, V3)| (*t as usize) < count && j.iter().all(|v| v.is_finite());
            if !(w.current.is_finite() && w.turns.is_finite() && w.density.iter().all(there)) {
                return bad(format!("the current of {}", w.name));
            }
        }
        Ok(())
    }

    pub(super) fn is_curved(&self) -> bool {
        self.materials.iter().any(|m| m.law.is_curved())
    }
}
