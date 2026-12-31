// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shell element of three or four corners is to the rest: places in it
//! with the strains there as rows over its unknowns.
//!
//! Each corner has a displacement and a rotation vector, both along the global
//! axes. The strains are those of a flat neighbourhood in the axes of the
//! place: the middle surface `e11, e22, g12`, the curvatures `k11, k22, k12`,
//! with `e(z) = e + z k`, and the shear through the thickness `g13, g23`.
//! Theory: docs/design/shells-and-beams.md.

use crate::layers::Stiffness;
use glam::DVec3;

/// Unknowns of the largest element.
pub(crate) const UNKNOWNS: usize = 24;
pub(crate) type Row = [f64; UNKNOWNS];
/// The strains in the order above.
pub(crate) type Strains = [Row; 8];

/// Axes in the surface and its normal.
pub type Frame = [DVec3; 3];

/// A place in an element where strains are taken.
#[derive(Clone, Debug)]
pub(crate) struct Station {
    /// The area it stands for.
    pub weight: f64,
    /// The share of each corner.
    pub shares: [f64; 4],
    pub frame: Frame,
    pub strains: Strains,
    /// The derivatives of the shares along the two axes.
    pub slopes: [[f64; 2]; 4],
}

/// A shell element ready for use.
#[derive(Clone, Debug)]
pub(crate) struct Element {
    pub corners: usize,
    pub stations: Vec<Station>,
    /// Weak ties of the rotation about the normal to that of the surface,
    /// with their stiffness: without them it has none.
    pub ties: Vec<(Row, f64)>,
}

impl Element {
    pub fn unknowns(&self) -> usize {
        6 * self.corners
    }

    /// The stiffness matrix, row after row.
    pub fn stiffness(&self, c: &Stiffness) -> Vec<f64> {
        let n = self.unknowns();
        let mut out = vec![0.0; n * n];
        for s in &self.stations {
            let forces = c.times(&s.strains);
            for (strain, force) in s.strains.iter().zip(&forces) {
                add_product(&mut out, n, strain, force, s.weight);
            }
        }
        for (row, k) in &self.ties {
            add_product(&mut out, n, row, row, *k);
        }
        out
    }

    /// The forces on the corners that even section forces (`n11` to `q23`)
    /// come from.
    pub fn answer(&self, forces: &[f64; 8]) -> Row {
        let mut out = [0.0; UNKNOWNS];
        for s in &self.stations {
            for (row, f) in s.strains.iter().zip(forces) {
                add_row(&mut out, row, s.weight * f);
            }
        }
        out
    }

    /// The mass matrix for `mass` and `inertia` (`rho t³ / 12`) per area. All
    /// rotations have the inertia, that about the normal too.
    pub fn mass(&self, mass: f64, inertia: f64) -> Vec<f64> {
        let n = self.unknowns();
        let mut out = vec![0.0; n * n];
        for s in &self.stations {
            for a in 0..self.corners {
                for b in 0..self.corners {
                    let both = s.weight * s.shares[a] * s.shares[b];
                    for i in 0..3 {
                        out[(6 * a + i) * n + 6 * b + i] += both * mass;
                        out[(6 * a + 3 + i) * n + 6 * b + 3 + i] += both * inertia;
                    }
                }
            }
        }
        out
    }

    /// Adds what a mass whose middle lies off the surface does: `first` is its
    /// first moment per area, `u · (θ × n)`.
    pub fn shifted_mass(&self, first: f64, out: &mut [f64]) {
        let n = self.unknowns();
        if first == 0.0 {
            return;
        }
        for s in &self.stations {
            for axis in DVec3::AXES {
                let (mut moved, mut tilted) = ([0.0; UNKNOWNS], [0.0; UNKNOWNS]);
                for a in 0..self.corners {
                    add_moved(&mut moved, a, axis, s.shares[a]);
                    add_tilt(&mut tilted, a, s.frame[2], axis, s.shares[a]);
                }
                add_product(out, n, &moved, &tilted, s.weight * first);
                add_product(out, n, &tilted, &moved, s.weight * first);
            }
        }
    }

    /// The matrix of the forces in the surface (`n11, n22, n12` at each
    /// station) when the surface tilts.
    pub fn tension(&self, forces: &[[f64; 3]]) -> Vec<f64> {
        let n = self.unknowns();
        let mut out = vec![0.0; n * n];
        for (s, [n11, n22, n12]) in self.stations.iter().zip(forces) {
            for a in 0..self.corners {
                let [a1, a2] = s.slopes[a];
                let pull = [n11 * a1 + n12 * a2, n12 * a1 + n22 * a2];
                for b in 0..self.corners {
                    let [b1, b2] = s.slopes[b];
                    let both = s.weight * (pull[0] * b1 + pull[1] * b2);
                    for i in 0..3 {
                        out[(6 * a + i) * n + 6 * b + i] += both;
                    }
                }
            }
        }
        out
    }
}

/// Adds `weight aᵀ b`.
pub(crate) fn add_product(out: &mut [f64], n: usize, a: &Row, b: &Row, weight: f64) {
    for (row, a) in out.chunks_exact_mut(n).zip(a) {
        let a = weight * a;
        if a != 0.0 {
            row.iter_mut().zip(b).for_each(|(o, b)| *o += a * b);
        }
    }
}

/// `v · u` of corner `a`, times `by`, added to a row.
pub(crate) fn add_moved(row: &mut Row, a: usize, v: DVec3, by: f64) {
    for (i, v) in v.to_array().into_iter().enumerate() {
        row[6 * a + i] += by * v;
    }
}

/// `v · θ` of corner `a`, times `by`.
pub(crate) fn add_turn(row: &mut Row, a: usize, v: DVec3, by: f64) {
    for (i, v) in v.to_array().into_iter().enumerate() {
        row[6 * a + 3 + i] += by * v;
    }
}

/// `v · (θ × n)` of corner `a` with the normal `n` there: how far along `v` a
/// point one above the surface goes, times `by`.
pub(crate) fn add_tilt(row: &mut Row, a: usize, n: DVec3, v: DVec3, by: f64) {
    add_turn(row, a, n.cross(v), by);
}

pub(crate) fn add_row(row: &mut Row, other: &Row, by: f64) {
    row.iter_mut().zip(other).for_each(|(r, o)| *r += by * o);
}

/// The axes at a place with this unit normal: the first one is `along` laid
/// into the surface. Where that stands on the surface, the first global axis
/// that does not takes its place.
pub(crate) fn frame(normal: DVec3, along: DVec3) -> Frame {
    let first = [along, DVec3::X, DVec3::Y]
        .into_iter()
        .map(|v| v.normalize_or_zero())
        .find(|v| *v != DVec3::ZERO && normal.dot(*v).abs() < 0.999)
        .map(|v| (v - normal * normal.dot(v)).normalize())
        .unwrap_or_else(|| normal.any_orthonormal_vector());
    [first, normal.cross(first), normal]
}

/// The bow of the rotation along an edge that the shear in it asks for, and the
/// shear itself. Along the edge the surface bends by a parabola more than its
/// ends say; that part is not an unknown but follows from the balance of the
/// bending moment and the shear force in a strip along the edge.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub ends: [usize; 2],
    pub direction: DVec3,
    /// The rotation at mid-edge beyond the mean of the ends, along the edge.
    pub bow: Row,
    /// The shear along the edge times its length.
    pub shear: Row,
}

impl Edge {
    /// `axes`: those in which `c` is given.
    pub fn new(x: &[DVec3], n: &[DVec3], ends: [usize; 2], axes: &Frame, c: &Stiffness) -> Edge {
        let [i, j] = ends;
        let across = x[j] - x[i];
        let length = across.length();
        let direction = across / length;
        let ratio = c.shear_ratio(direction.dot(axes[0]), direction.dot(axes[1]), length);
        let mut slip = [0.0; UNKNOWNS];
        // The mean of the normals as it is: then a turn as a whole gives
        // nothing at all.
        let normal = 0.5 * (n[i] + n[j]);
        add_moved(&mut slip, j, normal, 1.0);
        add_moved(&mut slip, i, normal, -1.0);
        add_tilt(&mut slip, i, n[i], direction, 0.5 * length);
        add_tilt(&mut slip, j, n[j], direction, 0.5 * length);
        Edge {
            ends,
            direction,
            bow: slip.map(|v| -1.5 / (length * (1.0 + ratio)) * v),
            shear: slip.map(|v| ratio / (1.0 + ratio) * v),
        }
    }
}
