// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a problem with connections is made of: bodies, points, ties,
//! links, bolts and springs. Design: `docs/design/mesh-connections.md`.

use super::beam::Section;
use super::contact::Contact;
use super::error::CouplingError;
use super::links::{Link, LinkKind};
use super::point_joint::PointJoint;
use super::surface::Patch;
use super::tie::{FaceRef, Tie};
use super::vec3::{add_scaled, V3};
use crate::conditions::{Rests, Springs, Supports};
use crate::{Material, Problem};
use kangal_field::Mesh;

/// A meshed body with its material, supports and loads.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub mesh: Mesh,
    pub problem: Problem,
    /// Supports beside the restraints of `problem`: along any direction,
    /// also with a displacement.
    pub supports: Supports,
    /// Springs to the ground and elastic beds.
    pub beds: Springs,
    /// Beds that let go where the body moves away from them.
    pub rests: Rests,
    /// Nothing holds it for certain: only joints that can open, or a motion
    /// that is free but not loaded. A weak spring to the ground then keeps
    /// it in place; [`super::BodySolution::kept`] tells what it took.
    pub floats: bool,
    /// Mass spread over nodes beside that of the elements: the node and its
    /// share, in the mass unit that goes with force and length. Counts in
    /// vibrations only; give its weight as a load.
    pub lumps: Vec<(u32, f64)>,
}

/// A point in space with six freedoms: three displacements and three
/// rotations. Links tie it to faces, bolts run between two of them.
#[derive(Clone, Debug)]
pub struct Point {
    pub name: String,
    pub place: V3,
    pub force: V3,
    pub moment: V3,
    /// Prescribed displacements and rotations.
    pub held: [Option<f64>; 6],
    /// What it weighs, as [`Body::lumps`], and its moments of inertia about
    /// the three axes through it.
    pub mass: f64,
    pub inertia: V3,
}

impl Point {
    pub fn new(name: impl Into<String>, place: V3) -> Self {
        Point {
            name: name.into(),
            place,
            force: [0.0; 3],
            moment: [0.0; 3],
            held: [None; 6],
            mass: 0.0,
            inertia: [0.0; 3],
        }
    }
}

/// A bolt: a beam between two points.
#[derive(Clone, Debug)]
pub struct Bolt {
    pub name: String,
    /// The points at the head and at the nut.
    pub ends: [usize; 2],
    pub section: Section,
    pub material: Material,
    /// The tension after tightening, before any load acts. The bolt then
    /// keeps its length, so loads change the tension as in a real joint.
    pub preload: Option<f64>,
}

/// A spring between two points, or from a point to the ground.
#[derive(Clone, Debug)]
pub struct PointSpring {
    pub name: String,
    pub from: usize,
    /// `None`: the ground.
    pub to: Option<usize>,
    /// Along x, y and z, then about them. Two points should lie at one
    /// place: a force across the line between them has no balance.
    pub stiffness: [f64; 6],
}

/// Bodies and what joins them.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub bodies: Vec<Body>,
    pub points: Vec<Point>,
    pub ties: Vec<Tie>,
    pub links: Vec<Link>,
    pub bolts: Vec<Bolt>,
    pub springs: Vec<PointSpring>,
    /// Joints with directions of their own, also those of mechanisms.
    pub joints: Vec<PointJoint>,
    /// Faces that can part from each other.
    pub contacts: Vec<Contact>,
}

impl Model {
    /// Adds a body and returns its number.
    pub fn body(&mut self, name: impl Into<String>, mesh: Mesh, problem: Problem) -> usize {
        self.bodies.push(Body {
            name: name.into(),
            mesh,
            problem,
            supports: Supports::default(),
            beds: Springs::default(),
            rests: Rests::default(),
            floats: false,
            lumps: Vec::new(),
        });
        self.bodies.len() - 1
    }

    /// Adds a point and returns its number.
    pub fn point(&mut self, point: Point) -> usize {
        self.points.push(point);
        self.points.len() - 1
    }

    /// The centre of a face.
    pub fn face_centre(&self, face: &FaceRef) -> Result<V3, CouplingError> {
        let patch = self.patch(face, 0)?;
        let mut sum = [0.0; 3];
        for f in &patch.facets {
            sum = add_scaled(sum, f.area / patch.area, f.at([1.0 / 3.0; 3]));
        }
        Ok(sum)
    }

    /// The area of the part of the face that takes part in `link`.
    pub fn linked_area(&self, link: &Link) -> Result<f64, CouplingError> {
        let patch = self.patch(&link.face, 0)?;
        Ok(link.zone.map_or(patch.area, |z| z.shares(&patch).1))
    }

    /// The nodes of its body that `link` holds on to: those of the facets its
    /// zone reaches, or of the whole face.
    pub fn linked_corners(&self, link: &Link) -> Result<Vec<u32>, CouplingError> {
        let patch = self.patch(&link.face, 0)?;
        let of_zone = |z: super::Zone| z.shares(&patch).0.into_keys().collect();
        let all = || {
            patch
                .faces
                .iter()
                .flat_map(|f| f.nodes())
                .copied()
                .collect()
        };
        let mut out: Vec<usize> = link.zone.map_or_else(all, of_zone);
        out.sort_unstable();
        out.dedup();
        Ok(out.into_iter().map(|n| n as u32).collect())
    }

    /// Adds a bolt between the centres of the faces under its head and
    /// nut, each joined to its face by a spreading link. Returns the
    /// number of the bolt.
    pub fn bolt_between(
        &mut self,
        name: &str,
        [head, nut]: [FaceRef; 2],
        section: Section,
        material: Material,
        preload: Option<f64>,
    ) -> Result<usize, CouplingError> {
        let places = [self.face_centre(&head)?, self.face_centre(&nut)?];
        let mut ends = [0; 2];
        for (i, (face, end)) in [(head, "head"), (nut, "nut")].into_iter().enumerate() {
            let label = format!("{name} {end}");
            ends[i] = self.point(Point::new(label.clone(), places[i]));
            self.links.push(Link {
                name: label,
                point: ends[i],
                face,
                kind: LinkKind::Spreading,
                zone: None,
            });
        }
        self.bolts.push(Bolt {
            name: name.to_string(),
            ends,
            section,
            material,
            preload,
        });
        Ok(self.bolts.len() - 1)
    }

    pub(crate) fn patch(&self, face: &FaceRef, offset: usize) -> Result<Patch, CouplingError> {
        let mesh = self.bodies.get(face.body).map(|b| &b.mesh);
        self.patch_of(face, mesh, offset)
    }

    /// The same on `meshes`, which stand for those of the bodies.
    pub(crate) fn patch_on(
        &self,
        face: &FaceRef,
        meshes: &[Mesh],
        offset: usize,
    ) -> Result<Patch, CouplingError> {
        self.patch_of(face, meshes.get(face.body), offset)
    }

    fn patch_of(
        &self,
        face: &FaceRef,
        mesh: Option<&Mesh>,
        offset: usize,
    ) -> Result<Patch, CouplingError> {
        let mesh = mesh.ok_or_else(|| {
            CouplingError::BadReference(format!("body {} of face {}", face.body, face.set))
        })?;
        Patch::new(mesh, &face.set, offset).ok_or_else(|| {
            let body = &self.bodies[face.body].name;
            CouplingError::BadReference(format!("face {} of {body}", face.set))
        })
    }
}
