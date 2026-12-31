// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads a state of the build at places of the part, such as the nodes of a
//! mesh, in the axes of the part.

use crate::{Grid, State};
use glam::{DMat3, DVec3};

/// Reads the ways and stresses of one state.
pub struct Reading<'a> {
    grid: &'a Grid,
    state: &'a State,
    axes: DMat3,
}

impl<'a> Reading<'a> {
    pub fn new(grid: &'a Grid, state: &'a State) -> Reading<'a> {
        Reading {
            grid,
            state,
            axes: DMat3::from_cols_array_2d(&grid.axes.map(|a| a.to_array())),
        }
    }

    /// Is the place `p` of the part built already?
    pub fn is_there(&self, p: DVec3) -> bool {
        let height = self.grid.there(p).z / self.grid.frame.cell;
        height <= self.state.layers as f64 + 1e-6
    }

    /// How far `p` has moved, mm.
    pub fn moved(&self, p: DVec3) -> DVec3 {
        let dims = self.grid.frame.dims;
        let q = (self.grid.there(p) - self.grid.frame.origin) / self.grid.frame.cell;
        let most = [dims[0], dims[1], self.state.layers];
        let mut from = [0; 3];
        let mut part = [0.0; 3];
        for a in 0..3 {
            let v = q[a].clamp(0.0, most[a] as f64);
            from[a] = (v as usize).min(most[a].saturating_sub(1));
            part[a] = v - from[a] as f64;
        }
        // A node no cube of the part touches says nothing.
        let mut sum = DVec3::ZERO;
        let mut whole = 0.0;
        for corner in 0..8 {
            let at: [usize; 3] = std::array::from_fn(|a| from[a] + (corner >> a & 1));
            let weight: f64 = (0..3)
                .map(|a| match corner >> a & 1 {
                    0 => 1.0 - part[a],
                    _ => part[a],
                })
                .product();
            if weight > 0.0 && self.has_part(at) {
                let n = at[0] + (dims[0] + 1) * (at[1] + (dims[1] + 1) * at[2]);
                sum += weight * self.state.moved[n];
                whole += weight;
            }
        }
        match whole > 0.0 {
            true => self.axes * (sum / whole),
            false => DVec3::ZERO,
        }
    }

    /// Does a cube of the part touch the node `at`?
    fn has_part(&self, at: [usize; 3]) -> bool {
        self.around(at).any(|e| self.grid.part[e] > 0.0)
    }

    /// The cubes laid down that touch the node `at`.
    fn around(&self, at: [usize; 3]) -> impl Iterator<Item = usize> + '_ {
        let frame = &self.grid.frame;
        let most = [frame.dims[0], frame.dims[1], self.state.layers];
        (0..8).filter_map(move |c| {
            let mut cube = [0; 3];
            for a in 0..3 {
                cube[a] = (at[a] + (c >> a & 1)).checked_sub(1)?;
                if cube[a] >= most[a] {
                    return None;
                }
            }
            Some(frame.index(cube))
        })
    }

    /// The stress at `p`, MPa: `xx, yy, zz, yz, zx, xy` of the part. Read
    /// between the middles of the cubes, each counting by what is in it.
    pub fn stress(&self, p: DVec3) -> [f64; 6] {
        let s = self.mean(p, |e| self.state.stress[e]);
        self.turned(s)
    }

    /// A value of the cubes at `p`, read in the same way.
    pub fn value(&self, p: DVec3, of: &[f32]) -> f64 {
        self.mean(p, |e| [of[e]])[0]
    }

    fn mean<const N: usize>(&self, p: DVec3, of: impl Fn(usize) -> [f32; N]) -> [f64; N] {
        let frame = &self.grid.frame;
        let most = [frame.dims[0], frame.dims[1], self.state.layers];
        let q = frame.local(self.grid.there(p));
        // A place on a thin edge may have only empty cubes beside it.
        for reach in 1..=3i64 {
            let mut sum = [0.0; N];
            let mut whole = 0.0;
            let from = [0, 1, 2].map(|a| q[a].floor() as i64 - (reach - 1));
            let wide = 2 * reach;
            for n in 0..wide * wide * wide {
                let at = [n % wide, n / wide % wide, n / (wide * wide)];
                let mut weight = 1.0;
                let mut cube = [0usize; 3];
                let mut inside = true;
                for a in 0..3 {
                    let c = from[a] + at[a];
                    inside &= c >= 0 && c < most[a] as i64;
                    weight *= (1.0 - (q[a] - c as f64).abs() / reach as f64).max(0.0);
                    cube[a] = c.max(0) as usize;
                }
                if !inside || weight <= 0.0 {
                    continue;
                }
                let e = frame.index(cube);
                let weight = weight * f64::from(self.grid.part[e]);
                for (s, v) in sum.iter_mut().zip(of(e)) {
                    *s += weight * f64::from(v);
                }
                whole += weight;
            }
            if whole > 1e-9 {
                return sum.map(|s| s / whole);
            }
        }
        [0.0; N]
    }

    /// A stress of the printer's axes in those of the part.
    fn turned(&self, s: [f64; 6]) -> [f64; 6] {
        let [xx, yy, zz, yz, zx, xy] = s;
        let own = DMat3::from_cols_array_2d(&[[xx, xy, zx], [xy, yy, yz], [zx, yz, zz]]);
        let t = self.axes * own * self.axes.transpose();
        [
            t.x_axis.x, t.y_axis.y, t.z_axis.z, t.y_axis.z, t.x_axis.z, t.x_axis.y,
        ]
    }
}
