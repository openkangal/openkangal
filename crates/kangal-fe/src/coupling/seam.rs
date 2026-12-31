// SPDX-License-Identifier: AGPL-3.0-or-later
//! A weld without a mesh of its own: pieces along a line, each a joint
//! between a point on either body that is linked to the face beside the seam.
//! The stiffness is that of the throat, and what each piece carries is the
//! force along the seam. Design: `docs/design/mesh-connections.md`, "Seams".

use super::error::CouplingError;
use super::links::{Link, LinkKind};
use super::model::{Model, Point};
use super::point_joint::{PointJoint, PointJointForces};
use super::tie::FaceRef;
use super::vec3::{cross, dot, norm, sub, V3};
use super::zone::Zone;
use crate::Material;

/// A piece of a seam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamPiece {
    /// Its middle in the throat, and the unit vector along the seam.
    pub at: V3,
    pub along: V3,
    /// Out of the first face.
    pub normal: V3,
    pub length: f64,
}

/// A seam between a face of one body and a face of another.
#[derive(Clone, Debug)]
pub struct Seam {
    pub name: String,
    pub faces: [FaceRef; 2],
    pub pieces: Vec<SeamPiece>,
    /// The thickness that carries.
    pub throat: f64,
    /// How far the weld reaches from one part to the other: of a fillet the
    /// throat, of a butt weld what the meshed plates leave open. Its give is
    /// that of a strip as high as this.
    pub height: f64,
    /// How far from the middle of a piece each face is joined to it: about
    /// the leg.
    pub width: f64,
    pub material: Material,
}

/// A round weld between two faces that lie on each other or nearly.
#[derive(Clone, Debug)]
pub struct SpotWeld {
    pub name: String,
    pub faces: [FaceRef; 2],
    /// Its middle, and the unit vector out of the first face.
    pub at: V3,
    pub normal: V3,
    pub diameter: f64,
    /// The distance of the middles of the two sheets, which the nugget
    /// spans.
    pub height: f64,
    pub material: Material,
}

/// Where the joints of a weld stand in [`Model::joints`] and its links in
/// [`Model::links`] (two for each joint).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeldParts {
    pub joints: std::ops::Range<usize>,
    pub links: std::ops::Range<usize>,
}

impl SeamPiece {
    /// The axes in which a piece gives its forces: along the seam, across it
    /// in the first face, out of that face.
    fn axes(&self) -> Option<[V3; 3]> {
        let along = unit(self.along)?;
        let normal = [0, 1, 2].map(|k| self.normal[k] - dot(self.normal, along) * along[k]);
        let normal = unit(normal)?;
        Some([along, cross(normal, along), normal])
    }
}

fn unit(v: V3) -> Option<V3> {
    let size = norm(v);
    (size > 1e-9 && size.is_finite()).then(|| v.map(|x| x / size))
}

impl Seam {
    /// The stiffness of a piece this long: a strip as thick as the throat,
    /// which stretches, shears and bends.
    fn stiffness(&self, length: f64) -> [f64; 6] {
        let (young, shear) = (
            self.material.e * self.throat / self.height,
            self.material.e * self.throat / self.height / (2.0 * (1.0 + self.material.nu)),
        );
        let (about, across) = (self.throat.powi(2) / 12.0, length.powi(2) / 12.0);
        [
            shear * length,
            young * length,
            young * length,
            young * length * about,
            young * length * across,
            young * length * across,
        ]
    }
}

impl Model {
    /// Adds a seam. The forces of piece `i` are those of joint
    /// `joints.start + i`, on the first body, along the seam, across it in
    /// the first face and out of that face.
    pub fn add_seam(&mut self, seam: &Seam) -> Result<WeldParts, CouplingError> {
        let refuse = || CouplingError::BadReference(seam.name.clone());
        let sizes = [seam.throat, seam.height, seam.width];
        if seam.pieces.is_empty() || !sizes.iter().all(|s| *s > 0.0 && s.is_finite()) {
            return Err(refuse());
        }
        let first = self.next_parts();
        for (i, piece) in seam.pieces.iter().enumerate() {
            let axes = piece.axes().ok_or_else(refuse)?;
            if !(piece.length > 0.0 && piece.length.is_finite()) {
                return Err(refuse());
            }
            let zone = Zone {
                point: piece.at,
                axis: axes[0],
                radius: seam.width,
                reach: 0.5 * piece.length,
            };
            let mut joint =
                PointJoint::new(format!("{}, piece {}", seam.name, i + 1), 0, None, piece.at)
                    .stiff(seam.stiffness(piece.length));
            joint.axes = axes;
            self.join_faces(joint, &seam.faces, zone)?;
        }
        Ok(self.parts_since(first))
    }

    /// Adds a spot weld. Its joint gives the forces on the first body: pulled
    /// out of the face first, then in two directions along it.
    pub fn add_spot(&mut self, spot: &SpotWeld) -> Result<WeldParts, CouplingError> {
        let refuse = || CouplingError::BadReference(spot.name.clone());
        let sizes = [spot.diameter, spot.height];
        let axis = unit(spot.normal).ok_or_else(refuse)?;
        if !sizes.iter().all(|s| *s > 0.0 && s.is_finite()) {
            return Err(refuse());
        }
        let d = spot.diameter;
        let area = std::f64::consts::PI / 4.0 * d * d;
        let (young, shear) = (
            spot.material.e,
            spot.material.e / (2.0 * (1.0 + spot.material.nu)),
        );
        // A short round bar; of its shear nine tenths count.
        let (pull, push) = (young * area / spot.height, 0.9 * shear * area / spot.height);
        let bend = pull * d * d / 16.0;
        let turn = shear * area / spot.height * d * d / 8.0;
        let joint = PointJoint::new(spot.name.clone(), 0, None, spot.at)
            .along(axis)
            .stiff([pull, push, push, turn, bend, bend]);
        let zone = Zone {
            point: spot.at,
            axis,
            radius: 0.5 * d,
            reach: 2.0 * spot.height,
        };
        let first = self.next_parts();
        self.join_faces(joint, &spot.faces, zone)?;
        Ok(self.parts_since(first))
    }

    /// The size of the elements beside a weld, on the face where they are
    /// larger: the mean along the weld.
    pub fn elements_beside(&self, weld: &WeldParts) -> Result<f64, CouplingError> {
        let mut sums = [0.0; 2];
        for (i, link) in self.links[weld.links.clone()].iter().enumerate() {
            let patch = self.patch(&link.face, 0)?;
            sums[i % 2] += link.zone.map_or(0.0, |z| z.element_size(&patch));
        }
        Ok(sums[0].max(sums[1]) / weld.joints.len().max(1) as f64)
    }

    fn next_parts(&self) -> [usize; 2] {
        [self.joints.len(), self.links.len()]
    }

    fn parts_since(&self, [joints, links]: [usize; 2]) -> WeldParts {
        WeldParts {
            joints: joints..self.joints.len(),
            links: links..self.links.len(),
        }
    }

    /// Joins what of two faces lies in `zone` by `joint`, between a new point
    /// on either.
    fn join_faces(
        &mut self,
        mut joint: PointJoint,
        faces: &[FaceRef; 2],
        zone: Zone,
    ) -> Result<(), CouplingError> {
        let mut ends = [0; 2];
        for (end, face) in ends.iter_mut().zip(faces) {
            *end = self.point(Point::new(joint.name.clone(), joint.at));
            let link = Link {
                name: joint.name.clone(),
                point: *end,
                face: face.clone(),
                kind: LinkKind::Spreading,
                zone: Some(zone),
            };
            if self.linked_area(&link)? <= 0.0 {
                return Err(CouplingError::NotTouching(joint.name));
            }
            self.links.push(link);
        }
        joint.from = ends[0];
        joint.to = Some(ends[1]);
        self.joints.push(joint);
        Ok(())
    }
}

/// The pieces of a seam along the line `path`, none longer than `longest`.
/// `normal` gives the direction out of the first face at a place, `lift` how
/// far the middle of the throat lies from the line there.
pub fn seam_pieces(
    path: &[V3],
    longest: f64,
    normal: impl Fn(V3) -> V3,
    lift: impl Fn(V3) -> V3,
) -> Vec<SeamPiece> {
    let mut out = Vec::new();
    for ends in path.windows(2) {
        let line = sub(ends[1], ends[0]);
        let length = norm(line);
        if !(length > 0.0 && longest > 0.0) {
            continue;
        }
        let count = (length / longest).ceil().max(1.0) as usize;
        for i in 0..count {
            let part = (i as f64 + 0.5) / count as f64;
            let at = [0, 1, 2].map(|k| ends[0][k] + part * line[k]);
            let lifted = lift(at);
            out.push(SeamPiece {
                at: [0, 1, 2].map(|k| at[k] + lifted[k]),
                along: line.map(|x| x / length),
                normal: normal(at),
                length: length / count as f64,
            });
        }
    }
    out
}

/// What passes through a piece for each mm of its length, on the first body
/// in the space, and the moment about the seam.
pub fn piece_forces(joint: &PointJoint, got: &PointJointForces, length: f64) -> (V3, f64) {
    let mut force = [0.0; 3];
    for (axis, f) in joint.axes.iter().zip(got.force) {
        for k in 0..3 {
            force[k] += f / length * axis[k];
        }
    }
    (force, got.force[3] / length)
}
