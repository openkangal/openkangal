// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shell element with four corners, flat or warped.
//!
//! * Bending and shear: rotations with a parabola along each edge that follows
//!   from the shear there (Katili, 1993), the shear in the element from that
//!   of its edges (Dvorkin and Bathe, 1984). Thin plates do not lock.
//! * In the surface: two inner bending shapes (Taylor, Beresford and Wilson,
//!   1976) that are eliminated here, so that a flat strip bends in its plane.

use crate::element::*;
use crate::layers::Stiffness;
use crate::ShellError;
use glam::DVec3;

const CORNERS: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
const EDGES: [[usize; 2]; 4] = [[0, 1], [1, 2], [3, 2], [0, 3]];
/// Inner shapes: two, each along both axes.
const INNER: usize = 4;
/// The stiffness of the tie of the rotation about the normal, over that of the
/// surface in shear.
const TIE: f64 = 1e-3;

struct Place {
    shares: [f64; 4],
    /// Derivatives by the two natural coordinates.
    natural: [[f64; 2]; 4],
    frame: Frame,
    /// `d natural / d axis`.
    inverse: [[f64; 2]; 2],
    /// Area over natural area.
    determinant: f64,
}

fn place(x: &[DVec3], along: DVec3, [r, s]: [f64; 2]) -> Result<Place, ShellError> {
    let shares = CORNERS.map(|[a, b]| 0.25 * (1.0 + a * r) * (1.0 + b * s));
    let natural = CORNERS.map(|[a, b]| [0.25 * a * (1.0 + b * s), 0.25 * b * (1.0 + a * r)]);
    let side = |k: usize| -> DVec3 { x.iter().zip(&natural).map(|(x, d)| *x * d[k]).sum() };
    let sides = [side(0), side(1)];
    let normal = sides[0].cross(sides[1]);
    let size = sides[0].length() * sides[1].length();
    let unit = normal
        .try_normalize()
        .filter(|_| normal.length() > 1e-6 * size)
        .ok_or(ShellError::Shape)?;
    let axes = frame(unit, along);
    let j = sides.map(|side| [side.dot(axes[0]), side.dot(axes[1])]);
    let determinant = j[0][0] * j[1][1] - j[0][1] * j[1][0];
    Ok(Place {
        shares,
        natural,
        frame: axes,
        inverse: [
            [j[1][1] / determinant, -j[1][0] / determinant],
            [-j[0][1] / determinant, j[0][0] / determinant],
        ],
        determinant,
    })
}

impl Place {
    /// Derivatives by the natural coordinates turned into those along the axes.
    fn along_axes(&self, d: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|b| d[0] * self.inverse[0][b] + d[1] * self.inverse[1][b])
    }
}

/// `v` as a sum of the axes `t1, t2` and `n`, which need not be square to them.
fn parts(v: DVec3, frame: &Frame, n: DVec3) -> [f64; 3] {
    let up = v.dot(frame[2]) / n.dot(frame[2]);
    let rest = v - n * up;
    [rest.dot(frame[0]), rest.dot(frame[1]), up]
}

pub(crate) fn quad(x: &[DVec3], along: DVec3, c: &Stiffness) -> Result<Element, ShellError> {
    let mut normals = [DVec3::ZERO; 4];
    for (n, at) in normals.iter_mut().zip(CORNERS) {
        *n = place(x, along, at)?.frame[2];
    }
    let centre = place(x, along, [0.0; 2])?;
    if normals.iter().any(|n| n.dot(centre.frame[2]) < 0.2) {
        return Err(ShellError::Shape);
    }
    let edges = EDGES.map(|e| Edge::new(x, &normals, e, &centre.frame, c));

    let g = 1.0 / 3f64.sqrt();
    let mut stations = Vec::with_capacity(4);
    let mut inner = Vec::with_capacity(4);
    let mut ties = Vec::with_capacity(4);
    for at in CORNERS.map(|c| c.map(|v| v * g)) {
        let p = place(x, along, at)?;
        let slopes = p.natural.map(|d| p.along_axes(d));
        stations.push(Station {
            weight: p.determinant,
            shares: p.shares,
            frame: p.frame,
            strains: strains(&p, &slopes, &normals, &edges, at),
            slopes,
        });
        inner.push(inner_strains(&centre, &p, at));
        ties.push((tie(&p, &slopes), TIE * c.in_plane_shear() * p.determinant));
    }
    eliminate(&mut stations, &inner, c);
    Ok(Element {
        corners: 4,
        stations,
        ties,
    })
}

fn strains(
    p: &Place,
    slopes: &[[f64; 2]; 4],
    normals: &[DVec3; 4],
    edges: &[Edge; 4],
    [r, s]: [f64; 2],
) -> Strains {
    let t = [p.frame[0], p.frame[1]];
    let mut out = [[0.0; UNKNOWNS]; 8];
    // How the normal turns along the axes: the curvature the element has.
    let normal: DVec3 = (0..4).map(|a| normals[a] * p.shares[a]).sum();
    let turn = [0, 1].map(|b| {
        let by: DVec3 = (0..4).map(|a| normals[a] * slopes[a][b]).sum();
        parts(by, &p.frame, normal)
    });
    for a in 0..4 {
        for i in 0..2 {
            for b in 0..2 {
                // Where `t_i · u,b` and `t_i · β,b` go: 11, 22 or 12.
                let place = if i == b { i } else { 2 };
                add_moved(&mut out[place], a, t[i], slopes[a][b]);
                let bent = &mut out[3 + place];
                add_tilt(bent, a, normals[a], t[i], slopes[a][b]);
                for (k, turn) in turn[b][..2].iter().enumerate() {
                    add_moved(bent, a, t[i], -turn * slopes[a][k]);
                }
                add_tilt(bent, a, normals[a], t[i], -turn[b][2] * p.shares[a]);
            }
        }
    }
    // The bows of the edges, in the order of `EDGES`.
    let bows = [
        [-r * (1.0 - s), -0.5 * (1.0 - r * r)],
        [0.5 * (1.0 - s * s), -s * (1.0 + r)],
        [-r * (1.0 + s), 0.5 * (1.0 - r * r)],
        [-0.5 * (1.0 - s * s), -s * (1.0 - r)],
    ];
    let shears = [
        [1.0 - s, 0.0],
        [0.0, 1.0 + r],
        [1.0 + s, 0.0],
        [0.0, 1.0 - r],
    ];
    for ((edge, bow), shear) in edges.iter().zip(bows).zip(shears) {
        let bow = p.along_axes(bow);
        for (i, t) in t.iter().enumerate() {
            let along = edge.direction.dot(*t);
            for (b, bow) in bow.iter().enumerate() {
                let place = if i == b { i } else { 2 };
                add_row(&mut out[3 + place], &edge.bow, along * bow);
            }
        }
        // Half of it lies on each half of the edge, which is 2 long.
        let shear = p.along_axes(shear.map(|v| 0.25 * v));
        for (b, v) in shear.into_iter().enumerate() {
            add_row(&mut out[6 + b], &edge.shear, v);
        }
    }
    out
}

/// The strains of the inner shapes `1 - r²` and `1 - s²`. With the shape of the
/// middle of the element their mean is zero, as constant strains need it.
fn inner_strains(centre: &Place, p: &Place, [r, s]: [f64; 2]) -> [[f64; INNER]; 3] {
    let by = centre.determinant / p.determinant;
    let mut out = [[0.0; INNER]; 3];
    for (k, d) in [[-2.0 * r, 0.0], [0.0, -2.0 * s]].into_iter().enumerate() {
        let [d1, d2] = centre.along_axes(d).map(|v| v * by);
        out[0][2 * k] = d1;
        out[1][2 * k + 1] = d2;
        (out[2][2 * k], out[2][2 * k + 1]) = (d2, d1);
    }
    out
}

/// Puts the inner shapes, as the corners demand them, into the strains.
fn eliminate(stations: &mut [Station], inner: &[[[f64; INNER]; 3]], c: &Stiffness) {
    let mut own = [[0.0; INNER]; INNER];
    let mut coupled = [[0.0; UNKNOWNS]; INNER];
    for (s, g) in stations.iter().zip(inner) {
        let forces = c.times(&s.strains);
        for i in 0..INNER {
            for k in 0..3 {
                add_row(&mut coupled[i], &forces[k], s.weight * g[k][i]);
                for l in 0..3 {
                    for j in 0..INNER {
                        own[i][j] += s.weight * g[k][i] * c.at(k, l) * g[l][j];
                    }
                }
            }
        }
    }
    // Gauss: `own` is positive definite.
    for i in 0..INNER {
        let (row, first) = (own[i], coupled[i]);
        for j in i + 1..INNER {
            let f = own[j][i] / row[i];
            own[j].iter_mut().zip(row).for_each(|(a, b)| *a -= f * b);
            add_row(&mut coupled[j], &first, -f);
        }
    }
    for i in (0..INNER).rev() {
        for j in i + 1..INNER {
            let later = coupled[j];
            add_row(&mut coupled[i], &later, -own[i][j]);
        }
        coupled[i].iter_mut().for_each(|v| *v /= own[i][i]);
    }
    for (s, g) in stations.iter_mut().zip(inner) {
        for (strain, g) in s.strains.iter_mut().zip(g) {
            for (g, inner) in g.iter().zip(&coupled) {
                add_row(strain, inner, -g);
            }
        }
    }
}

/// The turn of the corners about the normal less that of the surface.
fn tie(p: &Place, slopes: &[[f64; 2]; 4]) -> Row {
    let [t1, t2, n] = p.frame;
    let mut row = [0.0; UNKNOWNS];
    for (a, [d1, d2]) in slopes.iter().enumerate() {
        add_turn(&mut row, a, n, p.shares[a]);
        add_moved(&mut row, a, t2, -0.5 * d1);
        add_moved(&mut row, a, t1, 0.5 * d2);
    }
    row
}
