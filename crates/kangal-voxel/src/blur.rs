// SPDX-License-Identifier: AGPL-3.0-or-later
//! Averages over a neighbourhood: sums weighted by a cone,
//! `max(0, radius − distance)`.

use crate::threads;

/// A cone of weights around a cube, in cubes.
#[derive(Clone, Debug)]
pub struct Cone {
    dims: [usize; 3],
    /// Steps to the neighbours in y and z with the weights along x, which
    /// are the same on both sides: `weights[|dx|]`.
    rows: Vec<([isize; 2], Vec<f32>)>,
}

impl Cone {
    /// Weights up to `radius` cubes (1 or less: the cube alone).
    pub fn new(dims: [usize; 3], radius: f64) -> Cone {
        let reach = radius.max(0.0).ceil() as isize;
        let mut rows = Vec::new();
        for dz in -reach..=reach {
            for dy in -reach..=reach {
                let weights: Vec<f32> = (0..=reach)
                    .map(|dx| radius - ((dx * dx + dy * dy + dz * dz) as f64).sqrt())
                    .take_while(|w| *w > 0.0)
                    .map(|w| w as f32)
                    .collect();
                if !weights.is_empty() {
                    rows.push(([dy, dz], weights));
                }
            }
        }
        if rows.is_empty() {
            rows.push(([0, 0], vec![1.0]));
        }
        Cone { dims, rows }
    }

    /// For every cube the weighted sum of `values` around it; what lies
    /// outside the grid counts nothing. The map is symmetric.
    pub fn sum(&self, values: &[f32]) -> Vec<f32> {
        let [nx, ny, nz] = self.dims;
        assert_eq!(values.len(), nx * ny * nz);
        let mut out = vec![0f32; values.len()];
        threads::pieces(&mut out, nx, |row, out| {
            let (j, k) = (row % ny, row / ny);
            for ([dy, dz], weights) in &self.rows {
                let (y, z) = (j as isize + dy, k as isize + dz);
                if y < 0 || z < 0 || y >= ny as isize || z >= nz as isize {
                    continue;
                }
                let at = nx * (y as usize + ny * z as usize);
                add_row(out, &values[at..at + nx], weights);
            }
        });
        out
    }
}

/// Adds the weighted sums along one row.
fn add_row(out: &mut [f32], from: &[f32], weights: &[f32]) {
    let n = out.len();
    let add = |out: &mut [f32], from: &[f32], w: f32| {
        for (o, v) in out.iter_mut().zip(from) {
            *o += w * v;
        }
    };
    add(out, from, weights[0]);
    for (d, &w) in weights.iter().enumerate().skip(1) {
        if d >= n {
            break;
        }
        add(&mut out[..n - d], &from[d..], w);
        add(&mut out[d..], &from[..n - d], w);
    }
}
