// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a body that repeats in all directions, as if it were
//! one even material.
//!
//! Each of six unit strains is laid over one cell of the pattern; the
//! displacements that settle it again repeat from cell to cell, and the mean
//! stress they leave is a column of the stiffness (Guedes and Kikuchi 1990;
//! Hassani and Hinton 1998, "A review of homogenization and topology
//! optimization").

use super::cubes::Cubes;
use super::grid::Lattice;
use super::stiffness::{cube_stiffness, strain_forces, Matrix24, Matrix6};
use super::ElasticError;

/// A repeating body seen as one material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Even {
    /// In the order `xx, yy, zz, yz, zx, xy`, in the units of the material.
    pub stiffness: Matrix6,
    /// The filled part of the cell.
    pub density: f64,
}

/// The unbalanced part of a load that is left.
const RESIDUAL: f64 = 1e-6;
const ITERATIONS: usize = 6000;

/// The stiffness of a pattern whose cell has `dims` voxels with the filled
/// parts `share`, of `material`.
pub fn repeated(
    dims: [usize; 3],
    share: &[f32],
    material: &Matrix6,
    stopped: &dyn Fn() -> bool,
) -> Result<Even, ElasticError> {
    repeated_mix(dims, &[share.to_vec()], &[*material], stopped)
}

/// The same for a cell of several materials: for each of them the part of
/// every voxel it fills. The density is the part of the first one.
pub fn repeated_mix(
    dims: [usize; 3],
    shares: &[Vec<f32>],
    materials: &[Matrix6],
    stopped: &dyn Fn() -> bool,
) -> Result<Even, ElasticError> {
    let lattice = Lattice { cubes: dims };
    assert!(shares.len() == materials.len() && !shares.is_empty());
    for share in shares {
        assert_eq!(share.len(), lattice.cube_count(), "a share for every voxel");
    }
    if !materials.iter().flatten().flatten().all(|v| v.is_finite()) {
        return Err(ElasticError::Material);
    }
    let cubes: Vec<Matrix24> = materials.iter().map(cube_stiffness).collect();
    let own = Pattern::new(lattice, shares, &cubes);
    let count = lattice.cube_count() as f64;
    let part = |share: &Vec<f32>| share.iter().map(|s| f64::from(*s)).sum::<f64>() / count;
    let density = part(&shares[0]);
    let mut stiffness = [[0.0; 6]; 6];
    let mut forces = vec![vec![0.0; lattice.size()]; 6];
    for (share, material) in shares.iter().zip(materials) {
        let part = part(share);
        for (row, other) in stiffness.iter_mut().zip(material) {
            row.iter_mut().zip(other).for_each(|(v, o)| *v += part * o);
        }
        for (all, own_force) in forces.iter_mut().zip(strain_forces(material)) {
            own.add_forces(share, &own_force, all);
        }
    }
    forces.iter_mut().for_each(|f| own.join(f));
    for (s, force) in forces.iter().enumerate() {
        let settled = own.settle(force, stopped)?;
        for (row, other) in stiffness.iter_mut().zip(&forces) {
            row[s] -= own.dot(other, &settled) / count;
        }
    }
    // Only what is left of the iteration makes the two sides differ.
    let one = stiffness;
    for (s, row) in stiffness.iter_mut().enumerate() {
        for (t, v) in row.iter_mut().enumerate() {
            *v = 0.5 * (one[s][t] + one[t][s]);
        }
    }
    Ok(Even { stiffness, density })
}

/// Displacements are kept for the nodes on both ends of the cell, with the
/// same values.
struct Pattern<'a> {
    lattice: Lattice,
    cubes: Cubes<'a, f64>,
    inverse: Vec<f64>,
}

impl<'a> Pattern<'a> {
    fn new(lattice: Lattice, share: &'a [Vec<f32>], stiffness: &[Matrix24]) -> Pattern<'a> {
        let cubes = Cubes::new(lattice, stiffness, share);
        let mut diagonal = cubes.diagonal(stiffness);
        let mut own = Pattern {
            lattice,
            cubes,
            inverse: Vec::new(),
        };
        own.join(&mut diagonal);
        own.inverse = diagonal
            .into_iter()
            .map(|d| if d > 0.0 { 1.0 / d } else { 0.0 })
            .collect();
        own
    }

    /// The displacements that lie at the end of an axis, with their twins at
    /// its beginning.
    fn twins(&self, axis: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let nodes = self.lattice.nodes();
        let (a, b) = [(1, 2), (0, 2), (0, 1)][axis];
        (0..nodes[a] * nodes[b]).flat_map(move |n| {
            let mut at = [0; 3];
            (at[a], at[b]) = (n % nodes[a], n / nodes[a]);
            let mut end = at;
            end[axis] = nodes[axis] - 1;
            (0..3).map(move |c| (self.lattice.place(end, c), self.lattice.place(at, c)))
        })
    }

    /// Adds the forces on twins and gives both the sum.
    fn join(&self, y: &mut [f64]) {
        for axis in 0..3 {
            for (end, begin) in self.twins(axis) {
                y[begin] += y[end];
            }
        }
        for axis in 0..3 {
            for (end, begin) in self.twins(axis) {
                y[end] = y[begin];
            }
        }
    }

    /// Adds the forces a unit strain leaves on the nodes; `own`: those of a
    /// full cube.
    fn add_forces(&self, share: &[f32], own: &[f64; 24], out: &mut [f64]) {
        let [nx, ny, _] = self.lattice.cubes;
        for (e, s) in share.iter().enumerate().filter(|(_, s)| **s != 0.0) {
            let at = [e % nx, e / nx % ny, e / (nx * ny)];
            for (r, f) in own.iter().enumerate() {
                out[self.lattice.place(Lattice::corner(at, r / 3), r % 3)] += f64::from(*s) * f;
            }
        }
    }

    /// Each pair of twins counts once.
    fn dot(&self, a: &[f64], b: &[f64]) -> f64 {
        let nodes = self.lattice.nodes();
        let mut sum = 0.0;
        for k in 0..nodes[2] - 1 {
            for c in 0..3 {
                for j in 0..nodes[1] - 1 {
                    let row = self.lattice.row(j, k, c);
                    let own = row..row + nodes[0] - 1;
                    sum += a[own.clone()]
                        .iter()
                        .zip(&b[own])
                        .map(|(a, b)| a * b)
                        .sum::<f64>();
                }
            }
        }
        sum
    }

    /// Conjugate gradients with the diagonal. The stiffness lets the whole
    /// cell shift; the loads do not push it, so nothing starts to.
    fn settle(&self, load: &[f64], stopped: &dyn Fn() -> bool) -> Result<Vec<f64>, ElasticError> {
        let n = load.len();
        let mut x = vec![0.0; n];
        let whole = self.dot(load, load).sqrt();
        let mut r = load.to_vec();
        let precondition =
            |r: &[f64]| -> Vec<f64> { r.iter().zip(&self.inverse).map(|(r, d)| r * d).collect() };
        let mut z = precondition(&r);
        let mut p = z.clone();
        let mut rz = self.dot(&r, &z);
        let mut y = vec![0.0; n];
        // A full cell leaves nothing but rounding.
        let least = 1e-12 * self.inverse.iter().fold(0.0f64, |m, d| m.max(*d)).recip();
        let mut left = whole;
        for _ in 0..ITERATIONS {
            if left <= RESIDUAL * whole || left <= least {
                return Ok(x);
            }
            if stopped() {
                return Err(ElasticError::Stopped);
            }
            self.cubes.apply(&p, &mut y);
            self.join(&mut y);
            let way = rz / self.dot(&p, &y);
            if !way.is_finite() {
                return Err(ElasticError::NoConvergence(left / whole));
            }
            for i in 0..n {
                x[i] += way * p[i];
                r[i] -= way * y[i];
            }
            z = precondition(&r);
            let next = self.dot(&r, &z);
            let keep = next / rz;
            rz = next;
            for (p, z) in p.iter_mut().zip(&z) {
                *p = z + keep * *p;
            }
            left = self.dot(&r, &r).sqrt();
        }
        Err(ElasticError::NoConvergence(left / whole))
    }
}

impl Even {
    /// The nearest stiffness that is the same along x, y and z: `c11`, `c12`
    /// and `c44`.
    pub fn cubic(&self) -> [f64; 3] {
        let c = &self.stiffness;
        [
            (c[0][0] + c[1][1] + c[2][2]) / 3.0,
            (c[0][1] + c[1][2] + c[2][0]) / 3.0,
            (c[3][3] + c[4][4] + c[5][5]) / 3.0,
        ]
    }

    /// Young's modulus along an axis of the cell, of the cubic stiffness.
    pub fn young(&self) -> f64 {
        let [a, b, _] = self.cubic();
        (a - b) * (a + 2.0 * b) / (a + b)
    }

    /// How much stiffer the diagonals of the cell are than its axes
    /// (Zener's ratio): 1 when it is the same in all directions.
    pub fn zener(&self) -> f64 {
        let [a, b, s] = self.cubic();
        2.0 * s / (a - b)
    }
}

#[cfg(test)]
#[path = "periodic_tests.rs"]
mod tests;
