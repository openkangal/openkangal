// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat shell element with three corners.
//!
//! * Bending and shear as in the element with four corners, with the shear of
//!   the edges carried inside by the lowest edge functions.
//! * In the surface: the triangle with rotations about the normal of Felippa
//!   ("A study of optimal membrane triangles with drilling freedoms", 2003),
//!   which bends in its plane as a beam does. Its numbers are those of
//!   the optimal element in table 2 there. Rectangles of any shape, with
//!   triangles along both diagonals, bend as a beam.

use crate::element::*;
use crate::layers::Stiffness;
use crate::ShellError;
use glam::DVec3;

const EDGES: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];
/// How far the rotations lead the edges: a side bows by
/// `LEAD l t (1 - t) / 2` times the difference of the turns at its ends.
pub(crate) const LEAD: f64 = 1.5;
const BETA: [f64; 9] = [1.0, 2.0, 1.0, 0.0, 1.0, -1.0, -1.0, -1.0, -2.0];

pub(crate) fn tri(
    x: &[DVec3],
    along: DVec3,
    c: &Stiffness,
    leads: [f64; 3],
) -> Result<Element, ShellError> {
    let normal = (x[1] - x[0]).cross(x[2] - x[0]);
    let longest = kangal_field::largest(EDGES.map(|[i, j]| (x[j] - x[i]).length_squared()));
    let unit = normal
        .try_normalize()
        .filter(|_| normal.length() > 1e-6 * longest)
        .ok_or(ShellError::Shape)?;
    let area = 0.5 * normal.length();
    let axes = frame(unit, along);
    let [t1, t2, n] = axes;
    let normals = [n; 3];
    // The derivative of each share: across the far edge.
    let slopes = [0, 1, 2].map(|a| {
        let far = x[(a + 2) % 3] - x[(a + 1) % 3];
        let up = n.cross(far) / (2.0 * area);
        [up.dot(t1), up.dot(t2)]
    });
    let edges = EDGES.map(|e| Edge::new(x, &normals, e, &axes, c));
    let flat = [0, 1, 2].map(|a| [(x[a] - x[0]).dot(t1), (x[a] - x[0]).dot(t2)]);
    let surface = in_surface(&flat, area, c, leads);

    let stations = (0..3)
        .map(|k| {
            // The middles of the edges.
            let mut shares = [0.0; 4];
            (shares[k], shares[(k + 1) % 3]) = (0.5, 0.5);
            let mut strains = [[0.0; UNKNOWNS]; 8];
            for (row, own) in strains.iter_mut().zip(&surface[k]) {
                for a in 0..3 {
                    add_moved(row, a, t1, own[3 * a]);
                    add_moved(row, a, t2, own[3 * a + 1]);
                    add_turn(row, a, n, own[3 * a + 2]);
                }
            }
            bending(&mut strains, &shares, &slopes, &axes, &edges);
            let [a, b, c] = slopes;
            Station {
                weight: area / 3.0,
                shares,
                frame: axes,
                strains,
                slopes: [a, b, c, [0.0; 2]],
            }
        })
        .collect();
    Ok(Element {
        corners: 3,
        stations,
        ties: Vec::new(),
    })
}

fn bending(
    out: &mut Strains,
    shares: &[f64; 4],
    slopes: &[[f64; 2]; 3],
    axes: &Frame,
    edges: &[Edge; 3],
) {
    for i in 0..2 {
        for b in 0..2 {
            let row = &mut out[3 + if i == b { i } else { 2 }];
            for (a, slope) in slopes.iter().enumerate() {
                add_tilt(row, a, axes[2], axes[i], slope[b]);
            }
            for edge in edges {
                let [p, q] = edge.ends;
                let bow = 4.0 * (shares[p] * slopes[q][b] + shares[q] * slopes[p][b]);
                add_row(row, &edge.bow, edge.direction.dot(axes[i]) * bow);
            }
        }
    }
    for edge in edges {
        let [p, q] = edge.ends;
        for b in 0..2 {
            let carried = shares[p] * slopes[q][b] - shares[q] * slopes[p][b];
            add_row(&mut out[6 + b], &edge.shear, carried);
        }
    }
}

/// The strains in the surface at the middles of the edges, over `u, v` and the
/// rotation of each corner.
fn in_surface(p: &[[f64; 2]; 3], area: f64, c: &Stiffness, leads: [f64; 3]) -> [[[f64; 9]; 3]; 3] {
    let x = |i: usize, j: usize| p[i][0] - p[j][0];
    let y = |i: usize, j: usize| p[i][1] - p[j][1];
    // The constant part: the edges move with the corners and their rotations.
    let mut even = [[0.0; 9]; 3];
    // The rotations of the corners less that of the whole.
    let mut turns = [[0.0; 9]; 3];
    let by = 0.5 / area;
    for a in 0..3 {
        let (j, k) = ((a + 1) % 3, (a + 2) % 3);
        let (yf, xf) = (y(j, k), x(k, j));
        even[0][3 * a] = by * yf;
        even[2][3 * a] = by * xf;
        even[1][3 * a + 1] = by * xf;
        even[2][3 * a + 1] = by * yf;
        // The bow of the side from `a` to `j` times its normal twice.
        let lead = by * leads[a] / 6.0;
        let (dx, dy) = (x(j, a), y(j, a));
        for (row, own) in even.iter_mut().zip([dy * dy, dx * dx, -2.0 * dx * dy]) {
            row[3 * j + 2] += lead * own;
            row[3 * a + 2] -= lead * own;
        }
        for row in &mut turns {
            row[3 * a] = 0.5 * by * xf;
            row[3 * a + 1] = -0.5 * by * yf;
        }
        turns[a][3 * a + 2] = 1.0;
    }
    // Strains along the edges 21, 32, 13 into the axes.
    let square = |i: usize, j: usize| x(i, j).powi(2) + y(i, j).powi(2);
    let lengths = [square(1, 0), square(2, 1), square(0, 2)];
    let mut axes = [[0.0; 3]; 3];
    for (e, length) in lengths.iter().enumerate() {
        let (i, j, k) = (e, (e + 1) % 3, (e + 2) % 3);
        let by = by * by * length;
        axes[0][e] = by * y(j, k) * y(i, k);
        axes[1][e] = by * x(j, k) * x(i, k);
        axes[2][e] = by * (y(j, k) * x(k, i) + x(k, j) * y(i, k));
    }
    // Which of `BETA` stands where, for each corner.
    let corners = [
        [[1, 2, 3], [4, 5, 6], [7, 8, 9]],
        [[9, 7, 8], [3, 1, 2], [6, 4, 5]],
        [[5, 6, 4], [8, 9, 7], [2, 3, 1]],
    ];
    let scale = c.triangle_weight().sqrt() * area;
    [0, 1, 2].map(|k| {
        let (one, two) = (&corners[k], &corners[(k + 1) % 3]);
        let mut out = even;
        for (r, row) in out.iter_mut().enumerate() {
            for e in 0..3 {
                for (a, turn) in turns.iter().enumerate() {
                    let q = 0.5 * (BETA[one[e][a] - 1] + BETA[two[e][a] - 1]) / lengths[e];
                    let f = scale * axes[r][e] * q;
                    row.iter_mut().zip(turn).for_each(|(o, t)| *o += f * t);
                }
            }
        }
        out
    })
}
