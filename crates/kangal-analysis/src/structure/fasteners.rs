// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds, connectors and struts as connections of the element layer, and
//! what they carry (docs/design/analysis-bodies.md, "Welds and connectors").

use super::check::refuse;
use super::faces::Group;
use super::fastener::{
    Connector, ConnectorResult, Motion, Strut, Weld, WeldPiece, WeldResult, WeldShape,
};
use super::joints::{coupling_error, linked, middle, Parts, Sides};
use super::{BodyFace, Joint, Structure};
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::coupling::{
    averaged_bending, piece_forces, seam_pieces, LinkKind, Model, PointJoint, PointJointForces,
    Seam, SeamPiece, SpotWeld, Zone,
};
use std::ops::Range;

/// The leg of a fillet over its throat.
const LEG: f64 = std::f64::consts::SQRT_2;
/// A connector is not farther from its faces than this many times their size.
const FAR: f64 = 100.0;
/// How far from the middle of its throat a fillet holds on to the faces, in
/// legs: just the whole width of the leg.
const REACH: f64 = 0.8;
/// The same for a butt weld, in throats.
const HALF: f64 = 0.55;
/// The plates of a butt weld are often drawn up to its middle. For the
/// equations it still gives way a little, like a strip as high as this part
/// of its throat.
const THIN: f64 = 0.1;
/// A piece of a seam is no longer than this many throats; the pieces of a
/// short seam are shorter.
const PIECE: f64 = 4.0;
const LEAST_PIECES: f64 = 8.0;

/// The joints of the element layer a weld is made of.
#[derive(Clone, Debug)]
pub(super) struct WeldParts {
    pub joints: Range<usize>,
    /// None for spots.
    pub pieces: Vec<SeamPiece>,
    /// The size of the elements beside a seam.
    pub element: f64,
}

pub(super) fn add_weld(
    structure: &Structure,
    joint: &Joint,
    weld: &Weld,
    sides: &Sides,
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let refused = |e| coupling_error(&joint.name, e);
    let faces = [sides[0][0].at.clone(), sides[1][0].at.clone()];
    let material = kangal_fe::Material {
        e: weld.material.young,
        nu: weld.material.poisson,
    };
    let normals = |side: usize, p: DVec3| normal_near(structure, &weld.ends[side], p);
    let seam = |path: &[DVec3],
                throat: f64,
                normal: &dyn Fn(DVec3) -> DVec3,
                lift: &dyn Fn(DVec3) -> DVec3,
                [height, width]: [f64; 2]| {
        let length: f64 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let points: Vec<[f64; 3]> = path.iter().map(|p| p.to_array()).collect();
        let pieces = seam_pieces(
            &points,
            (PIECE * throat).min(length / LEAST_PIECES),
            |p| normal(p.into()).into(),
            |p| lift(p.into()).into(),
        );
        Seam {
            name: joint.name.clone(),
            faces: faces.clone(),
            pieces,
            throat,
            height,
            width,
            material,
        }
    };
    let made = match &weld.shape {
        WeldShape::Fillet { path, throat } => {
            let leg = LEG * throat;
            // The middle of the throat, half its height out of the corner.
            let lift = |p| {
                let out: DVec3 = normals(0, p) + normals(1, p);
                0.5 * throat * out.normalize_or_zero()
            };
            let sizes = [*throat, REACH * leg];
            let mut made = seam(path, *throat, &|p| normals(0, p), &lift, sizes);
            for piece in &mut made.pieces {
                let at = DVec3::from(piece.at);
                let across = DVec3::from(piece.along).cross(normals(0, at));
                // The normal of the part welded on points away from it.
                if across.dot(normals(1, at)) > 0.0 {
                    piece.along = piece.along.map(|x| -x);
                }
            }
            made
        }
        WeldShape::Butt { path, throat, out } => {
            // The ends of the plates, which the weld fills.
            let apart = |p: &DVec3| -> f64 {
                let ends = weld.ends.iter();
                ends.map(|faces| nearest(structure, faces, *p).0).sum()
            };
            let open = path.iter().map(apart).fold(THIN * throat, f64::max);
            let sizes = [open, HALF * throat];
            seam(
                path,
                *throat,
                &|p| out_at(path, out, p),
                &|_| DVec3::ZERO,
                sizes,
            )
        }
        WeldShape::Spots { places, diameter } => {
            return add_spots(structure, joint, weld, faces, (places, *diameter), model)
        }
    };
    let parts = model.add_seam(&made).map_err(refused)?;
    Ok(Parts::Weld(WeldParts {
        element: model.elements_beside(&parts).map_err(refused)?,
        joints: parts.joints,
        pieces: made.pieces,
    }))
}

fn add_spots(
    structure: &Structure,
    joint: &Joint,
    weld: &Weld,
    faces: [kangal_fe::coupling::FaceRef; 2],
    (places, diameter): (&[DVec3], f64),
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let first = model.joints.len();
    for (i, at) in places.iter().enumerate() {
        let spot = SpotWeld {
            name: format!("{}, spot {}", joint.name, i + 1),
            faces: faces.clone(),
            at: at.to_array(),
            normal: normal_near(structure, &weld.ends[0], *at).into(),
            diameter,
            // The sheets themselves are meshed: only the heat of the nugget
            // between their faces is left, about a third of its diameter.
            height: diameter / 3.0,
            material: kangal_fe::Material {
                e: weld.material.young,
                nu: weld.material.poisson,
            },
        };
        (model.add_spot(&spot)).map_err(|e| coupling_error(&joint.name, e))?;
    }
    Ok(Parts::Weld(WeldParts {
        joints: first..model.joints.len(),
        pieces: Vec::new(),
        element: 0.0,
    }))
}

/// The direction out of the plates at `p`, between those of the two ends of
/// the piece of the path it lies on.
fn out_at(path: &[DVec3], out: &[DVec3], p: DVec3) -> DVec3 {
    let on = |(w, o): (&[DVec3], &[DVec3])| {
        let step = w[1] - w[0];
        let part = (p - w[0]).dot(step) / step.length_squared().max(f64::MIN_POSITIVE);
        let part = part.clamp(0.0, 1.0);
        let off = (w[0] + part * step).distance(p);
        (off, o[0].lerp(o[1], part))
    };
    let all = path.windows(2).zip(out.windows(2)).map(on);
    let nearest = all.min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.map_or(DVec3::Z, |n| n.1.normalize_or(DVec3::Z))
}

/// The normal out of the body at the place of `faces` nearest to `p`.
fn normal_near(structure: &Structure, faces: &[BodyFace], p: DVec3) -> DVec3 {
    nearest(structure, faces, p).1
}

/// How far the nearest of `faces` lies from `p`, and its normal there.
fn nearest(structure: &Structure, faces: &[BodyFace], p: DVec3) -> (f64, DVec3) {
    let at = |f: &BodyFace| {
        let face = &structure.bodies[f.body].solid.faces[f.face];
        let uv = face.surface.project(p);
        (face.surface.eval(uv).distance(p), face.normal(uv))
    };
    let all = faces.iter().map(at);
    let nearest = all.min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.unwrap_or((0.0, DVec3::Z))
}

/// The point of `connector` at `place`, linked to what of `at` lies in
/// `zone`.
fn hold_on(
    model: &mut Model,
    joint: &Joint,
    connector: &Connector,
    (place, zone): (DVec3, Option<Zone>),
    at: &Group,
) -> Result<usize, AnalysisError> {
    let refused = |e| coupling_error(&joint.name, e);
    let (point, link) = linked(model, &joint.name, place, at, zone);
    if connector.rigid {
        model.links[link].kind = LinkKind::Rigid;
    }
    if let Some(within) = connector.within {
        let area = model.linked_area(&model.links[link]);
        if !(area.map_err(refused)? > 0.0) {
            return Err(refuse(format!(
                "{}: nothing of its faces lies within {within:.1} mm of the line through its point",
                joint.name
            )));
        }
    }
    let own = (model.linked_corners(&model.links[link])).map_err(refused)?;
    let mesh = &model.bodies[at.body].mesh;
    let middle = middle(mesh, &at.faces)?;
    let off = |n: &u32| DVec3::from(mesh.nodes[*n as usize]).distance(middle);
    let size = own.iter().map(off).fold(0.0, kangal_field::larger);
    if place.distance(middle) > FAR * size {
        return Err(refuse(format!(
            "{}: its point is {:.0} mm away from faces of {:.1} mm: farther than {FAR} times their \
             size the numbers lose their meaning. Take a nearer point, and the moment the \
             distance makes with it",
            joint.name,
            place.distance(middle),
            2.0 * size
        )));
    }
    Ok(point)
}

pub(super) fn add_connector(
    joint: &Joint,
    connector: &Connector,
    sides: &Sides,
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let mut middles = Vec::new();
    for at in sides.iter().flatten() {
        middles.push(middle(&model.bodies[at.body].mesh, &at.faces)?);
    }
    let mean = middles.iter().sum::<DVec3>() / middles.len() as f64;
    let place = connector.at.unwrap_or(mean);
    let axes = connector.axes();
    let axes = axes.ok_or_else(|| refuse(format!("{}: its axis has no direction", joint.name)))?;
    let zone = connector.within.map(|radius| Zone {
        point: place.into(),
        axis: axes[2].into(),
        radius,
        reach: f64::INFINITY,
    });
    let from = hold_on(model, joint, connector, (place, zone), &sides[0][0])?;
    let to = (sides[1].first())
        .map(|at| hold_on(model, joint, connector, (place, zone), at))
        .transpose()?;
    let mut made = PointJoint::new(joint.name.clone(), from, to, place.into());
    made.axes = axes.map(|a| a.to_array());
    for (k, motion) in connector.motions.iter().enumerate() {
        match motion {
            Motion::Free => {}
            Motion::Held => made.held[k] = Some(0.0),
            Motion::Driven(by) => made.held[k] = Some(*by),
            Motion::Elastic(stiffness) => made.stiffness[k][k] = *stiffness,
        }
    }
    model.joints.push(made);
    Ok(Parts::Connector(model.joints.len() - 1))
}

pub(super) fn add_strut(
    joint: &Joint,
    strut: &Strut,
    sides: &Sides,
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let mut ends = [0; 2];
    for (end, side) in ends.iter_mut().zip(sides) {
        let at = &side[0];
        let place = middle(&model.bodies[at.body].mesh, &at.faces)?;
        *end = linked(model, &joint.name, place, at, None).0;
    }
    let (points, name) = (&model.points, &joint.name);
    let made = PointJoint::spring(name, ends, points, strut.stiffness, strut.tension);
    let made = made.ok_or_else(|| refuse(format!("{name}: its two ends lie at one place")))?;
    model.joints.push(made);
    Ok(Parts::Connector(model.joints.len() - 1))
}

/// What passes through each piece of a weld. `carried`: the forces of all
/// joints of `model`.
pub(super) fn weld_result(
    number: usize,
    parts: &WeldParts,
    model: &Model,
    carried: &[PointJointForces],
) -> WeldResult {
    let of = |(i, joint): (usize, usize)| {
        let (own, got) = (&model.joints[joint], &carried[joint]);
        let axes = own.axes.map(DVec3::from);
        match parts.pieces.get(i) {
            Some(piece) => {
                let (force, bending) = piece_forces(own, got, piece.length);
                WeldPiece {
                    at: own.at.into(),
                    along: axes[0],
                    normal: axes[2],
                    length: piece.length,
                    force: force.into(),
                    bending,
                }
            }
            // A spot has its first axis across the sheets.
            None => WeldPiece {
                at: own.at.into(),
                along: axes[1],
                normal: axes[0],
                length: 0.0,
                force: (0..3).map(|k| got.force[k] * axes[k]).sum(),
                bending: got.force[4].hypot(got.force[5]),
            },
        }
    };
    let mut pieces: Vec<WeldPiece> = parts.joints.clone().enumerate().map(of).collect();
    if !parts.pieces.is_empty() {
        let raw: Vec<f64> = pieces.iter().map(|p| p.bending).collect();
        let even = averaged_bending(&parts.pieces, &raw, parts.element);
        pieces.iter_mut().zip(even).for_each(|(p, b)| p.bending = b);
    }
    WeldResult {
        joint: number,
        averaged_over: (!parts.pieces.is_empty()).then_some(2.0 * parts.element),
        pieces,
    }
}

pub(super) fn connector_result(
    number: usize,
    joint: usize,
    model: &Model,
    carried: &[PointJointForces],
) -> ConnectorResult {
    let (own, got) = (&model.joints[joint], &carried[joint]);
    ConnectorResult {
        joint: number,
        at: own.at.into(),
        axes: own.axes.map(DVec3::from),
        motion: got.motion,
        force: got.force,
    }
}

/// Force and moment on the first side about the middle of the joints
/// `all`, and that middle.
pub(super) fn sum_of(
    all: impl Iterator<Item = usize> + Clone,
    model: &Model,
    carried: &[PointJointForces],
) -> (DVec3, DVec3, DVec3) {
    let place = |j: usize| DVec3::from(model.joints[j].at);
    let count = all.clone().count().max(1) as f64;
    let at = all.clone().map(place).sum::<DVec3>() / count;
    let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
    for j in all {
        let axes = model.joints[j].axes.map(DVec3::from);
        let got = &carried[j].force;
        let own: DVec3 = (0..3).map(|k| got[k] * axes[k]).sum();
        force += own;
        moment += (place(j) - at).cross(own);
        moment += (0..3).map(|k| got[3 + k] * axes[k]).sum::<DVec3>();
    }
    (force, moment, at)
}
