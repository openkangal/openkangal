// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure that stays square to the walls: its forces, and what they gain
//! while the walls lean (docs/design/loaded-states.md, "Pressure that turns
//! with its face").

use crate::matrices::{of_shell, unknowns_of};
use crate::model::{Load, Model, Place, ShellError};
use crate::system::{Assembly, Unknowns};
use glam::{DMat3, DVec3};
use kangal_fe::loaded::turned_side;
use kangal_linsolve::Csr;

/// A pressure on a side of an element of a solid beside the walls, whose
/// forces are among the loads already; positive into the material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidPressure {
    pub body: usize,
    pub side: (u32, u8),
    pub pressure: f64,
}

/// `[v]x`.
fn skew(v: DVec3) -> DMat3 {
    DMat3::from_cols(v.cross(DVec3::X), v.cross(DVec3::Y), v.cross(DVec3::Z))
}

/// The forces of `pressure` on the corners `x` of a shell element, along its
/// normal, and minus their change with the places of the corners: a matrix
/// with three rows for each, row after row.
pub(crate) fn pressed(x: &[DVec3], pressure: f64) -> (Vec<DVec3>, Vec<f64>) {
    let n = 3 * x.len();
    let mut matrix = vec![0.0; n * n];
    let mut force = vec![DVec3::ZERO; x.len()];
    for (shares, slopes, weight) in places_on(x.len()) {
        let side = |k: usize| -> DVec3 { x.iter().zip(&slopes).map(|(x, d)| *x * d[k]).sum() };
        let [a, b] = [side(0), side(1)];
        let area = a.cross(b) * weight;
        for (i, share) in shares.iter().enumerate().take(x.len()) {
            force[i] += area * (pressure * share);
            for j in 0..x.len() {
                // The change of `a x b` with the place of corner `j`.
                let own = skew(a) * slopes[j][1] - skew(b) * slopes[j][0];
                let own = own * (-pressure * share * weight);
                for r in 0..3 {
                    for c in 0..3 {
                        matrix[(3 * i + r) * n + 3 * j + c] += own.col(c)[r];
                    }
                }
            }
        }
    }
    (force, matrix)
}

/// The symmetric half of a matrix with `n` rows, and the other one.
pub(crate) fn halves(matrix: &[f64], n: usize) -> [Vec<f64>; 2] {
    [1.0, -1.0].map(|sign| {
        let half = |at: usize| 0.5 * (matrix[at] + sign * matrix[at % n * n + at / n]);
        (0..n * n).map(half).collect()
    })
}

/// Shares of the corners, their slopes and the weight at places of a shell.
fn places_on(corners: usize) -> Vec<([f64; 4], [[f64; 2]; 4], f64)> {
    if corners == 3 {
        let slopes = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0], [0.0; 2]];
        let third = 1.0 / 3.0;
        return vec![([third, third, third, 0.0], slopes, 0.5)];
    }
    const AT: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let g = 1.0 / 3f64.sqrt();
    let one = |[r, s]: [f64; 2]| {
        let (r, s) = (g * r, g * s);
        let shares = AT.map(|[a, b]| 0.25 * (1.0 + a * r) * (1.0 + b * s));
        let slopes = AT.map(|[a, b]| [0.25 * a * (1.0 + b * s), 0.25 * b * (1.0 + a * r)]);
        (shares, slopes, 1.0)
    };
    AT.map(one).to_vec()
}

/// What the pressures among `loads` and those `on_solids` add to the stiffness,
/// over the free unknowns: the symmetric half, and the other one, which is
/// more than rounding only where the rim of what is pressed can move.
/// `None`: there is no pressure.
pub(crate) fn turning(
    model: &Model,
    unknowns: &Unknowns,
    loads: &[Load],
    on_solids: &[SolidPressure],
) -> Result<Option<[Csr; 2]>, ShellError> {
    let mut both = [Assembly::new(unknowns), Assembly::new(unknowns)];
    let mut any = false;
    let mut add = |places: &[usize], matrix: &[f64]| {
        any = true;
        for (to, half) in both.iter_mut().zip(halves(matrix, places.len())) {
            to.add(places, &half);
        }
    };
    for load in loads {
        let Load::Pressure { shell, pressure } = load else {
            continue;
        };
        let own = model.shells.get(*shell);
        let corners = own.ok_or(ShellError::Reference("shell element"))?.corners();
        let x: Vec<DVec3> = (corners.iter())
            .map(|c| model.at(Place::Point(*c)))
            .collect::<Result<_, _>>()?;
        // Three displacements and three turns for each corner.
        let all = of_shell(unknowns, corners)?;
        let moves: Vec<usize> = (all.chunks_exact(6))
            .flat_map(|c| c[..3].iter().copied())
            .collect();
        add(&moves, &pressed(&x, *pressure).1);
    }
    for on in on_solids {
        let solid = model.solids.get(on.body);
        let solid = solid.ok_or(ShellError::Reference("solid"))?;
        let own = turned_side(&solid.mesh, on.side, on.pressure);
        let (nodes, matrix) = own.map_err(|_| ShellError::BadSolid(on.body))?;
        let place = |node: u32| Place::Solid {
            body: on.body as u32,
            node,
        };
        add(
            &unknowns_of(unknowns, nodes.into_iter().map(place))?,
            &matrix,
        );
    }
    Ok(any.then(|| both.map(Assembly::finish)))
}

/// Above rounding, as a part of the symmetric half.
const OPEN: f64 = 1e-6;

/// Can the rim of what is pressed move?
pub(crate) fn has_other_half(both: &[Csr; 2]) -> bool {
    let [own, other] = [&both[0], &both[1]]
        .map(|m| (m.vals.iter()).fold(0.0, |most, v| kangal_field::larger(most, v.abs())));
    other > OPEN * own
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The matrix against forces on corners that have really moved, and no
    /// other half over a closed surface.
    #[test]
    fn it_is_the_change_of_the_forces() {
        let x = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(2.0, 0.1, 0.0),
            DVec3::new(2.2, 1.5, 0.3),
            DVec3::new(0.1, 1.2, -0.1),
        ];
        for corners in [3, 4] {
            let x = &x[..corners];
            let n = 3 * corners;
            let way: Vec<f64> = (0..n).map(|i| (1.7 * i as f64).sin()).collect();
            let at = |part: f64| {
                let own = way.chunks_exact(3).map(DVec3::from_slice);
                let x: Vec<DVec3> = x.iter().zip(own).map(|(x, w)| *x + w * part).collect();
                pressed(&x, 3.0).0
            };
            // The forces go with the square of the way: the difference is exact.
            let (up, down) = (at(0.5), at(-0.5));
            let matrix = pressed(x, 3.0).1;
            for (r, row) in matrix.chunks_exact(n).enumerate() {
                let got: f64 = row.iter().zip(&way).map(|(k, w)| k * w).sum();
                let want = (down[r / 3] - up[r / 3])[r % 3];
                assert!((got - want).abs() < 1e-12, "{r}: {got} {want}");
            }
        }
        let far = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]];
        let mut other = [0.0; 144];
        for t in far {
            let at = t.map(|n| x[n]);
            let half = &halves(&pressed(&at, 3.0).1, 9)[1];
            for (n, v) in half.iter().enumerate() {
                let (r, c) = (n / 9, n % 9);
                other[(3 * t[r / 3] + r % 3) * 12 + 3 * t[c / 3] + c % 3] += v;
            }
        }
        assert!(other.iter().all(|v| v.abs() < 1e-12), "{other:?}");
    }
}
