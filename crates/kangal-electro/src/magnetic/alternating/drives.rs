// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each drive does to the equations.

use super::faces::{self, along, Behind, Carrying};
use super::model::{AlternatingModel, DriveWay};
use crate::magnetic::equations::Equations;
use crate::magnetic::{Flow, Winding};
use crate::ElectroError;
use kangal_field::vec3::{dot, V3};
use kangal_linsolve::c64;
use std::collections::HashMap;

/// The field of 1 V once around a solid ring, from its steady current
/// ([`crate::magnetic::ring`] with [`crate::magnetic::Way::Solid`]).
pub fn field_of_ring(flow: &Flow, conductivity: f64) -> Vec<(u32, V3)> {
    let volts = flow.resistance / conductivity;
    let own = |(t, j): &(u32, V3)| (*t, j.map(|v| volts * v));
    flow.density.iter().map(own).collect()
}

/// The right sides of 1 A in every drive, and how the solid ones hang on
/// their voltages.
pub(super) struct Sides<'a> {
    /// At every unknown, of each drive.
    pub given: Vec<Vec<f64>>,
    pub solid: Vec<Solid>,
    faces: &'a [Carrying],
}

pub(super) struct Solid {
    /// The number of its drive.
    pub drive: usize,
    /// `σ e`, by element.
    pub density: Vec<(u32, V3)>,
    /// Its product with every function.
    even: Vec<f64>,
    /// That of the faces of metal that goes by its skin, times the factor of
    /// the skin to come; empty: there are none.
    skin: Vec<f64>,
}

impl Solid {
    pub fn side(&self) -> Vec<c64> {
        let mut out: Vec<c64> = self.even.iter().map(|v| c64::new(*v, 0.0)).collect();
        for (o, v) in out.iter_mut().zip(&self.skin) {
            *o += Behind::Skin.factor() * *v;
        }
        out
    }

    /// With a potential.
    pub fn product(&self, potential: &[c64]) -> c64 {
        let skin = product(&self.skin, potential);
        product(&self.even, potential) + Behind::Skin.factor() * skin
    }
}

impl<'a> Sides<'a> {
    pub fn of(
        model: &AlternatingModel,
        equations: &Equations,
        faces: &'a [Carrying],
    ) -> Result<Sides<'a>, ElectroError> {
        let mut out = Sides {
            given: Vec::new(),
            solid: Vec::new(),
            faces,
        };
        for (i, d) in model.drives.iter().enumerate() {
            let mut given = match &d.way {
                DriveWay::Wound { turns, density, .. } => {
                    let all_turns = Winding {
                        name: d.name.clone(),
                        current: 1.0,
                        turns: *turns,
                        density: density.clone(),
                    };
                    let mut side = equations.current(&all_turns)?;
                    side.iter_mut().for_each(|v| *v *= turns);
                    side
                }
                DriveWay::Solid(s) => {
                    let mut side = equations.product(&s.closing)?;
                    equations.around(s.net, &mut side)?;
                    let own = |(t, e): &(u32, V3)| {
                        let k = model.inside(model.mesh.region[*t as usize]);
                        (*t, e.map(|v| k * v))
                    };
                    let density: Vec<_> = s.field.iter().map(own).collect();
                    let skin = match faces.is_empty() {
                        true => Vec::new(),
                        false => {
                            let e: HashMap<u32, V3> = s.field.iter().copied().collect();
                            faces::product(faces, &|t| e.get(&t).copied(), equations)?
                        }
                    };
                    out.solid.push(Solid {
                        drive: i,
                        even: equations.product(&density)?,
                        skin,
                        density,
                    });
                    side
                }
            };
            // A given current is even in each element and leaves no charge at
            // a node; what it seems to leave along an edge is of the elements.
            let first = given.len() - equations.gradients();
            given[first..].fill(0.0);
            out.given.push(given);
        }
        Ok(out)
    }

    /// The conductance between two solid drives: what 1 V in one drives
    /// through the other.
    pub fn conductance(&self, model: &AlternatingModel, a: usize, b: usize) -> c64 {
        let way = |i: usize| &model.drives[self.solid[i].drive].way;
        let (DriveWay::Solid(own), DriveWay::Solid(other)) = (way(a), way(b)) else {
            return c64::default();
        };
        let e: HashMap<u32, V3> = other.field.iter().copied().collect();
        let one = |(t, j): &(u32, V3)| {
            let e = e.get(t)?;
            Some(model.mesh.volume(*t as usize) * dot(*j, *e))
        };
        let even: f64 = self.solid[a].density.iter().filter_map(one).sum();
        if self.faces.is_empty() {
            return c64::new(even, 0.0);
        }
        let mine: HashMap<u32, V3> = own.field.iter().copied().collect();
        let skins = self.faces.iter().filter(|f| f.behind == Behind::Skin);
        let one = |f: &Carrying| {
            let (x, y) = (mine.get(&f.tet)?, e.get(&f.tet)?);
            Some(f.strength * f.flat.area * dot(along(f, *x), *y))
        };
        c64::new(even, 0.0) + Behind::Skin.factor() * skins.filter_map(one).sum::<f64>()
    }
}

/// `a · b` without a conjugate, `a` real.
pub(super) fn product(a: &[f64], b: &[c64]) -> c64 {
    let parts = a.iter().zip(b);
    parts.fold(c64::default(), |sum, (a, b)| sum + *b * *a)
}
