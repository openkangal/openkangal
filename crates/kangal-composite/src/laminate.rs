// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stack with the values of its materials, and its stiffness.

use crate::cloth::{sheared, Threads};
use crate::error::CompositeError;
use crate::material::{Kind, PlyMaterial};
use crate::matrix::{inverse, times, Matrix3, Matrix6};
use crate::stack::Stack;
use crate::turn::stiffness_to_laminate;

/// A layer at its height.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub material: PlyMaterial,
    /// Degrees.
    pub angle: f64,
    /// The lower and the upper side.
    pub z: [f64; 2],
    /// Of a cloth that is sheared: its material is then that of the layer as it
    /// lies, about the line between the threads.
    threads: Option<Threads>,
}

impl Placed {
    pub fn thickness(&self) -> f64 {
        self.z[1] - self.z[0]
    }

    /// From the first axis of the laminate to that of the layer: the fibres,
    /// or the line between the threads of a sheared cloth.
    pub fn radians(&self) -> f64 {
        self.angle.to_radians() + self.threads.map_or(0.0, |t| t.axis())
    }

    /// The stress a criterion is asked with, of one in the axes of the layer:
    /// along the threads of a sheared cloth, else the same.
    pub(crate) fn judged(&self, stress: [f64; 3]) -> [f64; 3] {
        match &self.threads {
            Some(t) => t.stress(self.material.lamina.strain_of(stress)),
            None => stress,
        }
    }

    /// The same of the shear stresses through the layer.
    pub fn judged_through(&self, shear: [f64; 2]) -> [f64; 2] {
        self.threads.map_or(shear, |t| t.through(shear))
    }

    /// Stress over strain in the axes of the laminate.
    pub(crate) fn turned_stiffness(&self) -> Matrix3 {
        stiffness_to_laminate(&self.material.lamina.stiffness(), self.radians())
    }
}

/// Where in a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Bottom,
    Middle,
    Top,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::Bottom, Place::Middle, Place::Top];

    pub(crate) fn height(self, [low, high]: [f64; 2]) -> f64 {
        match self {
            Place::Bottom => low,
            Place::Middle => 0.5 * (low + high),
            Place::Top => high,
        }
    }
}

/// Forces and moments per width over the strains of the middle plane and the
/// curvatures, `strain(z) = strain + z curvature`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stiffness {
    pub a: Matrix3,
    pub b: Matrix3,
    pub d: Matrix3,
}

impl Stiffness {
    pub(crate) fn whole(&self) -> Matrix6 {
        let mut m = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = self.a[i][j];
                m[i][3 + j] = self.b[i][j];
                m[3 + i][j] = self.b[i][j];
                m[3 + i][3 + j] = self.d[i][j];
            }
        }
        m
    }

    /// Strains and curvatures over forces and moments.
    pub fn compliance(&self, thickness: f64) -> Result<Matrix6, CompositeError> {
        // Curvatures times the thickness are of the size of strains.
        let scale = |i: usize| if i < 3 { 1.0 } else { thickness };
        let mut m = self.whole();
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v /= scale(i) * scale(j);
            }
        }
        let mut out = inverse(&m).ok_or(CompositeError::NoStiffness)?;
        for (i, row) in out.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v /= scale(i) * scale(j);
            }
        }
        Ok(out)
    }

    /// Forces `x y xy`, then moments.
    pub fn forces(&self, strains: &[f64; 6]) -> [f64; 6] {
        times(&self.whole(), strains)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Laminate {
    layers: Vec<Placed>,
}

impl Laminate {
    pub fn new(stack: &Stack, materials: &[PlyMaterial]) -> Result<Laminate, CompositeError> {
        let mut placed = Vec::with_capacity(stack.layers.len());
        let mut z = 0.0;
        for (n, l) in stack.layers.iter().enumerate() {
            let unknown = CompositeError::UnknownMaterial {
                layer: n,
                material: l.material,
            };
            let material = materials.get(l.material).ok_or(unknown)?;
            material.check()?;
            let t = l.thickness.unwrap_or(material.thickness);
            if !(t > 0.0 && t.is_finite()) {
                return Err(CompositeError::Thickness { layer: n });
            }
            if !l.angle.is_finite() {
                return Err(CompositeError::Angle { layer: n });
            }
            if !l.shear.is_finite() || l.shear.abs() >= 90.0 {
                return Err(CompositeError::Angle { layer: n });
            }
            let mut material = material.clone();
            let mut threads = None;
            if let Some((lamina, own)) = sheared(&material, l.shear) {
                (material.lamina, threads) = (lamina, Some(own));
            }
            placed.push(Placed {
                material,
                angle: l.angle,
                z: [z, z + t],
                threads,
            });
            z += t;
        }
        if placed.is_empty() {
            return Err(CompositeError::Empty);
        }
        for l in &mut placed {
            l.z = l.z.map(|v| v - 0.5 * z);
        }
        Ok(Laminate { layers: placed })
    }

    pub fn layers(&self) -> &[Placed] {
        &self.layers
    }

    pub(crate) fn layers_mut(&mut self) -> &mut [Placed] {
        &mut self.layers
    }

    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(Placed::thickness).sum()
    }

    /// kg/mm².
    pub fn mass_per_area(&self) -> f64 {
        let own = |l: &Placed| l.material.density * l.thickness();
        self.layers.iter().map(own).sum()
    }

    pub fn has_core(&self) -> bool {
        self.layers.iter().any(|l| l.material.kind == Kind::Core)
    }

    pub fn stiffness(&self) -> Stiffness {
        let mut out = Stiffness {
            a: [[0.0; 3]; 3],
            b: [[0.0; 3]; 3],
            d: [[0.0; 3]; 3],
        };
        for l in &self.layers {
            let q = l.turned_stiffness();
            let [low, high] = l.z;
            let (t, mid) = (high - low, 0.5 * (low + high));
            for i in 0..3 {
                for j in 0..3 {
                    out.a[i][j] += q[i][j] * t;
                    out.b[i][j] += q[i][j] * t * mid;
                    out.d[i][j] += q[i][j] * t * (mid * mid + t * t / 12.0);
                }
            }
        }
        out
    }
}
