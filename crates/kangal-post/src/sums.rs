// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sums over element faces, a section or nodes: force, moment, flow, integral
//! and average.

use std::collections::BTreeSet;

use glam::DVec3;
use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::{Location, ResultField, Shear};
use crate::measure::Measure;
use crate::model::Model;
use crate::quadrature::triangle_points;
use crate::section::Section;
use crate::tensor::matrix;

/// What a sum runs over.
#[derive(Clone, Copy, Debug)]
pub enum Region<'a> {
    /// Element faces, looking out of their elements; a face named twice
    /// counts once. Faces must lie on one side only.
    Faces(&'a [(u32, u8)]),
    /// A section, looking along the plane's normal.
    Section(&'a Section),
}

/// A force and its moment about a point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Resultant {
    pub force: DVec3,
    pub moment: DVec3,
    /// The point the moment is about.
    pub about: DVec3,
}

/// The integral of a quantity over an area.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Integral {
    pub area: f64,
    pub integral: f64,
    pub average: f64,
}

/// Calls `f` with element, natural coordinates, place and area vector of every
/// integration point.
fn visit(
    model: &Model,
    region: Region,
    mut f: impl FnMut(u32, DVec3, DVec3, DVec3),
) -> Result<(), PostError> {
    match region {
        Region::Faces(faces) => {
            for (element, face) in model.check_faces(faces)? {
                for (u, v, w) in triangle_points() {
                    // A face with four sides is two triangles.
                    let other = [1.0 - u, 1.0 - v];
                    let second = model.is_square((element, face)).then_some(other);
                    for [u, v] in std::iter::once([u, v]).chain(second) {
                        let (natural, point, area) = model.face_point((element, face), u, v);
                        f(element, natural, point, w * area);
                    }
                }
            }
        }
        Region::Section(section) => {
            let triangles = &section.sheet().triangles;
            if triangles.is_empty() {
                return Err(PostError::Input("The plane does not cut the solid"));
            }
            model.check_elements(triangles.iter().map(|t| t.element))?;
            for t in triangles {
                let area = 2.0 * t.area_vector();
                let between = |[a, b, c]: [DVec3; 3], u, v| a + u * (b - a) + v * (c - a);
                for (u, v, w) in triangle_points() {
                    let point = between(t.corners.map(|c| c.point), u, v);
                    let guess = between(t.corners.map(|c| c.natural), u, v);
                    // In a curved element the straight guess is a little off.
                    let natural = model.natural_at(t.element, point, guess).unwrap_or(guess);
                    f(t.element, natural, point, w * area);
                }
            }
        }
    }
    Ok(())
}

/// Integral and average of a quantity over the area.
pub fn integral(
    model: &Model,
    region: Region,
    field: &ResultField,
    measure: impl Into<Measure>,
) -> Result<Integral, PostError> {
    let measure = measure.into();
    measure.check(model, field)?;
    let (mut area, mut sum) = (0.0, 0.0);
    visit(model, region, |element, natural, point, da| {
        let da = da.length();
        area += da;
        sum += da * measure.at(model, field, element, natural, point);
    })?;
    if area <= 0.0 {
        return Err(PostError::Input("The area is zero"));
    }
    Ok(Integral {
        area,
        integral: sum,
        average: sum / area,
    })
}

fn check_point(about: DVec3) -> Result<(), PostError> {
    if about.is_finite() {
        Ok(())
    } else {
        Err(PostError::Input("The point of the moment is not a number"))
    }
}

/// Force and moment of a stress over the area: what the material on the side
/// the area looks to exerts on the material behind it. On a section that is
/// the internal force; on outer faces, the load applied there.
pub fn resultant(
    model: &Model,
    region: Region,
    stress: &ResultField,
    about: DVec3,
) -> Result<Resultant, PostError> {
    stress.check(model)?;
    check_point(about)?;
    if stress.kind() != FieldKind::Tensor || stress.info().shear != Shear::Tensor {
        return Err(PostError::Measure {
            field: stress.name().into(),
            reason: "a force over an area needs a stress",
        });
    }
    let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
    visit(model, region, |element, natural, point, da| {
        let part = matrix(&stress.at(model, element, natural), Shear::Tensor) * da;
        force += part;
        moment += (point - about).cross(part);
    })?;
    Ok(Resultant {
        force,
        moment,
        about,
    })
}

/// What a vector field carries through the area, positive to the side it looks
/// to: the heat flow of a heat flux.
pub fn flux(model: &Model, region: Region, field: &ResultField) -> Result<f64, PostError> {
    field.check(model)?;
    if field.kind() != FieldKind::Vector {
        return Err(PostError::Measure {
            field: field.name().into(),
            reason: "a flow through an area needs a vector",
        });
    }
    let mut sum = 0.0;
    visit(model, region, |element, natural, _, da| {
        let v = field.at(model, element, natural);
        sum += DVec3::new(v[0], v[1], v[2]).dot(da);
    })?;
    Ok(sum)
}

/// Sum of forces given at nodes, such as reactions, and their moment. A node
/// named twice counts once.
pub fn nodal_resultant(
    model: &Model,
    forces: &ResultField,
    nodes: &[u32],
    about: DVec3,
) -> Result<Resultant, PostError> {
    forces.check(model)?;
    check_point(about)?;
    if forces.kind() != FieldKind::Vector || forces.location() != Location::Node {
        return Err(PostError::Measure {
            field: forces.name().into(),
            reason: "forces at nodes are vectors at nodes",
        });
    }
    let nodes: BTreeSet<u32> = nodes.iter().copied().collect();
    if nodes
        .last()
        .is_none_or(|&n| n as usize >= model.node_count())
    {
        return Err(PostError::Input("The nodes are not on the mesh"));
    }
    let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
    for node in nodes {
        let v = forces.entry(node as usize);
        let part = DVec3::new(v[0], v[1], v[2]);
        force += part;
        moment += (model.node(node) - about).cross(part);
    }
    Ok(Resultant {
        force,
        moment,
        about,
    })
}
