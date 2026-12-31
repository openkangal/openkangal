// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cells one equation lives on, with what is needed of each face.
//!
//! Centres of neighbours need not lie square to their face. Values are taken
//! at the points of the line square to the face through its centre that are
//! level with the cell centres: `shift` leads there, and the gradient of the
//! cell carries the value over (Ferziger & Peric).

use super::skin::Skin;
use crate::mesh::{Bound, Face, Flat, Mesh, Sector};
use glam::{DMat3, DVec3};

/// A set of cells that are neighbours by faces, with their boundary.
pub(crate) struct Cells<'a> {
    pub volume: &'a [f64],
    pub centre: &'a [DVec3],
    pub faces: Vec<Face>,
    pub bounds: Vec<Bound>,
    pub face: Vec<FaceShape>,
    pub bound: Vec<BoundShape>,
    /// Cells whose centre lies behind one of their own faces, as at a sharp
    /// corner cut by two walls. What a gradient says there is worth nothing.
    pub crooked: Vec<bool>,
    pub skin: Skin,
    pub flat: &'a Flat,
    sector: Option<Sector>,
}

/// What is needed of a face between cells.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FaceShape {
    pub size: f64,
    /// Between the centres, square to the face.
    pub apart: f64,
    /// Part of the second cell in a value at the face.
    pub second: f64,
    pub shift_from: DVec3,
    pub shift_to: DVec3,
}

impl FaceShape {
    fn new(f: &Face) -> FaceShape {
        let size = f.area.length();
        let unit = f.area / size;
        let (a, b) = (f.start.dot(unit), -f.end.dot(unit));
        // Cells that were joined can have centres nearly beside each other.
        let apart = (a + b).max(0.2 * f.step().length());
        FaceShape {
            size,
            apart,
            second: (a / (a + b)).clamp(0.1, 0.9),
            shift_from: sideways(f.start - unit * a, apart),
            shift_to: sideways(f.end + unit * b, apart),
        }
    }

    /// Mean of the two cells at the face, from values already shifted.
    pub fn mean<T>(&self, from: T, to: T) -> T
    where
        T: std::ops::Mul<f64, Output = T> + std::ops::Add<Output = T>,
    {
        from * (1.0 - self.second) + to * self.second
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BoundShape {
    /// Out of the cell.
    pub unit: DVec3,
    pub size: f64,
    /// From the centre of the cell, square to the piece.
    pub apart: f64,
    pub shift: DVec3,
    /// The cell lies squarely before the piece, not beside or behind it.
    pub square: bool,
}

impl BoundShape {
    fn new(b: &Bound, volume: f64) -> BoundShape {
        let size = b.area.length();
        let unit = b.area / size;
        let square = b.offset.dot(unit);
        let aside = b.offset - unit * square;
        let apart = square.max(0.1 * volume / size);
        BoundShape {
            unit,
            size,
            apart,
            shift: sideways(aside, apart),
            square: square >= aside.length(),
        }
    }
}

/// The way from a centre to the line square to a face. Cells that were joined
/// may lie far beside it; there a value carried over by the gradient would say
/// more than the difference it corrects, and grow from round to round.
fn sideways(way: DVec3, apart: f64) -> DVec3 {
    way.clamp_length_max(apart)
}

fn crooked(volume: &[f64], faces: &[Face], bounds: &[Bound]) -> Vec<bool> {
    /// In the plane of a face or as good as in it, as part of how thick the cell is
    /// across it: a flat cell at a wall is sound.
    const NEAR: f64 = 0.05;
    let mut out = vec![false; volume.len()];
    let mut look = |cell: u32, way: DVec3, area: DVec3| {
        let i = cell as usize;
        let size = area.length();
        let thick = (volume[i] / size).min(volume[i].cbrt());
        out[i] |= way.dot(area) < NEAR * thick * size;
    };
    for f in faces {
        look(f.from, f.start, f.area);
        look(f.to, f.end, -f.area);
    }
    for b in bounds {
        look(b.cell, b.offset, b.area);
    }
    out
}

impl<'a> Cells<'a> {
    /// The cells of the fluid.
    pub fn fluid(mesh: &'a Mesh) -> Cells<'a> {
        let n = mesh.fluid;
        Cells::new(
            &mesh.volume[..n],
            &mesh.centre[..n],
            mesh.faces.clone(),
            mesh.bounds.clone(),
            mesh.sector,
            &mesh.flat,
        )
    }

    /// The cells of fluid and solid: the faces and the boundary of the fluid
    /// first, then those of the solid.
    pub fn all(mesh: &'a Mesh) -> Cells<'a> {
        Cells::new(
            &mesh.volume,
            &mesh.centre,
            [&mesh.faces[..], &mesh.solid_faces].concat(),
            [&mesh.bounds[..], &mesh.solid_bounds].concat(),
            // A sector has fluid alone: its last faces are those that turn.
            mesh.sector.filter(|_| mesh.solid_faces.is_empty()),
            &mesh.flat,
        )
    }

    fn new(
        volume: &'a [f64],
        centre: &'a [DVec3],
        faces: Vec<Face>,
        bounds: Vec<Bound>,
        sector: Option<Sector>,
        flat: &'a Flat,
    ) -> Cells<'a> {
        let crooked = crooked(volume, &faces, &bounds);
        Cells {
            sector,
            flat,
            skin: Skin::new(volume.len(), &faces, &bounds),
            crooked,
            volume,
            centre,
            face: faces.iter().map(FaceShape::new).collect(),
            bound: (bounds.iter())
                .map(|b| BoundShape::new(b, volume[b.cell as usize]))
                .collect(),
            faces,
            bounds,
        }
    }

    /// Whether a face leads across the sides of a sector.
    pub fn turns(&self, face: usize) -> bool {
        self.sector.is_some_and(|s| face >= s.first)
    }

    /// Where a point stands so many sectors further around the axis.
    pub fn around(&self, p: DVec3, sectors: i32) -> DVec3 {
        let Some(s) = self.sector else { return p };
        let by = if sectors < 0 {
            s.turn.transpose()
        } else {
            s.turn
        };
        (0..sectors.abs()).fold(p - s.about, |v, _| by * v) + s.about
    }

    /// A vector beside the second cell of a face as the first cell sees it.
    pub fn to_first(&self, face: usize, v: DVec3) -> DVec3 {
        match self.sector {
            Some(s) if face >= s.first => s.turn * v,
            _ => v,
        }
    }

    /// The other way round.
    pub fn to_second(&self, face: usize, v: DVec3) -> DVec3 {
        match self.sector {
            Some(s) if face >= s.first => s.turn.transpose() * v,
            _ => v,
        }
    }

    /// The gradient of a vector, brought from the second cell to the first.
    pub fn slope_to_first(&self, face: usize, m: DMat3) -> DMat3 {
        match self.sector {
            Some(s) if face >= s.first => s.turn * m * s.turn.transpose(),
            _ => m,
        }
    }

    /// The other way round.
    pub fn slope_to_second(&self, face: usize, m: DMat3) -> DMat3 {
        match self.sector {
            Some(s) if face >= s.first => s.turn.transpose() * m * s.turn,
            _ => m,
        }
    }

    pub fn count(&self) -> usize {
        self.volume.len()
    }

    /// Faces between cells: both cells and the shape.
    pub fn inner(&self) -> impl Iterator<Item = (usize, usize, usize, &FaceShape)> {
        (self.faces.iter().zip(&self.face).enumerate())
            .map(|(i, (f, s))| (i, f.from as usize, f.to as usize, s))
    }

    /// Pieces of the boundary: the cell and the shape.
    pub fn outer(&self) -> impl Iterator<Item = (usize, usize, &BoundShape)> {
        (self.bounds.iter().zip(&self.bound).enumerate()).map(|(i, (b, s))| (i, b.cell as usize, s))
    }
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
