// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elastic law one element is computed with, whether all have the same or
//! each its own (docs/design/directions.md).

use super::Placed;
use crate::conditions::fitted::{at_corners, even, fitted, weights_at_node, AtCorners};
use crate::volume::is_shared;
use kangal_field::{ElementType, Mesh};

/// The laws of the elements of a mesh.
#[derive(Clone, Copy)]
pub(crate) enum Laws<'a> {
    /// The same in every element.
    Even([[f64; 6]; 6]),
    Placed(&'a Placed),
}

/// The law of one element.
pub(crate) struct ElementLaw {
    /// Stress for a unit strain.
    pub d: [[f64; 6]; 6],
    /// The strain without stress at the corners, by component. As in the
    /// thermal load the element takes its best fit of one degree below its
    /// displacements, else the rest would come out as a false stress.
    free: Option<[AtCorners; 6]>,
    ty: ElementType,
}

impl Laws<'_> {
    /// Stress for a unit strain in element `e`.
    pub fn stiffness(&self, e: usize) -> [[f64; 6]; 6] {
        match self {
            Laws::Even(d) => *d,
            Laws::Placed(p) => p.stiffness(e),
        }
    }

    /// Adds what lies inside element `e` and on its faces to its stiffness.
    pub fn add_inside(&self, e: usize, ke: &mut [f64]) {
        if let Laws::Placed(p) = self {
            if let Some(inside) = &p.inside {
                inside.add_to(e, ke);
            }
        }
    }

    /// Of element `e` of `mesh`.
    pub fn of(&self, mesh: &Mesh, e: usize) -> ElementLaw {
        let (d, ty) = (self.stiffness(e), mesh.element_type(e));
        let mut free: Option<[AtCorners; 6]> = match self {
            Laws::Placed(Placed {
                free: Some(free), ..
            }) => {
                let of = |k: usize| fitted(mesh, e, |n| free[k][n as usize]);
                Some(std::array::from_fn(of))
            }
            _ => None,
        };
        if let Laws::Placed(Placed {
            jumps: Some(jumps), ..
        }) = self
        {
            let own = free.get_or_insert_with(|| [even(0.0); 6]);
            for (at, more) in own.iter_mut().zip(jumps[e]) {
                at.iter_mut().zip(even(more)).for_each(|(v, m)| *v += m);
            }
        }
        if let Some(free) = free.as_mut().filter(|_| is_shared(ty, &d)) {
            even_growth(free);
        }
        ElementLaw { d, free, ty }
    }
}

impl ElementLaw {
    /// The strain without stress where the linear functions of the corners
    /// are `l`.
    pub fn free(&self, l: &AtCorners) -> [f64; 6] {
        match &self.free {
            Some(free) => std::array::from_fn(|k| at_corners(&free[k], l)),
            None => [0.0; 6],
        }
    }

    /// The part of `strain` at `l` that carries stress.
    pub fn carrying(&self, strain: [f64; 6], l: &AtCorners) -> [f64; 6] {
        if self.free.is_none() {
            return strain;
        }
        let free = self.free(l);
        std::array::from_fn(|k| strain[k] - free[k])
    }

    /// [`Self::carrying`] at node `a` of the element.
    pub fn carrying_at_node(&self, strain: [f64; 6], a: usize) -> [f64; 6] {
        self.carrying(strain, &weights_at_node(self.ty, a))
    }

    /// The stress of a strain that carries it.
    pub fn times(&self, strain: [f64; 6]) -> [f64; 6] {
        let mut out = [0.0; 6];
        for (out, row) in out.iter_mut().zip(&self.d) {
            for (d, e) in row.iter().zip(strain) {
                *out += d * e;
            }
        }
        out
    }
}

/// Gives a strain at the four corners of a tetrahedron the same change of volume
/// everywhere, its mean.
pub(crate) fn even_growth(free: &mut [AtCorners; 6]) {
    let at = [0, 1, 2, 3].map(|c| free[0][c] + free[1][c] + free[2][c]);
    let mean = at.iter().sum::<f64>() / 4.0;
    for own in &mut free[..3] {
        for (v, at) in own.iter_mut().zip(at) {
            *v += (mean - at) / 3.0;
        }
    }
}

/// The stiffness against an even change of volume and the mean one against
/// shear of the elastic constants `d`; `None` unless they are positive
/// definite. Fibres that are stiff along themselves do not count as stiff
/// against a change of volume: the pressure is the same from all sides.
pub(crate) fn isotropic_part(d: &[[f64; 6]; 6]) -> Option<[f64; 2]> {
    let soft = dual(&factor(d)?, &[1.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    Some([1.0 / soft, (d[3][3] + d[4][4] + d[5][5]) / 3.0])
}

/// The lower factor of `d`; `None` unless it is finite and positive definite.
pub(super) fn factor(d: &[[f64; 6]; 6]) -> Option<[[f64; 6]; 6]> {
    let mut l = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..=i {
            let rest = d[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
            if i == j {
                // Far below the diagonal nothing but rounding is left.
                if !(rest.is_finite() && rest > 1e-12 * d[i][i]) {
                    return None;
                }
                l[i][i] = rest.sqrt();
            } else {
                l[i][j] = rest / l[j][j];
            }
        }
    }
    Some(l)
}

/// `s · d⁻¹ s` with the lower factor `l` of `d`.
pub(super) fn dual(l: &[[f64; 6]; 6], s: &[f64]) -> f64 {
    let mut y = [0.0; 6];
    for i in 0..6 {
        let known: f64 = (0..i).map(|k| l[i][k] * y[k]).sum();
        y[i] = (s[i] - known) / l[i][i];
    }
    y.iter().map(|y| y * y).sum()
}
