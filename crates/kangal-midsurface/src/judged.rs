// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is the shell good enough to compute on? Each cell by its shape, its bend and
//! its thickness, and the whole by where it ends and into how many pieces it
//! falls (docs/design/shells-and-beams.md, "Judged before the run").

use crate::quality::{cell_shape, CellShape};
use crate::{nearest, Midsurface};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::bvh::Bvh;
use std::collections::BTreeMap;

/// A rim that ends nearer to another piece than this times the thicker of both
/// walls was meant to meet it.
const TORN: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    Good,
    /// To be looked at.
    Doubtful,
    /// Not to be computed on.
    Bad,
}

/// What is measured of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    SmallestAngle,
    LargestAngle,
    Aspect,
    Warp,
    /// How far the wall turns within the cell, degrees.
    Bend,
    /// Its shortest side over the thickness of its wall.
    Slender,
}

impl Look {
    pub const ALL: [Look; 6] = [
        Look::SmallestAngle,
        Look::LargestAngle,
        Look::Aspect,
        Look::Warp,
        Look::Bend,
        Look::Slender,
    ];

    /// Is a small value the bad one?
    pub fn small_is_bad(self) -> bool {
        matches!(self, Look::SmallestAngle | Look::Slender)
    }

    /// From where on a cell is doubtful and from where on bad.
    fn limits(self, corners: usize) -> [f64; 2] {
        let four = corners == 4;
        match self {
            Look::SmallestAngle => [
                if four { 30.0 } else { 20.0 },
                if four { 10.0 } else { 5.0 },
            ],
            Look::LargestAngle if four => [150.0, 175.0],
            Look::LargestAngle => [130.0, 170.0],
            Look::Aspect => [5.0, 50.0],
            Look::Warp => [5.0, 20.0],
            Look::Bend => [15.0, 45.0],
            // A short cell is dear, not wrong.
            Look::Slender => [1.0, 0.0],
        }
    }

    /// `value` over the limits: 1 where a cell gets doubtful, 2 where it gets bad.
    fn weight(self, value: f64, corners: usize) -> f64 {
        let [look, bad] = self.limits(corners);
        ((value - look) / (bad - look) + 1.0).max(0.0)
    }
}

/// A cell as it is judged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellJudged {
    pub corners: usize,
    pub shape: CellShape,
    pub bend: f64,
    pub slender: f64,
}

impl CellJudged {
    pub fn value(&self, look: Look) -> f64 {
        match look {
            Look::SmallestAngle => self.shape.angles[0],
            Look::LargestAngle => self.shape.angles[1],
            Look::Aspect => self.shape.aspect,
            Look::Warp => self.shape.warp,
            Look::Bend => self.bend,
            Look::Slender => self.slender,
        }
    }

    /// What is worst about it, and how bad: below 1 it is good, from 2 on it is
    /// not to be computed on.
    pub fn worst(&self) -> (Look, f64) {
        let all = Look::ALL.map(|l| (l, l.weight(self.value(l), self.corners)));
        all.into_iter().fold(
            (Look::SmallestAngle, 0.0),
            |a, b| if b.1 > a.1 { b } else { a },
        )
    }

    pub fn grade(&self) -> Grade {
        match self.worst().1 {
            w if w > 2.0 => Grade::Bad,
            w if w > 1.0 => Grade::Doubtful,
            _ => Grade::Good,
        }
    }
}

/// A shell as it is judged.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// In the order of [`Midsurface::cells`].
    pub cells: Vec<CellJudged>,
    /// Where the shell ends: sides of one cell only that hang on nothing.
    pub ends: Vec<[DVec3; 2]>,
    /// Those of them that end close to another piece of the shell.
    pub torn: Vec<[DVec3; 2]>,
    /// The parts that hang together; one body should be one.
    pub pieces: usize,
}

impl Midsurface {
    pub fn judged(&self) -> Judged {
        let piece = self.pieces();
        let mut own: Vec<usize> = self
            .triangles
            .iter()
            .map(|t| piece[t[0] as usize])
            .collect();
        own.sort_unstable();
        own.dedup();
        let ends = self.ends();
        let place = |s: &[u32; 2]| s.map(|p| self.points[p as usize]);
        let torn = match own.len() {
            0 | 1 => Vec::new(),
            _ => self.torn(&ends, &piece).iter().map(place).collect(),
        };
        Judged {
            cells: self.judged_cells(),
            ends: ends.iter().map(|(s, _)| place(s)).collect(),
            torn,
            pieces: own.len(),
        }
    }

    fn judged_cells(&self) -> Vec<CellJudged> {
        let places = |n: usize| -> Vec<DVec3> {
            let own = self.cells[n].corners().iter();
            own.map(|p| self.points[*p as usize]).collect()
        };
        // Twice the area, along the normal.
        let square: Vec<DVec3> = (0..self.cells.len())
            .map(|n| {
                let x = places(n);
                (x[2] - x[0]).cross(x[x.len() - 1] - x[1])
            })
            .collect();
        // Only within a face: a fold is a corner of the part, not a coarse cell.
        let face = |n: usize| self.cells[n].triangles().next().map_or(0, |t| self.tops[t]);
        let mut normals: BTreeMap<(FaceId, u32), DVec3> = BTreeMap::new();
        for (n, cell) in self.cells.iter().enumerate() {
            for p in cell.corners() {
                *normals.entry((face(n), *p)).or_default() += square[n].normalize_or_zero();
            }
        }
        let one = |n: usize| {
            let cell = &self.cells[n];
            let x = places(n);
            let at: Vec<DVec3> = (cell.corners().iter())
                .map(|p| normals[&(face(n), *p)].normalize_or_zero())
                .collect();
            let mut bend = 0.0f64;
            for (k, a) in at.iter().enumerate() {
                for b in &at[k + 1..] {
                    bend = bend.max(a.dot(*b).clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
            let sides = (0..x.len()).map(|k| x[k].distance(x[(k + 1) % x.len()]));
            CellJudged {
                corners: x.len(),
                shape: cell_shape(&x),
                bend,
                slender: sides.fold(f64::INFINITY, f64::min) / self.thickness_of(cell),
            }
        };
        (0..self.cells.len()).map(one).collect()
    }

    /// For each point the piece it belongs to, by one point of that.
    fn pieces(&self) -> Vec<usize> {
        fn top(of: &mut [usize], mut n: usize) -> usize {
            while of[n] != n {
                of[n] = of[of[n]];
                n = of[n];
            }
            n
        }
        let mut of: Vec<usize> = (0..self.points.len()).collect();
        let mut join = |a: u32, b: u32| {
            let (a, b) = (top(&mut of, a as usize), top(&mut of, b as usize));
            of[a] = b;
        };
        for [a, b, c] in &self.triangles {
            join(*a, *b);
            join(*a, *c);
        }
        for (p, on) in &self.ties {
            on.iter().for_each(|(q, _)| join(*p, *q));
        }
        (0..of.len()).map(|n| top(&mut of, n)).collect()
    }

    /// The sides of one triangle only whose points do not both hang on another
    /// wall, each with its triangle.
    fn ends(&self) -> Vec<([u32; 2], usize)> {
        let mut sides: BTreeMap<[u32; 2], (usize, usize)> = BTreeMap::new();
        for (n, t) in self.triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let side = sides.entry([a.min(b), a.max(b)]).or_insert((0, n));
                side.0 += 1;
            }
        }
        let mut tied = vec![false; self.points.len()];
        self.ties.iter().for_each(|t| tied[t.0 as usize] = true);
        let free = |s: &[u32; 2]| !s.iter().all(|p| tied[*p as usize]);
        let all = sides.into_iter().filter(|(s, own)| own.0 == 1 && free(s));
        all.map(|(s, own)| (s, own.1)).collect()
    }

    fn torn(&self, ends: &[([u32; 2], usize)], piece: &[usize]) -> Vec<[u32; 2]> {
        let corners = |n: usize| self.triangles[n].map(|p| self.points[p as usize]);
        let boxes: Vec<(DVec3, DVec3)> = (0..self.triangles.len())
            .map(|n| {
                let [a, b, c] = corners(n);
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let index = Bvh::new(&boxes);
        let thickest = self.drawn.iter().copied().fold(0.0, f64::max);
        let is_torn = |([a, b], own): &&([u32; 2], usize)| {
            let x = 0.5 * (self.points[*a as usize] + self.points[*b as usize]);
            let far = DVec3::splat(TORN * thickest);
            index.overlapping(x - far, x + far).into_iter().any(|n| {
                if piece[self.triangles[n][0] as usize] == piece[*a as usize] {
                    return false;
                }
                let c = corners(n);
                let by = nearest(x, c);
                let foot: DVec3 = (0..3).map(|k| c[k] * by[k]).sum();
                foot.distance(x) < TORN * self.drawn[n].max(self.drawn[*own])
            })
        };
        ends.iter().filter(is_torn).map(|e| e.0).collect()
    }
}

#[cfg(test)]
#[path = "judged_tests.rs"]
mod tests;
