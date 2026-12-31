// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that hardly change their volume, such as rubber. A parabolic element
//! of such a body takes one change of volume for all of itself. Were every
//! point to keep its own the displacements would still come out right, but the
//! mean stress, which is a large stiffness times a small change of volume,
//! would jump about its value by a multiple of it. Design:
//! `docs/design/simulation-core.md`, "Bodies that keep their volume".

use crate::directions::isotropic_part;
use crate::element::{gradients, stiffness_rule};
use kangal_field::{ElementType, Mesh};

/// The stiffness against a change of volume over that against shear from which
/// on elements share it. A Poisson's ratio of 0.45 has 9.7.
pub(crate) const HARDLY_CHANGES: f64 = 9.6;

/// Elements a linear fit around a node wants to have.
const ENOUGH: usize = 12;

/// Do elements of this type share their change of volume with the elastic
/// constants `d`?
pub(crate) fn is_shared(ty: ElementType, d: &[[f64; 6]; 6]) -> bool {
    ty == ElementType::Tet10 && keeps_volume(d)
}

/// Does a material with the elastic constants `d` hardly change its volume?
pub fn keeps_volume(d: &[[f64; 6]; 6]) -> bool {
    isotropic_part(d).is_some_and(|[bulk, shear]| bulk >= HARDLY_CHANGES * shear)
}

/// The volume mean of the gradients of the shape functions of one element.
#[derive(Clone, Copy)]
pub(crate) struct Shared([[f64; 3]; 10]);

impl Shared {
    /// `None` for an element that shares nothing, or that is degenerate: its
    /// stiffness is refused.
    pub fn of(
        ty: ElementType,
        nodes: &[[f64; 3]],
        conn: &[u32],
        d: &[[f64; 6]; 6],
    ) -> Option<Shared> {
        is_shared(ty, d)
            .then(|| Shared::means(ty, nodes, conn))
            .flatten()
    }

    fn means(ty: ElementType, nodes: &[[f64; 3]], conn: &[u32]) -> Option<Shared> {
        let mut sum = [[0.0; 3]; 10];
        let mut volume = 0.0;
        for (p, w) in stiffness_rule(ty, nodes, conn, false) {
            let (_, g, det) = gradients(ty, nodes, conn, p)?;
            volume += w * det;
            for (sum, g) in sum.iter_mut().zip(&g) {
                (0..3).for_each(|i| sum[i] += w * det * g[i]);
            }
        }
        Some(Shared(sum.map(|g| g.map(|v| v / volume))))
    }

    /// A third of what the gradient `g` of node `a` lacks to the mean one: so
    /// much more along each axis a unit motion of the node strains.
    pub fn lacking(&self, a: usize, g: &[f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (self.0[a][i] - g[i]) / 3.0)
    }

    /// The change of volume under the displacements `u`, three per node.
    pub fn growth(&self, conn: &[u32], u: &[f64]) -> f64 {
        let of = |(&n, g): (&u32, &[f64; 3])| -> f64 {
            (0..3).map(|i| g[i] * u[3 * n as usize + i]).sum()
        };
        conn.iter().zip(&self.0).map(of).sum()
    }
}

/// Gives a strain (or the free strain of an element) the change of volume
/// `growth` and leaves its shape.
pub(crate) fn with_growth(strain: &mut [f64; 6], growth: f64) {
    let lacking = (growth - strain[0] - strain[1] - strain[2]) / 3.0;
    strain[..3].iter_mut().for_each(|e| *e += lacking);
}

/// The mean stress in the middle of an element, from the stresses at its corners.
pub(crate) fn corner_mean(corners: &[[f64; 6]]) -> f64 {
    let sum: f64 = corners.iter().map(|s| s[0] + s[1] + s[2]).sum();
    sum / (3 * corners.len()) as f64
}

/// One value per element as a smooth function at the nodes: at each
/// corner a linear fit over the elements around it, in the middle of an edge
/// the mean of its ends. The values are most exact in the middles of the
/// elements, so a plain mean would be wrong at a surface.
pub(crate) fn fitted(mesh: &Mesh, of_elements: &[f64]) -> Vec<f64> {
    let all: Vec<(ElementType, &[u32])> = mesh.elements().map(|(_, ty, c)| (ty, c)).collect();
    let (nodes, element) = (&mesh.nodes, |e: usize| all[e]);
    let corners = |e: usize| {
        let (ty, c) = element(e);
        &c[..ty.corner_count()]
    };
    let middle = |e: usize| -> [f64; 3] {
        let c = corners(e);
        [0, 1, 2].map(|k| c.iter().map(|&n| nodes[n as usize][k]).sum::<f64>() / c.len() as f64)
    };
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); nodes.len()];
    for e in 0..of_elements.len() {
        for &n in corners(e) {
            around[n as usize].push(e as u32);
        }
    }
    let mut out = vec![0.0; nodes.len()];
    for (n, own) in around.iter().enumerate().filter(|a| !a.1.is_empty()) {
        let mut patch = own.clone();
        if patch.len() < ENOUGH {
            let beside = own.iter().flat_map(|&e| corners(e as usize));
            let mut wide: Vec<u32> = beside.flat_map(|&c| around[c as usize].clone()).collect();
            wide.sort_unstable();
            wide.dedup();
            patch = wide;
        }
        let values = patch
            .iter()
            .map(|&e| (middle(e as usize), of_elements[e as usize]));
        out[n] = fit(nodes[n], values);
    }
    for e in 0..of_elements.len() {
        let (ty, c) = element(e);
        let middles = c[ty.corner_count()..].iter().zip(ty.edges());
        for (&m, &(a, b)) in middles {
            out[m as usize] = 0.5 * (out[c[a] as usize] + out[c[b] as usize]);
        }
    }
    out
}

/// The value at `at` of the linear function nearest to `values`; their mean
/// when they do not make one.
fn fit(at: [f64; 3], values: impl Iterator<Item = ([f64; 3], f64)> + Clone) -> f64 {
    let count = values.clone().count() as f64;
    let mean = values.clone().map(|v| v.1).sum::<f64>() / count;
    let mut centre = [0.0; 3];
    for (x, _) in values.clone() {
        (0..3).for_each(|k| centre[k] += x[k] / count);
    }
    let (mut m, mut r) = ([[0.0; 3]; 3], [0.0; 3]);
    for (x, v) in values {
        let d = [0, 1, 2].map(|k| x[k] - centre[k]);
        for i in 0..3 {
            r[i] += d[i] * (v - mean);
            (0..3).for_each(|j| m[i][j] += d[i] * d[j]);
        }
    }
    let size = (m[0][0] + m[1][1] + m[2][2]) / 3.0;
    let whole = crate::nonlinear::det(&m);
    if !(whole > 1e-4 * size.powi(3)) {
        return mean;
    }
    let inv = crate::nonlinear::inverse(&m, whole);
    let slope = inv.map(|row| row[0] * r[0] + row[1] * r[1] + row[2] * r[2]);
    mean + (0..3).map(|k| slope[k] * (at[k] - centre[k])).sum::<f64>()
}

/// Puts the smooth mean stress in the place of that of `nodal` where all the
/// elements at a node share their change of volume. `own`: the mean stress of
/// each element and whether it shares.
pub(crate) fn smooth_mean(mesh: &Mesh, own: &[(f64, bool)], nodal: &mut [[f64; 6]]) {
    if !own.iter().any(|o| o.1) {
        return;
    }
    let mut all_share = vec![true; mesh.nodes.len()];
    for (e, _) in own.iter().enumerate().filter(|(_, o)| !o.1) {
        for &n in mesh.element(e) {
            all_share[n as usize] = false;
        }
    }
    let means: Vec<f64> = own.iter().map(|o| o.0).collect();
    let smooth = fitted(mesh, &means).into_iter().zip(all_share);
    for (s, (mean, _)) in nodal.iter_mut().zip(smooth).filter(|(_, m)| m.1) {
        with_growth(s, 3.0 * mean);
    }
}

#[cfg(test)]
#[path = "volume_tests.rs"]
mod tests;
