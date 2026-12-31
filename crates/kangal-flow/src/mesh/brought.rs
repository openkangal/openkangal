// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells made elsewhere: points, faces and which cells they part. Taken when they are fit to be
//! computed in, refused with the place of what is not (docs/design/flow-following.md).

use super::{Bound, Face, Mesh};
use crate::Place;
use glam::DVec3;
use std::fmt;

/// A set of cells by its points and faces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// m.
    pub points: Vec<DVec3>,
    pub cells: usize,
    pub faces: Vec<BroughtFace>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BroughtFace {
    /// Its corners in order, anticlockwise seen from the cell it leads to.
    pub corners: Vec<u32>,
    pub from: u32,
    pub to: Beyond,
}

/// What is behind a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beyond {
    Cell(u32),
    End(Place),
    /// The set of cells does not say.
    Unnamed,
}

/// Why a set of cells is not taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unfit {
    /// A face has fewer than three corners, or names a point or a cell there is not.
    Broken { face: usize },
    /// An outer face without a name, at this place.
    Unnamed { face: usize, at: DVec3 },
    /// The faces of a cell do not close it: by this part of its skin.
    Open { cell: usize, at: DVec3, by: f64 },
    /// It has no volume, or a negative one.
    Turned { cell: usize, at: DVec3 },
    /// The way between two middles leads along the face between them: this is its cosine.
    Slanted { face: usize, at: DVec3, by: f64 },
}

/// So far the faces of a cell may miss to close, over its skin.
const GAP: f64 = 1e-9;
/// The least cosine between the way from cell to cell and the way through the face.
const STRAIGHT: f64 = 0.1;

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let near = |p: &DVec3| format!("near ({:.4}, {:.4}, {:.4}) m", p.x, p.y, p.z);
        match self {
            Unfit::Broken { face } => write!(
                f,
                "face {face} has fewer than three corners, or a point or a cell that is not there"
            ),
            Unfit::Unnamed { face, at } => {
                write!(f, "the outer face {face} {} has no name", near(at))
            }
            Unfit::Open { cell, at, by } => write!(
                f,
                "cell {cell} {} is not closed: {by:.1e} of its skin is missing",
                near(at)
            ),
            Unfit::Turned { cell, at } => {
                write!(
                    f,
                    "cell {cell} {} has no volume or is turned over",
                    near(at)
                )
            }
            Unfit::Slanted { face, at, by } => write!(
                f,
                "the cells on both sides of face {face} {} lie aside of each other (cosine \
                 {by:.2}): no flow through it can be told",
                near(at)
            ),
        }
    }
}

impl std::error::Error for Unfit {}

/// The area of a face and its middle, by the triangles from the mean of its corners: exact for a
/// flat one, and the same from both sides for one that is bent.
fn shape(corners: &[DVec3]) -> (DVec3, DVec3) {
    let mean = corners.iter().sum::<DVec3>() / corners.len() as f64;
    let next = corners.iter().cycle().skip(1);
    let all = corners.iter().zip(next).map(|(a, b)| {
        let own = 0.5 * (*a - mean).cross(*b - mean);
        (own, (*a + *b + mean) / 3.0)
    });
    let all: Vec<_> = all.collect();
    let area: DVec3 = all.iter().map(|t| t.0).sum();
    let whole: f64 = all.iter().map(|t| t.0.length()).sum();
    let middle: DVec3 = all.iter().map(|t| t.1 * t.0.length()).sum();
    match whole > 0.0 {
        true => (area, middle / whole),
        false => (area, mean),
    }
}

impl Mesh {
    /// The same cells as the solver sees them, all of fluid.
    pub fn brought(b: &Brought) -> Result<Mesh, Unfit> {
        let mut shapes = Vec::with_capacity(b.faces.len());
        for (face, f) in b.faces.iter().enumerate() {
            let known = |i: &u32| (*i as usize) < b.points.len();
            let beside = match f.to {
                Beyond::Cell(c) => (c as usize) < b.cells && c != f.from,
                _ => true,
            };
            let whole = f.corners.len() > 2 && f.corners.iter().all(known);
            if !(whole && beside && (f.from as usize) < b.cells) {
                return Err(Unfit::Broken { face });
            }
            let corners: Vec<DVec3> = f.corners.iter().map(|i| b.points[*i as usize]).collect();
            let own = shape(&corners);
            if f.to == Beyond::Unnamed {
                return Err(Unfit::Unnamed { face, at: own.1 });
            }
            shapes.push(own);
        }
        let sides = |f: &BroughtFace| match f.to {
            Beyond::Cell(c) => [Some((f.from, 1.0)), Some((c, -1.0))],
            _ => [Some((f.from, 1.0)), None],
        };
        // From the mean of the middles of its faces a cell is cut into cones.
        let mut mean = vec![(DVec3::ZERO, 0.0); b.cells];
        let mut gap = vec![(DVec3::ZERO, 0.0); b.cells];
        for (f, (area, middle)) in b.faces.iter().zip(&shapes) {
            for (c, sign) in sides(f).into_iter().flatten() {
                let c = c as usize;
                mean[c].0 += *middle;
                mean[c].1 += 1.0;
                gap[c].0 += *area * sign;
                gap[c].1 += area.length();
            }
        }
        let mean: Vec<DVec3> = mean
            .iter()
            .map(|(sum, n)| *sum / f64::max(*n, 1.0))
            .collect();
        for (cell, (sum, skin)) in gap.iter().enumerate() {
            let by = sum.length() / skin.max(f64::MIN_POSITIVE);
            if *skin == 0.0 || by.is_nan() || by > GAP {
                let at = mean[cell];
                return Err(Unfit::Open { cell, at, by });
            }
        }
        let mut mesh = Mesh {
            volume: vec![0.0; b.cells],
            centre: vec![DVec3::ZERO; b.cells],
            fluid: b.cells,
            ..Mesh::default()
        };
        for (f, (area, middle)) in b.faces.iter().zip(&shapes) {
            for (c, sign) in sides(f).into_iter().flatten() {
                let c = c as usize;
                let cone = sign * area.dot(*middle - mean[c]) / 3.0;
                mesh.volume[c] += cone;
                mesh.centre[c] += cone * (0.75 * *middle + 0.25 * mean[c]);
            }
        }
        for cell in 0..b.cells {
            let v = mesh.volume[cell];
            if !(v > 0.0 && v.is_finite()) {
                let at = mean[cell];
                return Err(Unfit::Turned { cell, at });
            }
            mesh.centre[cell] /= v;
        }
        for (face, (f, (area, middle))) in b.faces.iter().zip(&shapes).enumerate() {
            let start = *middle - mesh.centre[f.from as usize];
            match f.to {
                Beyond::Cell(to) => {
                    let own = Face {
                        from: f.from,
                        to,
                        area: *area,
                        start,
                        end: *middle - mesh.centre[to as usize],
                    };
                    let by = own.step().normalize_or_zero().dot(area.normalize_or_zero());
                    if !(by > STRAIGHT) {
                        let at = *middle;
                        return Err(Unfit::Slanted { face, at, by });
                    }
                    mesh.faces.push(own);
                }
                Beyond::End(place) => mesh.bounds.push(Bound {
                    cell: f.from,
                    place,
                    area: *area,
                    offset: start,
                }),
                Beyond::Unnamed => return Err(Unfit::Unnamed { face, at: *middle }),
            }
        }
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two unit cubes beside each other along x.
    fn pair() -> Brought {
        let points = (0..12)
            .map(|i| DVec3::new((i % 3) as f64, (i / 3 % 2) as f64, (i / 6) as f64))
            .collect();
        let face = |corners: [u32; 4], from, to| BroughtFace {
            corners: corners.to_vec(),
            from,
            to,
        };
        let end = |k| Beyond::End(Place::Side(k));
        let mut faces = vec![
            face([1, 4, 10, 7], 0, Beyond::Cell(1)),
            face([0, 6, 9, 3], 0, end(0)),
            face([2, 5, 11, 8], 1, end(1)),
        ];
        for c in 0..2 {
            faces.push(face([c, c + 1, c + 7, c + 6], c, end(2)));
            faces.push(face([c + 3, c + 9, c + 10, c + 4], c, end(3)));
            faces.push(face([c, c + 3, c + 4, c + 1], c, end(4)));
            faces.push(face([c + 6, c + 7, c + 10, c + 9], c, end(5)));
        }
        Brought {
            points,
            cells: 2,
            faces,
        }
    }

    #[test]
    fn two_cubes_are_taken_as_they_are() {
        let mesh = Mesh::brought(&pair()).unwrap();
        assert_eq!(
            (mesh.fluid, mesh.faces.len(), mesh.bounds.len()),
            (2, 1, 10)
        );
        assert!(mesh.volume.iter().all(|v| (v - 1.0).abs() < 1e-12));
        assert!((mesh.centre[1] - DVec3::new(1.5, 0.5, 0.5)).length() < 1e-12);
        assert!((mesh.faces[0].area - DVec3::X).length() < 1e-12);
        assert!(mesh.is_sound());
    }

    #[test]
    fn what_is_wrong_is_told() {
        let changed = |f: &dyn Fn(&mut Brought)| {
            let mut own = pair();
            f(&mut own);
            Mesh::brought(&own).unwrap_err()
        };
        let own = changed(&|b| b.faces[2].to = Beyond::Unnamed);
        assert!(matches!(own, Unfit::Unnamed { face: 2, .. }), "{own}");
        let own = changed(&|b| drop(b.faces.remove(1)));
        assert!(matches!(own, Unfit::Open { cell: 0, .. }), "{own}");
        let own = changed(&|b| b.faces[0].corners[0] = 40);
        assert_eq!(own, Unfit::Broken { face: 0 });
        // Inside out.
        let own = changed(&|b| b.faces.iter_mut().for_each(|f| f.corners.reverse()));
        assert!(matches!(own, Unfit::Turned { cell: 0, .. }), "{own}");
        // A corner that is moved bends faces but leaves both closed.
        let mut bent = pair();
        bent.points[11] = DVec3::new(2.3, 1.2, 1.1);
        assert!(Mesh::brought(&bent).is_ok());
    }
}
