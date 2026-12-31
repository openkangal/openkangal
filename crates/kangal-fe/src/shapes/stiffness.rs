// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stiffness, mass and strains of an element of any shape.

use super::{inner, mean};
use crate::element::gathered;
use kangal_field::solid::{node_place, stiffness_rule, Local, Solid};
use kangal_field::vec3::V3;
use kangal_field::ElementType;

/// The stiffness as the studies should use it, row by row, three rows per
/// node; `d` is stress for a unit strain. A brick with 8 nodes gets inner modes
/// that let it bend, wedges with 6 and pyramids with 5 one change of volume for
/// the whole element; the others are [`plain_stiffness`]. `None` for an element
/// that is flat or folded over.
pub fn stiffness(solid: &Solid, d: &[[f64; 6]; 6]) -> Option<Vec<f64>> {
    match solid.ty {
        ElementType::Hex8 => inner::stiffness(solid, d),
        ElementType::Wedge6 | ElementType::Pyramid5 => mean::stiffness(solid, d),
        _ => plain_stiffness(solid, d),
    }
}

/// The stiffness of the shape functions alone. Linear elements are much too
/// stiff in bending with it.
pub fn plain_stiffness(solid: &Solid, d: &[[f64; 6]; 6]) -> Option<Vec<f64>> {
    let count = solid.count();
    let mut out = vec![0.0; 9 * count * count];
    for (p, w) in stiffness_rule(solid.ty) {
        let at = solid.at(p)?;
        add_stiffness(&mut out, &at.gradient[..count], d, w * at.det);
    }
    Some(out)
}

/// Adds `volume · Bᵀ D B` of the functions with these gradients.
pub(super) fn add_stiffness(out: &mut [f64], gradients: &[V3], d: &[[f64; 6]; 6], volume: f64) {
    let width = 3 * gradients.len();
    for (b, own) in gradients.iter().enumerate() {
        // The stresses of a unit motion of node `b` along each axis; `D` is
        // symmetric, so its rows serve as columns.
        let rows = d.each_ref().map(|row| gathered(own, row));
        for j in 0..3 {
            let stress = rows.map(|r| volume * r[j]);
            for (a, other) in gradients.iter().enumerate() {
                for (i, force) in gathered(other, &stress).into_iter().enumerate() {
                    out[(3 * a + i) * width + 3 * b + j] += force;
                }
            }
        }
    }
}

/// Adds the strain of a node with the gradient `g` that moves by `u`.
pub(crate) fn add_strain(strain: &mut [f64; 6], g: V3, u: V3) {
    strain[0] += g[0] * u[0];
    strain[1] += g[1] * u[1];
    strain[2] += g[2] * u[2];
    strain[3] += g[2] * u[1] + g[1] * u[2];
    strain[4] += g[2] * u[0] + g[0] * u[2];
    strain[5] += g[1] * u[0] + g[0] * u[1];
}

/// The mass matrix for the density 1: one number per pair of nodes, row by row,
/// the same in all three directions. Its sum is the volume.
pub fn mass(solid: &Solid) -> Option<Vec<f64>> {
    solid.products()
}

/// The strain at each node of an element whose nodes move by `u`, in the same
/// form as [`stiffness`] takes it. `d` as there: the inner modes of a brick
/// follow from it.
pub fn node_strains(solid: &Solid, d: &[[f64; 6]; 6], u: &[V3]) -> Option<Vec<[f64; 6]>> {
    let places = (0..solid.count()).map(|n| node_place(solid.ty, n));
    strains_at(solid, d, u, &places.collect::<Vec<_>>())
}

/// The strain at some `places` in the element, as [`node_strains`].
pub fn strains_at(
    solid: &Solid,
    d: &[[f64; 6]; 6],
    u: &[V3],
    places: &[Local],
) -> Option<Vec<[f64; 6]>> {
    let all = places.iter().copied();
    match solid.ty {
        ElementType::Hex8 => return inner::strains(solid, d, u, all),
        ElementType::Wedge6 | ElementType::Pyramid5 => return mean::strains(solid, u, all),
        _ => {}
    }
    all.map(|p| {
        let at = solid.at(p)?;
        let mut strain = [0.0; 6];
        for (g, u) in at.gradient.iter().zip(u) {
            add_strain(&mut strain, *g, *u);
        }
        Some(strain)
    })
    .collect()
}
