// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shell is made of through its thickness: one material, or layers.
//!
//! A layer has a thickness, a material with a direction and the angle between
//! that and the direction of the element. The shell gets from them the forces
//! and moments of its strains. Shear through the thickness: its course from
//! the balance along each axis when the shell bends, and from its energy one
//! shear stiffness for the whole (5/6 `G t` for an even plate).

use crate::element::{Row, Strains, UNKNOWNS};
use crate::ShellError;
use glam::{DMat3, DVec3};

/// Stiff along 1, across it 2 in the surface and 3 through the thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ply {
    pub e1: f64,
    pub e2: f64,
    pub nu12: f64,
    pub g12: f64,
    pub g13: f64,
    pub g23: f64,
    /// Mass per volume in the units of the model: t/mm³ with mm, N and MPa.
    pub density: f64,
}

impl Ply {
    /// The same in every direction.
    pub fn even(young: f64, poisson: f64, density: f64) -> Ply {
        let g = 0.5 * young / (1.0 + poisson);
        Ply {
            e1: young,
            e2: young,
            nu12: poisson,
            g12: g,
            g13: g,
            g23: g,
            density,
        }
    }

    fn check(&self) -> bool {
        let stiff = [self.e1, self.e2, self.g12, self.g13, self.g23];
        stiff.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.density >= 0.0
            && self.nu12.powi(2) * self.e2 < self.e1
    }

    /// Stress `11, 22, 12` over strain in its own axes, without stress through
    /// the thickness.
    fn flat(&self) -> [[f64; 3]; 3] {
        let by = 1.0 - self.nu12.powi(2) * self.e2 / self.e1;
        let mixed = self.nu12 * self.e2 / by;
        [
            [self.e1 / by, mixed, 0.0],
            [mixed, self.e2 / by, 0.0],
            [0.0, 0.0, self.g12],
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub thickness: f64,
    pub ply: Ply,
    /// From the direction of the element to that of the material, radians,
    /// right-handed about the normal.
    pub angle: f64,
    /// The strain `11, 22, 12` in the axes of the material that heat or
    /// moisture gives it when nothing holds it. It acts through
    /// [`crate::Load::Free`].
    pub free: InPlane,
}

/// The layers of a shell from the bottom to the top (along the normal).
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    pub layers: Vec<Layer>,
    /// How far the middle of the thickness lies above the surface of the
    /// elements.
    pub offset: f64,
}

/// Strain or stress in the axes of a layer: `11, 22, 12`.
pub type InPlane = [f64; 3];

/// Where in a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Bottom,
    Middle,
    Top,
}

impl Layers {
    pub fn even(thickness: f64, ply: Ply) -> Layers {
        Layers {
            layers: vec![Layer {
                thickness,
                ply,
                angle: 0.0,
                free: [0.0; 3],
            }],
            offset: 0.0,
        }
    }

    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(|l| l.thickness).sum()
    }

    /// The heights of the lower sides of the layers and of the top above the
    /// surface of the elements.
    pub fn heights(&self) -> Vec<f64> {
        let mut z = self.offset - 0.5 * self.thickness();
        let mut out = vec![z];
        for l in &self.layers {
            z += l.thickness;
            out.push(z);
        }
        out
    }

    /// Mass per area, its first and its second moment.
    pub fn masses(&self) -> [f64; 3] {
        let z = self.heights();
        let mut out = [0.0; 3];
        for (l, z) in self.layers.iter().zip(z.windows(2)) {
            for (n, o) in out.iter_mut().enumerate() {
                let power = |z: f64| z.powi(n as i32 + 1) / (n + 1) as f64;
                *o += l.ply.density * (power(z[1]) - power(z[0]));
            }
        }
        out
    }

    pub fn check(&self) -> Result<(), ShellError> {
        let good = |l: &Layer| l.thickness > 0.0 && l.thickness.is_finite() && l.ply.check();
        if self.layers.is_empty() || !self.layers.iter().all(good) || !self.offset.is_finite() {
            return Err(ShellError::Material);
        }
        Ok(())
    }

    /// The stiffness in the axes of an element.
    pub fn stiffness(&self) -> Result<Stiffness, ShellError> {
        self.check()?;
        let z = self.heights();
        let mut c = [[0.0; 8]; 8];
        for (l, z) in self.layers.iter().zip(z.windows(2)) {
            let q = turned(&l.ply.flat(), l.angle);
            let moments = [
                z[1] - z[0],
                0.5 * (z[1].powi(2) - z[0].powi(2)),
                (z[1].powi(3) - z[0].powi(3)) / 3.0,
            ];
            for i in 0..3 {
                for j in 0..3 {
                    c[i][j] += q[i][j] * moments[0];
                    c[i][3 + j] += q[i][j] * moments[1];
                    c[3 + i][j] += q[i][j] * moments[1];
                    c[3 + i][3 + j] += q[i][j] * moments[2];
                }
            }
        }
        let shear = Shear::of(self);
        for i in 0..2 {
            for j in 0..2 {
                c[6 + i][6 + j] = shear.stiffness[i][j];
            }
        }
        Ok(Stiffness { c })
    }

    /// The strain at a height in the axes of the element, of its eight strains.
    fn strain(strains: &[f64; 8], z: f64) -> InPlane {
        [0, 1, 2].map(|i| strains[i] + z * strains[3 + i])
    }

    /// The forces and moments per length (`n11` to `m12`) that would hold the
    /// free strains of the layers back: they are taken off those of
    /// [`Stiffness::forces`].
    pub fn free_forces(&self) -> [f64; 8] {
        let mut out = [0.0; 8];
        let z = self.heights();
        for (l, z) in self.layers.iter().zip(z.windows(2)) {
            let stress = back(times(&l.ply.flat(), l.free), l.angle);
            for (i, s) in stress.into_iter().enumerate() {
                out[i] += s * (z[1] - z[0]);
                out[3 + i] += 0.5 * s * (z[1].powi(2) - z[0].powi(2));
            }
        }
        out
    }

    /// Strain and stress in the axes of layer `n` of the eight strains of a
    /// place. The strain is the whole one; `free` times the free strain of the
    /// layer gives no stress.
    pub fn in_layer(
        &self,
        n: usize,
        side: Side,
        strains: &[f64; 8],
        free: f64,
    ) -> (InPlane, InPlane) {
        let z = self.heights();
        let z = match side {
            Side::Bottom => z[n],
            Side::Middle => 0.5 * (z[n] + z[n + 1]),
            Side::Top => z[n + 1],
        };
        self.at_height(n, z, strains, free)
    }

    fn at_height(&self, n: usize, z: f64, strains: &[f64; 8], free: f64) -> (InPlane, InPlane) {
        let layer = &self.layers[n];
        let strain = turned_strain(Layers::strain(strains, z), layer.angle);
        let held = [0, 1, 2].map(|i| strain[i] - free * layer.free[i]);
        (strain, times(&layer.ply.flat(), held))
    }

    /// Stress `11, 22, 12` in the axes of the element at a height that lies in
    /// layer `n`.
    pub(crate) fn stress_at(&self, n: usize, z: f64, strains: &[f64; 8], free: f64) -> InPlane {
        back(self.at_height(n, z, strains, free).1, self.layers[n].angle)
    }

    /// Stress `11, 22, 12` in the axes of the element at a side of layer `n`.
    pub fn stress(&self, n: usize, side: Side, strains: &[f64; 8], free: f64) -> InPlane {
        let own = self.in_layer(n, side, strains, free).1;
        back(own, self.layers[n].angle)
    }

    /// The shear stress `13, 23` in the axes of the element between the layers
    /// and at both faces of the shell (where it is zero), from the bottom up.
    pub fn shear_between(&self, strains: &[f64; 8]) -> Vec<[f64; 2]> {
        let shear = Shear::of(self);
        let force =
            [0, 1].map(|i| shear.stiffness[i][0] * strains[6] + shear.stiffness[i][1] * strains[7]);
        self.heights()
            .into_iter()
            .map(|z| {
                shear
                    .course(z)
                    .map_or([0.0; 2], |f| [f[0] * force[0], f[1] * force[1]])
            })
            .collect()
    }

    /// The shear stress `13, 23` through the thickness in the axes of layer `n`,
    /// at one of its sides. With the stress of [`Layers::in_layer`] it is all a
    /// failure criterion of a layer asks for.
    pub fn shear_in_layer(&self, n: usize, side: Side, strains: &[f64; 8]) -> [f64; 2] {
        let shear = Shear::of(self);
        let z = self.heights();
        let z = match side {
            Side::Bottom => z[n],
            Side::Middle => 0.5 * (z[n] + z[n + 1]),
            Side::Top => z[n + 1],
        };
        let course = shear.in_layer(n, z);
        let [a, b] = [0, 1].map(|i| {
            let k = shear.stiffness[i];
            course[i] * (k[0] * strains[6] + k[1] * strains[7])
        });
        let (s, c) = self.layers[n].angle.sin_cos();
        [c * a + s * b, c * b - s * a]
    }
}

fn times(q: &[[f64; 3]; 3], strain: InPlane) -> InPlane {
    q.map(|row| row.iter().zip(strain).map(|(q, e)| q * e).sum())
}

/// A stress in the axes of a layer turned back into those of the element.
fn back([s1, s2, s12]: InPlane, angle: f64) -> InPlane {
    let (s, c) = angle.sin_cos();
    [
        c * c * s1 + s * s * s2 - 2.0 * s * c * s12,
        s * s * s1 + c * c * s2 + 2.0 * s * c * s12,
        s * c * (s1 - s2) + (c * c - s * s) * s12,
    ]
}

/// `q` of a material turned by `angle`, in the axes it is turned from.
fn turned(q: &[[f64; 3]; 3], angle: f64) -> [[f64; 3]; 3] {
    let (s, c) = angle.sin_cos();
    // Strains in the axes of the layer from those of the element.
    let t = [
        [c * c, s * s, s * c],
        [s * s, c * c, -s * c],
        [-2.0 * s * c, 2.0 * s * c, c * c - s * s],
    ];
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            for k in 0..3 {
                for l in 0..3 {
                    *v += t[k][i] * q[k][l] * t[l][j];
                }
            }
        }
    }
    out
}

fn turned_strain([e1, e2, g]: InPlane, angle: f64) -> InPlane {
    let (s, c) = angle.sin_cos();
    [
        c * c * e1 + s * s * e2 + s * c * g,
        s * s * e1 + c * c * e2 - s * c * g,
        2.0 * s * c * (e2 - e1) + (c * c - s * s) * g,
    ]
}

/// The course of the shear stress through the thickness, for each axis on its
/// own: `f(z) = - ∫ Q (z - z0) dz / D` from the bottom up, for a force of 1.
struct Shear {
    /// Per layer: lower and upper height, `Q`, and `f` at the lower side for
    /// both axes.
    layers: Vec<([f64; 2], [f64; 2], [f64; 2])>,
    neutral: [f64; 2],
    bending: [f64; 2],
    stiffness: [[f64; 2]; 2],
}

impl Shear {
    fn of(own: &Layers) -> Shear {
        let z = own.heights();
        let q: Vec<[f64; 2]> = own
            .layers
            .iter()
            .map(|l| turned(&l.ply.flat(), l.angle))
            .map(|q| [q[0][0], q[1][1]])
            .collect();
        let sum = |axis: usize, power: i32| -> f64 {
            let part = |z: f64| z.powi(power) / f64::from(power);
            q.iter()
                .zip(z.windows(2))
                .map(|(q, z)| q[axis] * (part(z[1]) - part(z[0])))
                .sum()
        };
        let neutral = [0, 1].map(|a| sum(a, 2) / sum(a, 1));
        let bending = [0, 1].map(|a| sum(a, 3) - neutral[a] * sum(a, 2));
        let mut out = Shear {
            layers: Vec::new(),
            neutral,
            bending,
            stiffness: [[0.0; 2]; 2],
        };
        let mut below = [0.0; 2];
        for (q, z) in q.into_iter().zip(z.windows(2)) {
            out.layers.push(([z[0], z[1]], q, below));
            below = out.in_layer(out.layers.len() - 1, z[1]);
        }
        // The energy of two parabolas in each layer.
        let mut soft = [[0.0; 2]; 2];
        let g = 0.6f64.sqrt();
        for (n, l) in own.layers.iter().enumerate() {
            let (s, c) = l.angle.sin_cos();
            let (a, b) = (1.0 / l.ply.g13, 1.0 / l.ply.g23);
            let own = [
                [c * c * a + s * s * b, s * c * (a - b)],
                [s * c * (a - b), s * s * a + c * c * b],
            ];
            for (at, w) in [(-g, 5.0 / 18.0), (0.0, 8.0 / 18.0), (g, 5.0 / 18.0)] {
                let f = out.in_layer(n, 0.5 * (z[n] + z[n + 1]) + 0.5 * at * l.thickness);
                for i in 0..2 {
                    for j in 0..2 {
                        soft[i][j] += w * l.thickness * f[i] * own[i][j] * f[j];
                    }
                }
            }
        }
        let d = soft[0][0] * soft[1][1] - soft[0][1] * soft[1][0];
        out.stiffness = [
            [soft[1][1] / d, -soft[0][1] / d],
            [-soft[1][0] / d, soft[0][0] / d],
        ];
        out
    }

    fn in_layer(&self, n: usize, z: f64) -> [f64; 2] {
        let ([low, _], q, below) = &self.layers[n];
        [0, 1].map(|a| {
            let part = |z: f64| 0.5 * (z - self.neutral[a]).powi(2);
            below[a] - q[a] * (part(z) - part(*low)) / self.bending[a]
        })
    }

    /// At a height inside the shell.
    fn course(&self, z: f64) -> Option<[f64; 2]> {
        let last = self.layers.len() - 1;
        let top = self.layers[last].0[1];
        if z <= self.layers[0].0[0] || z >= top {
            return None;
        }
        let n = self.layers.iter().position(|l| z < l.0[1])?;
        Some(self.in_layer(n, z))
    }
}

/// The forces and moments per length over the eight strains.
#[derive(Clone, Debug, PartialEq)]
pub struct Stiffness {
    c: [[f64; 8]; 8],
}

impl Stiffness {
    pub(crate) fn at(&self, i: usize, j: usize) -> f64 {
        self.c[i][j]
    }

    pub(crate) fn times(&self, strains: &Strains) -> Strains {
        self.c.map(|row| {
            let mut out: Row = [0.0; UNKNOWNS];
            for (c, strain) in row.iter().zip(strains) {
                if *c != 0.0 {
                    out.iter_mut().zip(strain).for_each(|(o, s)| *o += c * s);
                }
            }
            out
        })
    }

    /// `n11, n22, n12, m11, m22, m12, q13, q23`.
    pub fn forces(&self, strains: &[f64; 8]) -> [f64; 8] {
        self.c
            .map(|row| row.iter().zip(strains).map(|(c, s)| c * s).sum())
    }

    /// How soft a strip along `(x, y)` of this length is in shear over how soft
    /// it is in bending: `12 D / (S L²)`.
    pub(crate) fn shear_ratio(&self, x: f64, y: f64, length: f64) -> f64 {
        let strain = [x * x, y * y, 2.0 * x * y];
        // Along the strip: pulled, both, bent. It bends about the height where
        // it is not pulled.
        let along = |r: usize, s: usize| -> f64 {
            (0..9)
                .map(|n| strain[n / 3] * self.c[r + n / 3][s + n % 3] * strain[n % 3])
                .sum()
        };
        let bending = along(3, 3) - along(0, 3).powi(2) / along(0, 0);
        let c = &self.c;
        let shear = x * x * c[6][6] + 2.0 * x * y * c[6][7] + y * y * c[7][7];
        12.0 * bending / ((x * x + y * y) * shear * length * length)
    }

    /// Pulls in the surface over strains there.
    pub(crate) fn surface(&self) -> [[f64; 3]; 3] {
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| self.c[i][j]))
    }

    /// Other pulls, which do not bend, for a cloth.
    pub(crate) fn set_surface(&mut self, c: &[[f64; 3]; 3]) {
        for i in 0..3 {
            for j in 0..3 {
                self.c[i][j] = c[i][j];
                (self.c[i][3 + j], self.c[3 + i][j]) = (0.0, 0.0);
            }
        }
    }

    /// The same in shear across the wall, else pulls and moments over strains and
    /// curvatures as `c` says.
    pub(crate) fn with_bending(&self, c: &[[f64; 6]; 6]) -> Stiffness {
        let mut out = self.clone();
        for (own, row) in out.c.iter_mut().zip(c) {
            own[..6].copy_from_slice(row);
        }
        out
    }

    pub(crate) fn in_plane_shear(&self) -> f64 {
        self.c[2][2]
    }

    /// The weight of the higher part of the triangle in its plane, by which it
    /// bends as a beam: `2 / m - 3 / 2` with the mean `m` of stiffness times
    /// softness along all directions (Felippa 2003, 5.3), at least 0.01. For
    /// even materials it is `(1 - 4 nu²) / 2`.
    pub(crate) fn triangle_weight(&self) -> f64 {
        let a = |i: usize, j: usize| self.c[i][j];
        let stiff = DMat3::from_cols_array_2d(&[0, 1, 2].map(|j| [0, 1, 2].map(|i| a(i, j))));
        let soft = stiff.inverse();
        // The product has waves up to the eighth of a turn: eight places over
        // a half turn give their mean exactly.
        const PLACES: usize = 8;
        let sum: f64 = (0..PLACES)
            .map(|n| {
                let (s, c) = (std::f64::consts::PI * n as f64 / PLACES as f64).sin_cos();
                // Strain and stress along one direction.
                let strain = DVec3::new(c * c, s * s, 2.0 * s * c);
                let stress = DVec3::new(c * c, s * s, s * c);
                strain.dot(stiff * strain) * stress.dot(soft * stress)
            })
            .sum();
        (2.0 * PLACES as f64 / sum - 1.5).max(0.01)
    }
}
