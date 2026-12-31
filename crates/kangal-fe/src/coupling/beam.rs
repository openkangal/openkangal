// SPDX-License-Identifier: AGPL-3.0-or-later
//! A straight beam between two points with six freedoms each (Timoshenko,
//! exact for end loads): the shank of a bolt.
//! Design: `docs/design/mesh-connections.md`.

use super::vec3::{cross, dot, norm, sub, AXES, V3};
use crate::Material;
use std::f64::consts::PI;

/// Cross section of a beam with equal bending stiffness all round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub area: f64,
    /// Second moment of area, the same about every axis.
    pub inertia: f64,
    /// Torsion constant.
    pub torsion: f64,
    /// Share of the area that carries shear.
    pub shear: f64,
}

impl Section {
    /// A full circle. For a thread give the diameter of its stress area.
    pub fn round(diameter: f64) -> Section {
        let inertia = PI * diameter.powi(4) / 64.0;
        Section {
            area: PI * diameter * diameter / 4.0,
            inertia,
            torsion: 2.0 * inertia,
            shear: 0.9,
        }
    }
}

/// Stiffness and axes of one beam. Freedoms: displacement and rotation of
/// the first end, then of the second.
#[derive(Clone, Debug)]
pub(crate) struct Beam {
    /// First row along the beam, from the first end to the second.
    axes: [V3; 3],
    local: [[f64; 12]; 12],
    /// `E A / L`.
    pub axial: f64,
    pub length: f64,
}

/// What the beam pulls and pushes at its ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EndForces {
    /// Forces and moments on the second end in global axes.
    pub force: V3,
    pub moment: V3,
    pub tension: f64,
    pub shear: f64,
    pub torque: f64,
    /// Bending moment at the first and second end.
    pub bending: [f64; 2],
}

impl Beam {
    pub fn new(from: V3, to: V3, section: &Section, material: &Material) -> Option<Beam> {
        let span = sub(to, from);
        let l = norm(span);
        let (e, g) = (material.e, material.e / (2.0 * (1.0 + material.nu)));
        let sizes = [
            l,
            e,
            g,
            section.area,
            section.inertia,
            section.torsion,
            section.shear,
        ];
        if !sizes.iter().all(|x| *x > 0.0 && x.is_finite()) {
            return None;
        }
        let along = span.map(|x| x / l);
        let least = (0..3).min_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs()))?;
        let side = cross(along, AXES[least]);
        let side = side.map(|x| x / norm(side));
        let axes = [along, side, cross(along, side)];
        let (axial, twist) = (e * section.area / l, g * section.torsion / l);
        let ei = e * section.inertia;
        let phi = 12.0 * ei / (g * section.shear * section.area * l * l);
        let b = ei / ((1.0 + phi) * l);
        let mut k = [[0.0; 12]; 12];
        let mut put = |i: usize, j: usize, v: f64| {
            k[i][j] = v;
            k[j][i] = v;
        };
        for (at, v) in [(0, axial), (3, twist)] {
            put(at, at, v);
            put(at + 6, at + 6, v);
            put(at, at + 6, -v);
        }
        // Bending: (deflection, rotation, sign of the slope for it).
        for (w, r, s) in [(1, 5, 1.0), (2, 4, -1.0)] {
            put(w, w, 12.0 * b / (l * l));
            put(w + 6, w + 6, 12.0 * b / (l * l));
            put(w, w + 6, -12.0 * b / (l * l));
            put(w, r, s * 6.0 * b / l);
            put(w, r + 6, s * 6.0 * b / l);
            put(w + 6, r, -s * 6.0 * b / l);
            put(w + 6, r + 6, -s * 6.0 * b / l);
            put(r, r, (4.0 + phi) * b);
            put(r + 6, r + 6, (4.0 + phi) * b);
            put(r, r + 6, (2.0 - phi) * b);
        }
        Some(Beam {
            axes,
            local: k,
            axial,
            length: l,
        })
    }

    /// Stiffness in global axes.
    pub fn stiffness(&self) -> [[f64; 12]; 12] {
        let mut half = [[0.0; 12]; 12];
        for (i, row) in half.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                let block = 3 * (j / 3);
                *x = (0..3)
                    .map(|a| self.local[i][block + a] * self.axes[a][j % 3])
                    .sum();
            }
        }
        let mut out = [[0.0; 12]; 12];
        for (i, row) in out.iter_mut().enumerate() {
            let block = 3 * (i / 3);
            for (j, x) in row.iter_mut().enumerate() {
                *x = (0..3)
                    .map(|a| self.axes[a][i % 3] * half[block + a][j])
                    .sum();
            }
        }
        out
    }

    /// The lengthening per freedom: `a · u` is how much longer it got.
    pub fn stretch(&self) -> [f64; 12] {
        let mut a = [0.0; 12];
        for k in 0..3 {
            a[k] = -self.axes[0][k];
            a[6 + k] = self.axes[0][k];
        }
        a
    }

    /// Along the beam, then two directions across it.
    pub fn axes(&self) -> [V3; 3] {
        self.axes
    }

    /// The stiffness along and about these axes seen from its middle, where
    /// pulling, shearing, twisting and bending do not mix.
    pub fn from_middle(&self) -> [f64; 6] {
        let bends = 0.5 * (self.local[5][5] - self.local[5][11]);
        let across = self.local[1][1];
        [self.axial, across, across, self.local[3][3], bends, bends]
    }

    /// What it carries, from the force and the moment about its middle on its
    /// first end along its axes.
    pub fn carried(&self, on: &[f64; 6]) -> EndForces {
        let half = 0.5 * self.length;
        let bending = |by: f64| (on[4] - by * on[2]).hypot(on[5] + by * on[1]);
        let turned = |v: [f64; 3]| -> V3 {
            [0, 1, 2].map(|k| -(0..3).map(|a| v[a] * self.axes[a][k]).sum::<f64>())
        };
        EndForces {
            force: turned([on[0], on[1], on[2]]),
            moment: turned([on[3], on[4] + half * on[2], on[5] - half * on[1]]),
            tension: on[0],
            shear: on[1].hypot(on[2]),
            torque: on[3],
            bending: [bending(half), bending(-half)],
        }
    }

    /// Forces in the beam for the motion `u` of its ends. `slack` is the
    /// force taken off the tension by its free length (negative for a
    /// bolt made too short, which is a preload).
    pub fn end_forces(&self, u: &[f64; 12], slack: f64) -> EndForces {
        let mut own = [0.0; 12];
        for (i, x) in own.iter_mut().enumerate() {
            let block = 3 * (i / 3);
            let part = [u[block], u[block + 1], u[block + 2]];
            *x = dot(self.axes[i % 3], part);
        }
        let mut q = [0.0; 12];
        for (x, row) in q.iter_mut().zip(&self.local) {
            *x = row.iter().zip(&own).map(|(k, u)| k * u).sum();
        }
        q[0] += slack;
        q[6] -= slack;
        let global = |at: usize| -> V3 {
            [0, 1, 2].map(|k| (0..3).map(|a| q[at + a] * self.axes[a][k]).sum())
        };
        EndForces {
            force: global(6),
            moment: global(9),
            tension: q[6],
            shear: q[7].hypot(q[8]),
            torque: q[9],
            bending: [q[4].hypot(q[5]), q[10].hypot(q[11])],
        }
    }
}
