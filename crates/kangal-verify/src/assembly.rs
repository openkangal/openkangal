// SPDX-License-Identifier: AGPL-3.0-or-later
//! Problems of several bodies: the calls of `kangal_analysis::structure`, as
//! `engine.rs` has those of a single part (docs/design/verification.md).

use crate::engine::{unwatched, with_fields, Fields, DENSITY, KG_PER_M3, POISSON, YOUNG};
use crate::geometry::Part;
use crate::{Run, VerifyError};
use kangal_analysis::structure::{
    compute_buckling_on, compute_structure, compute_structure_modes, mesh_structure, Body,
    BodyFace, BucklingCase, BucklingResult, FaceJoint, Joint, JointKind, Load, Restraint, StartGap,
    Structure, StructureModes, StructureResult,
};
use kangal_analysis::{Hold, Material, MeshSpec};
use kangal_kernel::brep::FaceId;

pub const STEEL: Material = Material {
    young: YOUNG,
    poisson: POISSON,
};

/// Bodies, joints and restraints of a problem.
#[derive(Default)]
pub struct Assembly<'a> {
    pub inner: Structure<'a>,
}

/// A face of a body, by the number of the body.
pub fn on(body: usize, face: FaceId) -> BodyFace {
    BodyFace { body, face }
}

impl<'a> Assembly<'a> {
    /// Adds a body and gives its number.
    pub fn body(&mut self, name: &str, part: &'a Part, material: Material, size: f64) -> usize {
        self.inner.bodies.push(Body {
            name: name.into(),
            solid: &part.solid,
            material,
            by_place: None,
            density: Some(DENSITY * KG_PER_M3),
            expansion: None,
            mesh: MeshSpec::of_size(size),
        });
        self.inner.bodies.len() - 1
    }

    pub fn hold(&mut self, hold: Hold, faces: Vec<BodyFace>) {
        self.inner.restraints.push(Restraint {
            hold,
            faces,
            narrow: Vec::new(),
        });
    }

    /// Joins faces of two bodies.
    pub fn join(&mut self, faces: [BodyFace; 2], behaviour: FaceJoint, start: StartGap) {
        self.join_within(faces, behaviour, start, None);
    }

    /// The same for faces up to `reach` apart.
    pub fn join_within(
        &mut self,
        [first, second]: [BodyFace; 2],
        behaviour: FaceJoint,
        start: StartGap,
        reach: Option<f64>,
    ) {
        self.inner.joints.push(Joint {
            name: "Joint".into(),
            kind: JointKind::Faces {
                first: vec![first],
                second: vec![second],
                behaviour,
                start,
                reach,
            },
        });
    }

    pub fn solve(&self, loads: &[Load]) -> Result<(StructureResult, Fields), VerifyError> {
        let result = unwatched(|w| compute_structure(&self.inner, loads, w))?;
        let (_, fields) = with_fields(result.field.clone());
        Ok((result, fields))
    }

    pub fn modes(&self, count: usize) -> Result<StructureModes, VerifyError> {
        Ok(unwatched(|w| {
            compute_structure_modes(&self.inner, count, w)
        })?)
    }

    /// The lowest load factors of `loads`.
    pub fn buckling(&self, loads: Vec<Load>, count: usize) -> Result<BucklingResult, VerifyError> {
        let case = BucklingCase {
            growing: loads,
            positive: count,
            ..BucklingCase::default()
        };
        Ok(unwatched(|w| {
            let meshed = mesh_structure(&self.inner, w)?;
            compute_buckling_on(&self.inner, &meshed.iter().collect::<Vec<_>>(), &case, w)
        })?)
    }
}

/// The run of a frequency problem.
pub fn run_of(modes: &StructureModes, values: Vec<f64>) -> Run {
    Run {
        elements: modes.field.elements,
        nodes: modes.field.nodes.len(),
        values,
    }
}
