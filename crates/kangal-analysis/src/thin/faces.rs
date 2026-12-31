// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a shell belongs to a face of the part: the elements of a wall whose
//! side it is, or the rim of the walls that end on it.

use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::solid_distance::SolidDistance;
use kangal_midsurface::Midsurface;
use std::collections::{BTreeMap, BTreeSet};

/// A rim lies on a face when it is nearer than this part of the thickness.
const ON: f64 = 0.05;

/// The end of a wall between two points.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rim {
    /// The shell element it belongs to.
    pub shell: usize,
    pub ends: [u32; 2],
    pub thickness: f64,
    /// From the points to the middle of the wall, along its normal.
    pub offset: f64,
}

#[derive(Clone, Debug)]
pub(super) enum OnFace {
    /// Shell elements, and whether the face is their top.
    Side(Vec<(usize, bool)>),
    End(Vec<Rim>),
}

pub(super) struct Faces<'a> {
    pub solid: &'a Solid,
    pub middle: &'a Midsurface,
    distance: SolidDistance,
    rims: Vec<Rim>,
    /// Points that hang on another wall: they are held and moved by it.
    tied: BTreeSet<u32>,
    /// The normal of the shell at each point.
    pub normals: Vec<DVec3>,
    /// How far the middle of each shell element is from its points.
    pub offsets: Vec<f64>,
    thicknesses: Vec<f64>,
    /// The shell elements at each point.
    around: Vec<Vec<usize>>,
}

impl<'a> Faces<'a> {
    /// `offsets`, `thicknesses`: of each shell element of the model.
    pub fn new(
        solid: &'a Solid,
        middle: &'a Midsurface,
        offsets: Vec<f64>,
        thicknesses: Vec<f64>,
    ) -> Result<Faces<'a>, AnalysisError> {
        let distance = SolidDistance::new(solid)
            .map_err(|e| AnalysisError::Condition(format!("the faces of the part: {e}")))?;
        let mut sides: BTreeMap<[u32; 2], Vec<Rim>> = BTreeMap::new();
        let mut normals = vec![DVec3::ZERO; middle.points.len()];
        for t in &middle.triangles {
            let [a, b, c] = t.map(|p| middle.points[p as usize]);
            let across = (b - a).cross(c - a);
            t.iter().for_each(|p| normals[*p as usize] += across);
        }
        for (shell, cell) in middle.cells.iter().enumerate() {
            let own = cell.corners();
            for k in 0..own.len() {
                let (p, q) = (own[k], own[(k + 1) % own.len()]);
                sides.entry([p.min(q), p.max(q)]).or_default().push(Rim {
                    shell,
                    ends: [p, q],
                    thickness: thicknesses[shell],
                    offset: offsets[shell],
                });
            }
        }
        let mut around = vec![Vec::new(); middle.points.len()];
        for (shell, cell) in middle.cells.iter().enumerate() {
            let own = cell.corners().iter();
            own.for_each(|p| around[*p as usize].push(shell));
        }
        let rims = sides.into_values().filter_map(|own| match own[..] {
            [rim] => Some(rim),
            _ => None,
        });
        Ok(Faces {
            solid,
            middle,
            distance,
            rims: rims.collect(),
            tied: middle.ties.iter().map(|t| t.0).collect(),
            offsets,
            thicknesses,
            around,
            normals: normals.into_iter().map(DVec3::normalize_or_zero).collect(),
        })
    }

    pub fn on(&self, face: FaceId) -> Result<OnFace, AnalysisError> {
        if face >= self.solid.faces.len() {
            return Err(AnalysisError::BadInput(
                "a support is not a face of the solid",
            ));
        }
        let side = self.middle.on_face(face);
        if !side.is_empty() {
            return Ok(OnFace::Side(side));
        }
        let mut one = vec![false; self.solid.faces.len()];
        one[face] = true;
        let near = |p: u32, reach: f64| {
            let p = self.middle.points[p as usize];
            self.distance
                .nearest_on_faces_within(p, &one, reach)
                .is_some()
        };
        let ends: Vec<Rim> = (self.rims.iter())
            .filter(|r| r.ends.iter().all(|p| near(*p, ON * r.thickness)))
            .copied()
            .collect();
        if ends.is_empty() {
            return Err(AnalysisError::Condition(
                "a face with a restraint or a load is neither a side nor an end of a thin wall; \
                 choose the large face beside it"
                    .into(),
            ));
        }
        Ok(OnFace::End(ends))
    }

    pub fn hangs(&self, point: u32) -> bool {
        self.tied.contains(&point)
    }

    /// Out of the material at a point of a face.
    pub fn normal(&self, face: FaceId, point: u32) -> DVec3 {
        self.normal_at(face, self.middle.points[point as usize])
    }

    /// Out of the material at the place of a face next to `x`.
    pub fn normal_at(&self, face: FaceId, x: DVec3) -> DVec3 {
        let own = &self.solid.faces[face];
        own.normal(own.surface.project(x))
    }

    /// The normal of a shell element.
    pub fn up(&self, shell: usize) -> DVec3 {
        let own = self.middle.cells[shell].triangles();
        let sum: DVec3 = own
            .map(|t| {
                let [a, b, c] = self.middle.triangles[t].map(|p| self.middle.points[p as usize]);
                (b - a).cross(c - a)
            })
            .sum();
        sum.normalize_or_zero()
    }

    pub fn thickness(&self, shell: usize) -> f64 {
        self.thicknesses[shell]
    }

    /// The larger of the thickness of an element and that it is drawn with: how
    /// far a wall that touches it may be.
    pub fn reach(&self, shell: usize) -> f64 {
        let drawn = self.middle.drawn_of(&self.middle.cells[shell]);
        self.thicknesses[shell].max(drawn)
    }

    /// The same of the thickest wall at a point.
    pub fn reach_at(&self, point: u32) -> f64 {
        let around = self.at_point(point).map(|n| self.reach(n));
        around.fold(0.0, f64::max)
    }

    /// How far the middle of the wall is from a point, along the normal there.
    pub fn aside(&self, point: u32) -> f64 {
        let (sum, count) = (self.at_point(point)).fold((0.0, 0.0), |(s, n), shell| {
            (s + self.offsets[shell], n + 1.0)
        });
        sum / f64::max(count, 1.0)
    }

    fn at_point(&self, point: u32) -> impl Iterator<Item = usize> + '_ {
        self.around[point as usize].iter().copied()
    }

    /// The area of a shell element.
    pub fn area(&self, shell: usize) -> f64 {
        let own = self.middle.cells[shell].triangles();
        own.map(|t| {
            let [a, b, c] = self.middle.triangles[t].map(|p| self.middle.points[p as usize]);
            0.5 * (b - a).cross(c - a).length()
        })
        .sum()
    }

    pub fn centre(&self, shell: usize) -> DVec3 {
        let own = self.middle.cells[shell].corners();
        let sum: DVec3 = own.iter().map(|p| self.middle.points[*p as usize]).sum();
        sum / own.len() as f64
    }
}

impl OnFace {
    pub fn points(&self, middle: &Midsurface) -> BTreeSet<u32> {
        match self {
            OnFace::Side(shells) => (shells.iter())
                .flat_map(|(n, _)| middle.cells[*n].corners().iter().copied())
                .collect(),
            OnFace::End(rims) => rims.iter().flat_map(|r| r.ends).collect(),
        }
    }

    /// Of the face as the shell has it, mm².
    pub fn area(&self, faces: &Faces) -> f64 {
        match self {
            OnFace::Side(shells) => shells.iter().map(|(n, _)| faces.area(*n)).sum(),
            OnFace::End(rims) => (rims.iter())
                .map(|r| {
                    let [a, b] = r.ends.map(|p| faces.middle.points[p as usize]);
                    a.distance(b) * r.thickness
                })
                .sum(),
        }
    }
}
