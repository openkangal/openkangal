// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a repeating cell on cubes passes heat (or current): the mean flow for a
//! mean slope of 1 along each side, with temperatures that repeat but for
//! that slope (docs/design/even-cell.md, "Heat and growth").

use kangal_topology::elastic::ElasticError;

/// The flow that is left unbalanced.
const RESIDUAL: f64 = 1e-8;
const ITERATIONS: usize = 6000;

/// What the corners `a` and `b` of a cube of side 1 pass to each other, for a
/// conductivity of 1; bit x, y, z of a corner is its end along the axis.
fn between(a: usize, b: usize) -> f64 {
    let along = |axis: usize| if (a ^ b) >> axis & 1 == 0 { 1.0 } else { -1.0 };
    let beside = |axis: usize| {
        if (a ^ b) >> axis & 1 == 0 {
            1.0 / 3.0
        } else {
            1.0 / 6.0
        }
    };
    along(0) * beside(1) * beside(2)
        + beside(0) * along(1) * beside(2)
        + beside(0) * beside(1) * along(2)
}

struct Cell<'a> {
    dims: [usize; 3],
    own: &'a [f64],
    passes: [[f64; 8]; 8],
}

impl Cell<'_> {
    fn at(&self, e: usize) -> [usize; 3] {
        let [nx, ny, _] = self.dims;
        [e % nx, e / nx % ny, e / (nx * ny)]
    }

    /// The corners of cube `e`; those at the end are those at the beginning.
    fn corners(&self, e: usize) -> [usize; 8] {
        let ([nx, ny, nz], at) = (self.dims, self.at(e));
        std::array::from_fn(|a| {
            let x = (at[0] + (a & 1)) % nx;
            let y = (at[1] + (a >> 1 & 1)) % ny;
            let z = (at[2] + (a >> 2)) % nz;
            x + nx * (y + ny * z)
        })
    }

    fn apply(&self, t: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        for (e, k) in self.own.iter().enumerate().filter(|(_, k)| **k != 0.0) {
            let nodes = self.corners(e);
            let own = nodes.map(|n| t[n]);
            for (n, row) in nodes.into_iter().zip(&self.passes) {
                let sum: f64 = row.iter().zip(&own).map(|(p, t)| p * t).sum();
                out[n] += k * sum;
            }
        }
    }

    /// The flow into the nodes that a slope of 1 along `axis` leaves.
    fn load(&self, axis: usize) -> Vec<f64> {
        let mut out = vec![0.0; self.own.len()];
        for (e, k) in self.own.iter().enumerate() {
            for (a, n) in self.corners(e).into_iter().enumerate() {
                // The quarter of a side each corner stands for.
                out[n] += if a >> axis & 1 == 1 {
                    0.25 * k
                } else {
                    -0.25 * k
                };
            }
        }
        out
    }

    fn settle(
        &self,
        load: &[f64],
        inverse: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, ElasticError> {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut x = vec![0.0; load.len()];
        let mut r = load.to_vec();
        let whole = dot(load, load).sqrt();
        // An even cell leaves nothing but rounding.
        let least = 1e-13 * self.own.iter().fold(0.0f64, |m, k| m.max(*k));
        let least = least * (load.len() as f64).sqrt();
        let mut z: Vec<f64> = r.iter().zip(inverse).map(|(r, d)| r * d).collect();
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        let mut y = vec![0.0; load.len()];
        let mut left = whole;
        for n in 0..ITERATIONS {
            if left <= RESIDUAL * whole || left <= least {
                return Ok(x);
            }
            if n % 8 == 0 && stopped() {
                return Err(ElasticError::Stopped);
            }
            self.apply(&p, &mut y);
            let way = rz / dot(&p, &y);
            if !way.is_finite() {
                break;
            }
            for i in 0..x.len() {
                x[i] += way * p[i];
                r[i] -= way * y[i];
                z[i] = r[i] * inverse[i];
            }
            let next = dot(&r, &z);
            let keep = next / rz;
            rz = next;
            p.iter_mut().zip(&z).for_each(|(p, z)| *p = z + keep * *p);
            left = dot(&r, &r).sqrt();
        }
        Err(ElasticError::NoConvergence(left / whole))
    }
}

/// The conductivity along x, y and z of a repeating cell of `dims` cubes, each
/// with its `own`, in the unit of these.
pub fn conducts(
    dims: [usize; 3],
    own: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<[f64; 3], ElasticError> {
    assert_eq!(
        own.len(),
        dims.iter().product::<usize>(),
        "one for every cube"
    );
    if !own.iter().all(|k| *k >= 0.0 && k.is_finite()) {
        return Err(ElasticError::Material);
    }
    let cell = Cell {
        dims,
        own,
        passes: std::array::from_fn(|a| std::array::from_fn(|b| between(a, b))),
    };
    let mut diagonal = vec![0.0; own.len()];
    for (e, k) in own.iter().enumerate() {
        for n in cell.corners(e) {
            diagonal[n] += k * cell.passes[0][0];
        }
    }
    let inverse: Vec<f64> = diagonal
        .iter()
        .map(|d| if *d > 0.0 { 1.0 / d } else { 0.0 })
        .collect();
    let mean = own.iter().sum::<f64>() / own.len() as f64;
    let mut out = [0.0; 3];
    for (axis, k) in out.iter_mut().enumerate() {
        let load = cell.load(axis);
        let settled = cell.settle(&load, &inverse, stopped)?;
        let less: f64 = load.iter().zip(&settled).map(|(f, t)| f * t).sum();
        *k = mean - less / own.len() as f64;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never() -> bool {
        false
    }

    #[test]
    fn layers_pass_heat_beside_and_after_each_other() {
        // Three of eight layers across z.
        let own: Vec<f64> = (0..3 * 4 * 8)
            .map(|e| if e / 12 < 3 { 1.0 } else { 0.25 })
            .collect();
        let [x, y, z] = conducts([3, 4, 8], &own, &never).unwrap();
        let beside = (3.0 + 5.0 * 0.25) / 8.0;
        let after = 8.0 / (3.0 + 5.0 / 0.25);
        assert!((x - beside).abs() < 1e-9 && (y - beside).abs() < 1e-9);
        assert!((z - after).abs() < 1e-7, "{z} for {after}");
    }

    /// A square rod of half the side in a cell: between the bounds, and the
    /// same across it both ways; along it by the shares.
    #[test]
    fn a_rod_passes_more_along_it() {
        let n = 16;
        let is_rod = |v: usize| (4..12).contains(&v);
        let own: Vec<f64> = (0..n * n * 2)
            .map(|e| match is_rod(e % n) && is_rod(e / n % n) {
                true => 1.0,
                false => 0.0,
            })
            .map(|solid| 0.1 + 0.9 * solid)
            .collect();
        let [x, y, z] = conducts([n, n, 2], &own, &never).unwrap();
        assert!((x - y).abs() < 1e-7);
        assert!((z - 0.325).abs() < 1e-9);
        // Between the bounds of Hashin and Shtrikman in the plane, the rod
        // being the better one: near the lower.
        let low = 0.1 + 0.25 / (1.0 / 0.9 + 0.75 / 0.2);
        assert!(x > low && x < 0.2, "{x} above {low}");
    }
}
