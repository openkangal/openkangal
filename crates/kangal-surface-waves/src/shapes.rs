// SPDX-License-Identifier: AGPL-3.0-or-later
//! The currents a body has by itself: `X I = λ R I` with `Z = R + jX`, each with a
//! field far away that no other one shares (R. F. Harrington, J. R. Mautz, IEEE
//! Trans. Antennas Propag. 19 (1971) 622). `R` has few values that count: the
//! small matrix `B' Z⁻¹ B` with `R = B B'` holds them all.

use crate::equation::matrix;
use crate::{Case, SkinError};
use faer::{c64, Mat, Side};
use kangal_field::vec3::{dot, sub, V3};
use kangal_linsolve::DenseLu;

/// The values of `R` below this part of the largest are errors of the sums.
const COUNTS: f64 = 1e-5;
/// The values of a full matrix of more unknowns take too long.
pub const MOST_FOR_SHAPES: usize = 4000;

#[derive(Clone, Debug, PartialEq)]
pub struct OwnShape {
    /// 0: it takes part by itself; above it stores magnetic energy, below electric.
    pub value: f64,
    /// The current on each triangle at its middle, largest one 1.
    pub density: Vec<V3>,
}

impl OwnShape {
    /// How strongly it takes part, 1 at its resonance.
    pub fn share(&self) -> f64 {
        1.0 / self.value.hypot(1.0)
    }
}

fn values(m: &Mat<f64>) -> Result<(Vec<f64>, Mat<f64>), SkinError> {
    let failed = |_| SkinError::Solve("the values of the matrix were not found".into());
    let eigen = m.self_adjoint_eigen(Side::Lower).map_err(failed)?;
    let n = m.nrows();
    let of = (0..n).map(|e| eigen.S()[e]).collect();
    Ok((of, Mat::from_fn(n, n, |i, j| eigen.U()[(i, j)])))
}

/// The first `most` shapes of the skin, those that take part the most first.
pub fn own_shapes(
    case: &Case,
    most: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<OwnShape>, SkinError> {
    let n = case.skin.edges;
    if n > MOST_FOR_SHAPES {
        return Err(SkinError::BadValue(format!(
            "own shapes of a skin with more than {MOST_FOR_SHAPES} edges (there are {n})"
        )));
    }
    let mut z = matrix(
        &Case {
            electric: 1.0,
            ..*case
        },
        stopped,
    )?;
    for i in 0..n {
        for j in 0..i {
            let mean = (z[i + j * n] + z[j + i * n]) * 0.5;
            (z[i + j * n], z[j + i * n]) = (mean, mean);
        }
    }
    let (of, ways) = values(&Mat::from_fn(n, n, |i, j| z[i + j * n].re))?;
    let largest = of.iter().fold(0.0, |a: f64, b| a.max(*b));
    let kept: Vec<usize> = (0..n).filter(|e| of[*e] > COUNTS * largest).collect();
    if stopped() {
        return Err(SkinError::Stopped);
    }
    if kept.is_empty() {
        return Err(SkinError::Solve("the skin sends nothing".into()));
    }
    let count = kept.len();
    let b = Mat::from_fn(n, count, |i, j| ways[(i, kept[j])] * of[kept[j]].sqrt());
    let factored = DenseLu::factor(z, n, stopped)?;
    let mut x: Vec<c64> = (0..count)
        .flat_map(|j| (0..n).map(move |i| (i, j)))
        .map(|(i, j)| c64::new(b[(i, j)], 0.0))
        .collect();
    factored.solve(&mut x)?;
    let entry = |i: usize, j: usize| -> c64 { (0..n).map(|r| x[r + j * n] * b[(r, i)]).sum() };
    let m: Vec<c64> = (0..count * count)
        .map(|at| entry(at % count, at / count))
        .collect();
    let even = |i: usize, j: usize| (m[i + j * count] + m[j + i * count]) * 0.5;
    // Its real and imaginary part have the same directions; a mean of both has too,
    // and equal values of the one are told apart by the other.
    let mixed = Mat::from_fn(count, count, |i, j| {
        0.6 * even(i, j).re + 0.8 * even(i, j).im
    });
    let (_, turns) = values(&mixed)?;
    let mut out: Vec<(f64, usize)> = (0..count)
        .map(|e| {
            let mu: c64 = (0..count * count)
                .map(|at| (at % count, at / count))
                .map(|(i, j)| even(i, j) * (turns[(i, e)] * turns[(j, e)]))
                .sum();
            let value = (c64::new(1.0, 0.0) / mu - 1.0) * c64::new(0.0, -1.0);
            (value.re, e)
        })
        .filter(|v| v.0.is_finite())
        .collect();
    out.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
    out.truncate(most);
    let shape = |(value, e): (f64, usize)| {
        let across = |r: usize| -> c64 { (0..count).map(|j| x[r + j * n] * turns[(j, e)]).sum() };
        let across: Vec<c64> = (0..n).map(across).collect();
        // All of one phase: turned to where the squares add up.
        let phase = across.iter().map(|v| v * v).sum::<c64>().arg() * 0.5;
        let back = c64::from_polar(1.0, -phase);
        let flows: Vec<f64> = across.iter().map(|v| (v * back).re).collect();
        let at = |t: &crate::Triangle| {
            let mut sum = [0.0; 3];
            for (side, corner) in t.sides.iter().zip(t.corners) {
                if let Some(side) = side {
                    let by = flows[side.edge] * side.times / (2.0 * t.area);
                    kangal_field::vec3::add(&mut sum, by, sub(t.centre, corner));
                }
            }
            sum
        };
        let mut density: Vec<V3> = case.skin.triangles.iter().map(at).collect();
        let sizes = density.iter().map(|v| dot(*v, *v).sqrt());
        let top = sizes.fold(0.0, kangal_field::larger);
        for v in &mut density {
            *v = v.map(|c| c / top);
        }
        OwnShape { value, density }
    };
    Ok(out.into_iter().map(shape).collect())
}
