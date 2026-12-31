// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of the cells of a lattice over their density.

use crate::fill::{filled, FillError};
use glam::DVec3;
use kangal_implicit::{BuildError, Tape};
use kangal_topology::elastic::stiffness::{cubic, isotropic};
use kangal_topology::elastic::{repeated, ElasticError, Matrix6};
use kangal_voxel::{Dense, Frame};
use std::fmt;

/// Three materials whose shares are `c11`, `c12` and `c44` of a cubic one:
/// what [`shares`] gives, for `kangal_topology::elastic::Solver`.
pub fn cubic_bases() -> [Matrix6; 3] {
    [
        cubic(1.0, 0.0, 0.0),
        cubic(0.0, 1.0, 0.0),
        cubic(0.0, 0.0, 1.0),
    ]
}

/// The measured stiffness of one kind of cell.
#[derive(Clone, Debug, PartialEq)]
pub struct CellLaw {
    /// By rising size.
    pub rows: Vec<LawRow>,
}

/// One size of the walls or struts, as a part of the cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LawRow {
    pub size: f64,
    pub density: f64,
    /// `c11`, `c12` and `c44`, MPa.
    pub stiffness: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum LawError {
    /// Fewer than two sizes, or not rising.
    Sizes,
    Build(BuildError),
    Fill(FillError),
    Elastic(ElasticError),
}

impl fmt::Display for LawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LawError::Sizes => write!(f, "two or more rising sizes are needed"),
            LawError::Build(e) => e.fmt(f),
            LawError::Fill(e) => e.fmt(f),
            LawError::Elastic(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for LawError {}

impl CellLaw {
    /// Measures a pattern. `cell` gives the expression of a cell of side 1
    /// around the origin with walls or struts of the given size; `voxels`
    /// is the number along its side (32 is good for walls over a tenth).
    pub fn measure(
        cell: impl Fn(f64) -> Result<Tape, BuildError>,
        sizes: &[f64],
        young: f64,
        poisson: f64,
        voxels: usize,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<CellLaw, LawError> {
        if sizes.len() < 2 || !sizes.windows(2).all(|s| s[0] < s[1]) || voxels < 4 {
            return Err(LawError::Sizes);
        }
        let frame = Frame {
            origin: DVec3::splat(-0.5),
            cell: 1.0 / voxels as f64,
            dims: [voxels; 3],
        };
        let material = isotropic(young, poisson);
        let rows = sizes
            .iter()
            .map(|&size| {
                let tape = cell(size).map_err(LawError::Build)?;
                let part = filled(&tape, frame, stopped).map_err(LawError::Fill)?;
                let even = repeated(frame.dims, part.values(), &material, stopped)
                    .map_err(LawError::Elastic)?;
                Ok(LawRow {
                    size,
                    density: even.density,
                    stiffness: even.cubic(),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(CellLaw { rows })
    }

    /// Density and stiffness for a size, straight between the measured ones
    /// and held at the ends.
    pub fn at(&self, size: f64) -> LawRow {
        let last = self.rows.len() - 1;
        let size = size.clamp(self.rows[0].size, self.rows[last].size);
        let above = self
            .rows
            .iter()
            .position(|r| r.size >= size)
            .unwrap_or(last)
            .max(1);
        let (a, b) = (&self.rows[above - 1], &self.rows[above]);
        let t = (size - a.size) / (b.size - a.size);
        let mix = |a: f64, b: f64| a + t * (b - a);
        LawRow {
            size,
            density: mix(a.density, b.density),
            stiffness: [0, 1, 2].map(|n| mix(a.stiffness[n], b.stiffness[n])),
        }
    }
}

/// The shares of [`cubic_bases`] for a sized body, and its mass as solid voxels.
/// `inside`: how much of each voxel the body fills; `size`: the walls or
/// struts as a part of the cell; `solid`: how much of what is filled is
/// solid (skins, sleeves), of the isotropic `material`.
pub fn shares(
    law: &CellLaw,
    inside: &Dense<f32>,
    size: impl Fn(usize) -> f64,
    solid: impl Fn(usize) -> f64,
    material: &Matrix6,
) -> ([Vec<f32>; 3], f64) {
    let own = [material[0][0], material[0][1], material[3][3]];
    let mut out = [(); 3].map(|_| Vec::with_capacity(inside.values().len()));
    let mut mass = 0.0;
    for (e, f) in inside.values().iter().enumerate() {
        let f = f64::from(*f);
        let row = law.at(size(e));
        let full = solid(e).clamp(0.0, 1.0);
        for n in 0..3 {
            out[n].push((f * (full * own[n] + (1.0 - full) * row.stiffness[n])) as f32);
        }
        mass += f * (full + (1.0 - full) * row.density);
    }
    (out, mass)
}
