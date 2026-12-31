// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rectangles of faces and their control points (docs/design/cage.md §3). A
//! face whose corners are all even is a part of a uniform cubic B-spline over
//! the points round it; beyond a sharp line or a border stands a row that lets
//! the skin end there. Beside an odd corner the masks of Loop and Schaefer
//! (2008) give the patch.

use crate::mesh::{Around, Corner, Mesh, Ways};
use glam::DVec3;
use kangal_geom::bspline::{BsplineSurface, SurfaceError};
use std::collections::HashMap;

/// Faces in rows and columns, each with the corner its rectangle begins at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Block {
    /// `[along v][along u]`: a face and its first corner.
    pub cells: Vec<Vec<(usize, usize)>>,
}

/// A mesh with what is looked up in it.
pub(crate) struct View<'a> {
    pub mesh: &'a Mesh,
    pub ways: Ways,
    pub around: Vec<Around>,
    /// The points by their numbers.
    pub by_id: HashMap<usize, usize>,
}

/// A stretch of a side of a block: from point to point as the face runs, with
/// the parameter along the side at both, and whether the skin is sharp there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unit {
    pub from: usize,
    pub to: usize,
    pub at: [f64; 2],
    pub is_sharp: bool,
}

impl<'a> View<'a> {
    pub fn new(mesh: &'a Mesh) -> View<'a> {
        let ways = mesh.ways();
        let around = mesh.around(&ways);
        let by_id = (mesh.ids.iter().enumerate())
            .map(|(k, id)| (*id, k))
            .collect();
        View {
            mesh,
            ways,
            around,
            by_id,
        }
    }

    /// Corner `c + k` of a face.
    pub fn at(&self, (face, c): (usize, usize), k: usize) -> usize {
        self.mesh.faces[face].at[(c + k) % 4]
    }

    pub fn is_sharp(&self, a: usize, b: usize) -> bool {
        self.mesh.sharpness(&self.ways, a, b) > 0.0
    }

    pub fn corner(&self, face: usize, c: usize) -> Corner {
        self.mesh.corner(&self.ways, &self.around, face, c)
    }

    /// Is the skin over the face a part of one B-spline?
    pub fn is_even(&self, face: usize) -> bool {
        (0..4).all(|c| self.corner(face, c).is_even())
    }

    /// The cell beyond the edge `k` of a cell, begun so that both lie in one
    /// grid; nothing over a sharp edge.
    fn beyond(&self, cell: (usize, usize), k: usize) -> Option<(usize, usize)> {
        let (a, b) = (self.at(cell, k), self.at(cell, k + 1));
        if self.is_sharp(a, b) {
            return None;
        }
        let next = *self.ways.get(&(b, a))?;
        // There `b` runs to `a`: edge `k + 2` of the cell beyond.
        let at = self.mesh.faces[next].at.iter().position(|p| *p == b)?;
        Some((next, (at + 6 - k) % 4))
    }

    /// The largest rectangle found from a face over faces `may` allows.
    pub fn grown(&self, face: usize, may: &dyn Fn(usize) -> bool) -> Block {
        let grow = |across_first: bool| {
            let mut block = Block {
                cells: vec![vec![(face, 0)]],
            };
            let mut turn = across_first;
            let mut stuck = 0;
            while stuck < 2 {
                let more: Option<Vec<(usize, usize)>> = if turn {
                    let last = block.cells.iter().map(|row| row[row.len() - 1]);
                    last.map(|c| self.beyond(c, 1)).collect()
                } else {
                    let last = &block.cells[block.cells.len() - 1];
                    last.iter().map(|c| self.beyond(*c, 2)).collect()
                };
                let has = |f: usize| block.cells.iter().flatten().any(|c| c.0 == f);
                let more = more.filter(|m| m.iter().all(|c| may(c.0) && !has(c.0)));
                match more {
                    Some(more) if turn => {
                        for (row, c) in block.cells.iter_mut().zip(more) {
                            row.push(c);
                        }
                        stuck = 0;
                    }
                    Some(more) => {
                        block.cells.push(more);
                        stuck = 0;
                    }
                    None => stuck += 1,
                }
                turn = !turn;
            }
            block
        };
        let (a, b) = (grow(true), grow(false));
        if b.size() > a.size() {
            b
        } else {
            a
        }
    }

    /// The points a cell's side `k` has beyond it: those next to the side's
    /// two ends; mirrored about the side where it is sharp.
    fn outside(&self, cell: (usize, usize), k: usize) -> [DVec3; 2] {
        let p = |q: usize| self.mesh.points[q];
        let [a, b, after, before] = [0, 1, 2, 3].map(|j| self.at(cell, k + j));
        match self.beyond(cell, k) {
            Some(next) => {
                // Its edge `k + 2` runs from `b` to `a`.
                [p(self.at(next, k + 4)), p(self.at(next, k + 5))]
            }
            None => [p(a) * 2.0 - p(before), p(b) * 2.0 - p(after)],
        }
    }

    /// The B-spline over a rectangle of even faces.
    pub fn even_surface(&self, block: &Block) -> Result<BsplineSurface, SurfaceError> {
        let [m, n] = [block.cells[0].len(), block.cells.len()];
        // `net[i][j]`, one row more on every side.
        let mut net = vec![vec![DVec3::ZERO; n + 3]; m + 3];
        for (j, row) in block.cells.iter().enumerate() {
            for (i, cell) in row.iter().enumerate() {
                for (k, [x, y]) in [[0, 0], [1, 0], [1, 1], [0, 1]].into_iter().enumerate() {
                    net[i + 1 + x][j + 1 + y] = self.mesh.points[self.at(*cell, k)];
                }
            }
        }
        for i in 0..m {
            let [a, b] = self.outside(block.cells[0][i], 0);
            (net[i + 1][0], net[i + 2][0]) = (a, b);
            let [b, a] = self.outside(block.cells[n - 1][i], 2);
            (net[i + 1][n + 2], net[i + 2][n + 2]) = (a, b);
        }
        for j in 0..n {
            let [a, b] = self.outside(block.cells[j][m - 1], 1);
            (net[m + 2][j + 1], net[m + 2][j + 2]) = (a, b);
            let [b, a] = self.outside(block.cells[j][0], 3);
            (net[0][j + 1], net[0][j + 2]) = (a, b);
        }
        // The four beyond the corners.
        for (cell, c, [i, j]) in [
            (block.cells[0][0], 0, [0, 0]),
            (block.cells[0][m - 1], 1, [m + 2, 0]),
            (block.cells[n - 1][m - 1], 2, [m + 2, n + 2]),
            (block.cells[n - 1][0], 3, [0, n + 2]),
        ] {
            let inward = |x: usize, by: usize| if x == 0 { by } else { x - by };
            let p = self.at(cell, c);
            // The sides that meet there: the one that begins and the one that
            // ends at the corner.
            let (after, before) = (self.at(cell, c + 1), self.at(cell, c + 3));
            // Along u at the corners 0 and 2, along v at the others.
            let (along_u, along_v) = if c % 2 == 0 {
                (after, before)
            } else {
                (before, after)
            };
            net[i][j] = if self.is_sharp(p, along_u) {
                net[i][inward(j, 1)] * 2.0 - net[i][inward(j, 2)]
            } else if self.is_sharp(p, along_v) {
                net[inward(i, 1)][j] * 2.0 - net[inward(i, 2)][j]
            } else {
                // Across the two faces beyond.
                let over = self
                    .beyond(cell, c)
                    .and_then(|next| self.beyond(next, c + 3));
                over.map_or(self.mesh.points[p], |far| self.mesh.points[self.at(far, c)])
            };
        }
        // Along u, then along v, with ends that begin on the skin.
        let columns: Vec<Vec<DVec3>> = (0..n + 3)
            .map(|j| ended(&(0..m + 3).map(|i| net[i][j]).collect::<Vec<_>>()))
            .collect();
        let mut points = Vec::with_capacity((m + 3) * (n + 3));
        for i in 0..m + 3 {
            points.extend(ended(&columns.iter().map(|c| c[i]).collect::<Vec<_>>()));
        }
        BsplineSurface::new([3, 3], [knots(m), knots(n)], [m + 3, n + 3], points, None)
    }

    /// The patch over one face beside an odd corner.
    pub fn odd_surface(&self, face: usize) -> Result<BsplineSurface, SurfaceError> {
        let f = &self.mesh.faces[face].at;
        let mut net = [[DVec3::ZERO; 4]; 4];
        let corners = [[0, 0], [3, 0], [3, 3], [0, 3]];
        let inner = [[1, 1], [2, 1], [2, 2], [1, 2]];
        for c in 0..4 {
            let [i, j] = corners[c];
            net[i][j] = self.mesh.limit(&self.around, f[c]);
            let [i, j] = inner[c];
            net[i][j] = self.inner(face, c);
        }
        for c in 0..4 {
            let (a, b) = (f[c], f[(c + 1) % 4]);
            let ends = [corners[c], corners[(c + 1) % 4]];
            let near = |x: usize, y: usize| (2 * x + y) / 3;
            for (p, q, [x, y], other) in [(a, b, [0, 1], c), (b, a, [1, 0], (c + 1) % 4)] {
                let [i, j] = [0, 1].map(|d| near(ends[x][d], ends[y][d]));
                net[i][j] = if self.is_sharp(a, b) {
                    (self.mesh.points[p] * 2.0 + self.mesh.points[q]) / 3.0
                } else {
                    let own = self.inner(face, other);
                    let beyond = self.ways.get(&(b, a)).and_then(|g| {
                        let at = self.mesh.faces[*g].at.iter().position(|x| *x == p)?;
                        Some(self.inner(*g, at))
                    });
                    beyond.map_or(own, |o| 0.5 * (own + o))
                };
            }
        }
        BsplineSurface::new([3, 3], [knots(1), knots(1)], [4, 4], net.concat(), None)
    }

    /// The inner point of the patch of a face next to its corner `c`.
    fn inner(&self, face: usize, c: usize) -> DVec3 {
        let [p, after, over, before] =
            [0, 1, 2, 3].map(|k| self.mesh.points[self.at((face, c), k)]);
        let n = match self.corner(face, c) {
            Corner::Smooth(n) | Corner::Dart(n) => n as f64,
            Corner::Line(faces) => 2.0 * faces as f64,
            Corner::Point(_) => 4.0,
        };
        (p * n + (after + before) * 2.0 + over) / (n + 5.0)
    }

    /// The four sides of a block as the face runs.
    pub fn units(&self, block: &Block) -> [Vec<Unit>; 4] {
        let [m, n] = [block.cells[0].len(), block.cells.len()];
        let unit = |cell: (usize, usize), k: usize, from: usize, to: usize| {
            let (a, b) = (self.at(cell, k), self.at(cell, k + 1));
            Unit {
                from: self.mesh.ids[a],
                to: self.mesh.ids[b],
                at: [from as f64, to as f64],
                is_sharp: self.is_sharp(a, b),
            }
        };
        [
            (0..m)
                .map(|i| unit(block.cells[0][i], 0, i, i + 1))
                .collect(),
            (0..n)
                .map(|j| unit(block.cells[j][m - 1], 1, j, j + 1))
                .collect(),
            (0..m)
                .rev()
                .map(|i| unit(block.cells[n - 1][i], 2, i + 1, i))
                .collect(),
            (0..n)
                .rev()
                .map(|j| unit(block.cells[j][0], 3, j + 1, j))
                .collect(),
        ]
    }
}

/// The points of the sharp line from `a` to `b`, as those of a cubic.
pub(crate) fn line(mesh: &Mesh, around: &[Around], a: usize, b: usize) -> [DVec3; 4] {
    let (p, q) = (mesh.points[a], mesh.points[b]);
    [
        mesh.limit(around, a),
        (p * 2.0 + q) / 3.0,
        (p + q * 2.0) / 3.0,
        mesh.limit(around, b),
    ]
}

impl Block {
    pub fn size(&self) -> usize {
        self.cells.len() * self.cells[0].len()
    }
}

/// The knots of a cubic over so many equal pieces that begins and ends on the
/// skin.
fn knots(pieces: usize) -> Vec<f64> {
    let end = pieces as f64;
    let mut out = vec![0.0; 4];
    out.extend((1..pieces).map(|k| k as f64));
    out.extend([end; 4]);
    out
}

/// The points of a uniform cubic for the knots of [`knots`]: only the first two
/// and the last two change.
fn ended(p: &[DVec3]) -> Vec<DVec3> {
    let n = p.len();
    let mut out = p.to_vec();
    out[0] = (p[0] + p[1] * 4.0 + p[2]) / 6.0;
    out[1] = (p[1] * 2.0 + p[2]) / 3.0;
    out[n - 2] = (p[n - 3] + p[n - 2] * 2.0) / 3.0;
    out[n - 1] = (p[n - 3] + p[n - 2] * 4.0 + p[n - 1]) / 6.0;
    out
}
