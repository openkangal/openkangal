// SPDX-License-Identifier: AGPL-3.0-or-later
//! How thick the material is behind each triangle of the skin, and which faces
//! are sides of walls.

use crate::chosen::Choices;
use crate::Thin;
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::bvh::PickIndex;
use kangal_geom::geom::{Mesh, Ray};
use kangal_geom::measure::solid_properties;
use kangal_geom::tess::{tessellate, tessellate_with};
use kangal_volmesh::SurfaceMesh;
use std::f64::consts::TAU;

/// The face across must look back: the cosine between both normals.
const ACROSS: f64 = -0.9;

/// What a ray into the material finds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Across {
    pub thickness: f64,
    pub face: FaceId,
}

#[derive(Clone, Copy, Debug, Default)]
struct Face {
    area: f64,
    /// The width of a strip of its area and rim.
    width: f64,
    /// The usual thickness behind it: as much of its area has less as more.
    thickness: f64,
    /// The part of its area with a face across.
    faced: f64,
}

pub(crate) struct Walls {
    faces: Vec<Face>,
    pub across: Vec<Option<Across>>,
    /// Faces that are sides because the user says so.
    chosen: Vec<bool>,
    width: f64,
    /// The thickest wall.
    thickest: f64,
}

pub(crate) fn area([a, b, c]: [DVec3; 3]) -> f64 {
    0.5 * (b - a).cross(c - a).length()
}

/// The solid as it is, to look through its walls. The mesh of the shell is too
/// coarse for that: on curved walls its sides cut the corners by more than a thin
/// wall is thick.
pub(crate) struct Inside<'a> {
    solid: &'a Solid,
    mesh: Mesh,
    index: PickIndex,
    pub volume: f64,
    /// Twice the volume over the skin: about how thick the walls are.
    usual: f64,
}

impl<'a> Inside<'a> {
    pub fn new(solid: &'a Solid) -> Inside<'a> {
        // Fine enough that arcs as large as the part miss them by a tenth of
        // the wall.
        let rough = tessellate(solid);
        let measured = solid_properties(solid);
        let volume = measured.map_or(rough.volume(), |p| p.volume).abs();
        let usual = 2.0 * volume / rough.area();
        let large = rough.bounds().map_or(0.0, |(a, b)| 0.5 * a.distance(b));
        let step = 2.0 * (0.2 * usual / large.max(usual)).sqrt();
        let around = (TAU / step).ceil().clamp(48.0, 1440.0) as usize;
        let mesh = tessellate_with(solid, around);
        Inside {
            solid,
            index: PickIndex::new(&mesh, &[]),
            mesh,
            volume,
            usual,
        }
    }

    /// The wall behind a place near a face.
    fn across(&self, near: DVec3, face: FaceId) -> Option<Across> {
        let own = &self.solid.faces[face];
        let (uv, x) = own.surface.closest(near);
        let normal = own.normal(uv);
        // Off the face itself, by more than the mesh misses it.
        let ray = Ray {
            origin: x - normal * (0.15 * self.usual),
            dir: -normal,
        };
        let (_, hit) = self.index.raycast(&self.mesh, &ray)?;
        let other = self.mesh.tris[hit].face as FaceId;
        let beyond = &self.solid.faces[other];
        let (uv, foot) = beyond.surface.closest(x);
        (beyond.normal(uv).dot(normal) < ACROSS).then_some(Across {
            thickness: foot.distance(x),
            face: other,
        })
    }
}

impl Walls {
    pub fn new(inside: &Inside, skin: &SurfaceMesh, thin: &Thin, choices: &Choices) -> Walls {
        let count = inside.solid.faces.len();
        let across: Vec<Option<Across>> = (skin.triangles.iter().zip(&skin.faces))
            .map(|(t, f)| {
                let sum: DVec3 = t.iter().map(|p| skin.points[*p as usize]).sum();
                inside.across(sum / 3.0, *f)
            })
            .collect();

        let mut faces = vec![Face::default(); count];
        let mut rims = vec![0.0; count];
        let mut found: Vec<Vec<(f64, f64)>> = vec![Vec::new(); count];
        let mut sides = std::collections::HashMap::new();
        for ((t, f), across) in skin.triangles.iter().zip(&skin.faces).zip(&across) {
            let own = area(t.map(|p| skin.points[p as usize]));
            faces[*f].area += own;
            if let Some(a) = across {
                found[*f].push((a.thickness, own));
            }
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *sides.entry((a.min(b), a.max(b), *f)).or_insert(0) += 1;
            }
        }
        for ((a, b, f), uses) in sides {
            if uses == 1 {
                rims[f] += skin.points[a as usize].distance(skin.points[b as usize]);
            }
        }
        for ((face, rim), mut found) in faces.iter_mut().zip(rims).zip(found) {
            face.width = if rim > 0.0 {
                2.0 * face.area / rim
            } else {
                face.area.sqrt()
            };
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            let whole: f64 = found.iter().map(|f| f.1).sum();
            face.faced = whole / face.area.max(f64::MIN_POSITIVE);
            let mut sum = 0.0;
            for (thickness, own) in found {
                sum += own;
                face.thickness = thickness;
                if sum >= 0.5 * whole {
                    break;
                }
            }
        }
        let mut out = Walls {
            faces,
            across,
            chosen: (0..count).map(|f| choices.is_chosen(f)).collect(),
            width: thin.width,
            thickest: 0.0,
        };
        out.thickest = (0..count)
            .filter(|f| out.is_side(*f))
            .map(|f| out.faces[f].thickness)
            .fold(0.0, f64::max);
        out
    }

    /// Whether a face is a side of a wall.
    pub fn is_side(&self, face: FaceId) -> bool {
        let f = &self.faces[face];
        self.chosen[face] || f.faced > 0.5 && f.width >= self.width * f.thickness
    }

    /// Whether a face is narrow enough to be where a wall ends.
    pub fn is_edge(&self, face: FaceId) -> bool {
        !self.is_side(face) && self.faces[face].width <= 1.5 * self.thickest
    }

    pub fn area(&self, face: FaceId) -> f64 {
        self.faces[face].area
    }

    /// The usual thickness behind a face; 0: nothing lies across.
    pub fn usual(&self, face: FaceId) -> f64 {
        self.faces[face].thickness
    }

    /// The thickness behind a triangle. Where another wall stands on the side
    /// across, the ray goes on into that; then the usual one of the face holds.
    pub fn thickness(&self, triangle: usize, face: FaceId) -> (f64, Option<FaceId>) {
        let usual = self.faces[face].thickness;
        match self.across[triangle] {
            Some(a) if a.thickness > 0.5 * usual && a.thickness < 1.5 * usual => {
                (a.thickness, Some(a.face))
            }
            _ => (usual, None),
        }
    }
}
