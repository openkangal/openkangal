// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cast or moulded: seen along the way the tool leaves there is no gap under
//! material. A voxel is empty only if all above it are: with `d` for the
//! wanted densities its density is `1 − Π (1 − d³)` over itself and those
//! above. The cube keeps many faint voxels from adding up.

use crate::problem::Direction;
use kangal_voxel::Frame;

/// The voxels of a grid by layers across an axis, the first layer where the
/// direction begins.
pub(crate) struct Columns {
    layers: usize,
    size: [usize; 2],
    first: usize,
    along: isize,
    across: [usize; 2],
}

impl Columns {
    pub fn new(dims: [usize; 3], direction: Direction) -> Columns {
        let step = [1, dims[0], dims[0] * dims[1]];
        let axis = direction.axis;
        let (a, b) = [(1, 2), (0, 2), (0, 1)][axis];
        let last = (dims[axis] - 1) * step[axis];
        Columns {
            layers: dims[axis],
            size: [dims[a], dims[b]],
            first: if direction.up { 0 } else { last },
            along: if direction.up { 1 } else { -1 } * step[axis] as isize,
            across: [step[a], step[b]],
        }
    }

    pub fn layers(&self) -> usize {
        self.layers
    }

    /// The two sides of a layer.
    pub fn size(&self) -> [usize; 2] {
        self.size
    }

    /// The voxels of a layer.
    pub fn across(&self) -> usize {
        self.size[0] * self.size[1]
    }

    /// Voxel `n` of layer `layer`.
    pub fn at(&self, layer: usize, n: usize) -> usize {
        let base = self.first as isize + layer as isize * self.along;
        base as usize + n % self.size[0] * self.across[0] + n / self.size[0] * self.across[1]
    }
}

pub(crate) struct Draw {
    columns: Columns,
    /// Layers from here on are drawn along the direction, those before it
    /// the other way.
    parting: usize,
}

/// `d³` and its slope.
const POWER: i32 = 3;

impl Draw {
    pub fn new(frame: &Frame, pull: Direction, parting: Option<f64>) -> Draw {
        let columns = Columns::new(frame.dims, pull);
        let layers = columns.layers();
        let parting = parting.map_or(0, |at| {
            let up = ((at - frame.origin[pull.axis]) / frame.cell).round();
            let up = up.clamp(0.0, layers as f64) as usize;
            if pull.up {
                up
            } else {
                layers - up
            }
        });
        Draw { columns, parting }
    }

    /// The layers of each half, from the outside to where they part.
    fn halves(&self) -> [Vec<usize>; 2] {
        [
            (self.parting..self.columns.layers()).rev().collect(),
            (0..self.parting).collect(),
        ]
    }

    pub fn drawn(&self, wanted: &[f32]) -> Vec<f32> {
        let mut out = wanted.to_vec();
        for half in self.halves() {
            let mut open = vec![1f64; self.columns.across()];
            for l in half {
                for (n, open) in open.iter_mut().enumerate() {
                    let e = self.columns.at(l, n);
                    *open *= 1.0 - f64::from(wanted[e]).powi(POWER);
                    out[e] = (1.0 - *open) as f32;
                }
            }
        }
        out
    }

    pub fn back(&self, wanted: &[f32], slope: Vec<f32>) -> Vec<f32> {
        let mut out = slope.clone();
        for half in self.halves() {
            for n in 0..self.columns.across() {
                // What is open above each layer.
                let mut open = Vec::with_capacity(half.len());
                let mut above = 1.0;
                for &l in &half {
                    open.push(above);
                    above *= 1.0 - f64::from(wanted[self.columns.at(l, n)]).powi(POWER);
                }
                // The derivative by what is open under a layer.
                let mut under = 0.0;
                for (&l, above) in half.iter().zip(&open).rev() {
                    let e = self.columns.at(l, n);
                    let d = f64::from(wanted[e]);
                    under -= f64::from(slope[e]);
                    let by_own = -f64::from(POWER) * d.powi(POWER - 1) * above;
                    out[e] = (under * by_own) as f32;
                    under *= 1.0 - d.powi(POWER);
                }
            }
        }
        out
    }
}
