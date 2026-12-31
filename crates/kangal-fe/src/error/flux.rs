// SPDX-License-Identifier: AGPL-3.0-or-later
//! The raw flux of a solution, sampled where the elements are most accurate.
//!
//! Design: `docs/design/error-estimate.md`.

use super::shape::{gradients, sample_points, shape};
use super::{tet_block, EstimateError, MAX_COMPONENTS};
use crate::volume::{is_shared, with_growth};
use kangal_field::{ElementBlock, ElementType, Mesh};

/// A flux at the sample points of every element: the centroid of a Tet4, the
/// four Gauss points of a Tet10 (point `k` is the one nearest to corner `k`).
#[derive(Clone, Debug)]
pub struct Flux {
    components: usize,
    points: usize,
    values: Vec<f64>,
}

impl Flux {
    /// Take values the caller has already: by element, sample point,
    /// component.
    pub fn new(mesh: &Mesh, components: usize, values: Vec<f64>) -> Result<Flux, EstimateError> {
        let block = tet_block(mesh)?;
        let points = sample_points(block.ty).len();
        if components == 0 || components > MAX_COMPONENTS {
            return Err(EstimateError::BadSetting("the number of components"));
        }
        if values.len() != block.len() * points * components {
            return Err(EstimateError::WrongSize("the flux values"));
        }
        if let Some(i) = values.iter().position(|v| !v.is_finite()) {
            return Err(EstimateError::NotFinite(i / (points * components)));
        }
        Ok(Flux {
            components,
            points,
            values,
        })
    }

    /// An error unless the flux was made on such elements.
    pub(super) fn check(&self, block: &ElementBlock) -> Result<(), EstimateError> {
        if self.elements() == block.len() && self.points == sample_points(block.ty).len() {
            Ok(())
        } else {
            Err(EstimateError::WrongSize("the flux values"))
        }
    }

    pub fn components(&self) -> usize {
        self.components
    }

    /// Sample points per element.
    pub fn points(&self) -> usize {
        self.points
    }

    pub fn elements(&self) -> usize {
        self.values.len() / (self.points * self.components)
    }

    /// The stress of elements of type `ty` with the elastic constants `d`, by
    /// element: those that share their change of volume have one mean stress.
    #[must_use]
    pub fn shared(mut self, ty: ElementType, d: impl Fn(usize) -> [[f64; 6]; 6]) -> Flux {
        if self.components != 6 {
            return self;
        }
        for (e, own) in self.values.chunks_exact_mut(6 * self.points).enumerate() {
            if !is_shared(ty, &d(e)) {
                continue;
            }
            let sum: f64 = own.chunks_exact(6).map(|s| s[0] + s[1] + s[2]).sum();
            let mean = sum / self.points as f64;
            for s in own.chunks_exact_mut(6) {
                with_growth(s.try_into().expect("six components"), mean);
            }
        }
        self
    }

    /// The flux at sample point `k` of element `e`.
    pub fn at(&self, e: usize, k: usize) -> &[f64] {
        let i = (e * self.points + k) * self.components;
        &self.values[i..i + self.components]
    }
}

/// What a material law sees at a sample point.
pub struct Sample<'a> {
    pub element: usize,
    /// The nodes of the element and the weight of each at this point: enough
    /// to interpolate a temperature or any other nodal value.
    pub nodes: &'a [u32],
    pub shape: &'a [f64],
    /// Gradient of each component of the nodal field.
    pub gradient: &'a [[f64; 3]],
}

/// The flux of a nodal field with `per_node` components (1 for a
/// temperature, 3 for a displacement): `law` turns the gradient at a sample
/// point into the `components` of the flux.
pub fn gradient_flux(
    mesh: &Mesh,
    nodal: &[f64],
    per_node: usize,
    components: usize,
    law: impl Fn(&Sample, &mut [f64]),
) -> Result<Flux, EstimateError> {
    let block = tet_block(mesh)?;
    if per_node == 0 || per_node > 3 {
        return Err(EstimateError::BadSetting("the components per node"));
    }
    if components == 0 || components > MAX_COMPONENTS {
        return Err(EstimateError::BadSetting("the number of components"));
    }
    if nodal.len() != per_node * mesh.nodes.len() {
        return Err(EstimateError::WrongSize("the nodal values"));
    }
    let points = sample_points(block.ty);
    let mut values = vec![0.0; block.len() * points.len() * components];
    let mut out = values.chunks_exact_mut(components);
    for e in 0..block.len() {
        let conn = block.element(e);
        for &l in points {
            let (g, _) =
                gradients(block.ty, &mesh.nodes, conn, l).ok_or(EstimateError::BadElement(e))?;
            let n = shape(block.ty, l);
            let mut grad = [[0.0; 3]; 3];
            for (&id, g) in conn.iter().zip(&g) {
                for (c, row) in grad.iter_mut().enumerate().take(per_node) {
                    let u = nodal[per_node * id as usize + c];
                    for (r, g) in row.iter_mut().zip(g) {
                        *r += u * g;
                    }
                }
            }
            let sample = Sample {
                element: e,
                nodes: conn,
                shape: &n[..conn.len()],
                gradient: &grad[..per_node],
            };
            law(&sample, out.next().expect("one slot per sample point"));
        }
    }
    Flux::new(mesh, components, values)
}

/// The stress of a displacement field, order `xx yy zz yz xz xy`; `d` gives
/// the elastic matrix of an element. Thermal strain is not taken off: with
/// one, use [`gradient_flux`] and its own law.
pub fn stress_flux(
    mesh: &Mesh,
    displacement: &[f64],
    d: impl Fn(usize) -> [[f64; 6]; 6],
) -> Result<Flux, EstimateError> {
    let flux = gradient_flux(mesh, displacement, 3, 6, |s, out| {
        let g = s.gradient;
        let strain = [
            g[0][0],
            g[1][1],
            g[2][2],
            g[1][2] + g[2][1],
            g[0][2] + g[2][0],
            g[0][1] + g[1][0],
        ];
        for (out, row) in out.iter_mut().zip(d(s.element)) {
            *out = row.iter().zip(strain).map(|(d, e)| d * e).sum();
        }
    })?;
    Ok(flux.shared(tet_block(mesh)?.ty, d))
}

/// Stress times elastic strain of an isotropic material: the dual of a
/// stress (twice the strain energy density).
pub fn stress_energy(young: f64, poisson: f64, s: &[f64]) -> f64 {
    let trace = s[0] + s[1] + s[2];
    let square = s[..3].iter().map(|x| x * x).sum::<f64>()
        + 2.0 * s[3..6].iter().map(|x| x * x).sum::<f64>();
    ((1.0 + poisson) * square - poisson * trace * trace) / young
}
