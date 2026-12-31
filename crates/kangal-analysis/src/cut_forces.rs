// SPDX-License-Identifier: AGPL-3.0-or-later
//! Force and moment through a cut of a solved body: the forces at the nodes
//! beside the plane where they follow from what is kept, else its stress
//! summed over the plane (docs/design/analysis-cut-forces.md).

use crate::cut_nodes::Solution;
use crate::{AnalysisError, FreeStrain, Material, Reader, VolumePull};
use glam::DVec3;
use kangal_field::FieldKind;
use kangal_post::{
    resultant, FieldInfo, Location, Model, Plane, PostError, Region, ResultField, Section,
};

/// The solution of one body, ready to be cut in many places.
#[derive(Debug)]
pub struct CutStress<'a> {
    model: &'a Model,
    stress: ResultField,
    /// `None`: only the stress is known.
    solution: Option<Solution>,
}

/// A part of a cut that hangs together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPiece {
    /// mm².
    pub area: f64,
    /// Of the area.
    pub middle: DVec3,
    /// What the material the plane looks to does to the material behind it,
    /// N: along the normal is a pull.
    pub force: DVec3,
    /// Of the same, about `middle`, N·mm.
    pub moment: DVec3,
    /// How far the point of the plane is from it, mm.
    pub away: f64,
    /// The same two by the stress summed over the plane, when `force` and
    /// `moment` are those of the nodes.
    pub by_stress: Option<[DVec3; 2]>,
    /// The plane runs along the outside of the body, which lies in front of
    /// it: nothing of the body is behind.
    pub in_front: bool,
}

impl Reader {
    /// `stress` at the nodes, MPa: xx, yy, zz, yz, xz, xy.
    pub fn cuts(&self, stress: &[[f64; 6]]) -> Result<CutStress<'_>, PostError> {
        let stress = ResultField::new(
            &self.0,
            FieldInfo::default(),
            Location::Node,
            FieldKind::Tensor,
            stress.iter().flatten().copied().collect(),
        )?;
        Ok(CutStress {
            model: &self.0,
            stress,
            solution: None,
        })
    }
}

impl CutStress<'_> {
    /// With the linear solution the stress is of, so that the cuts are told
    /// by the forces at the nodes. `free`: the strain the material takes
    /// without stress; `pull`: what pulls at the volume.
    pub fn with_solution(
        mut self,
        displacement: &[DVec3],
        material: Material,
        free: FreeStrain,
        pull: VolumePull,
    ) -> Result<Self, AnalysisError> {
        let mesh = self.model.mesh();
        self.solution = Some(Solution::new(mesh, displacement, material, free, pull)?);
        Ok(self)
    }

    /// The pieces the plane through `point` cuts; none beside the body.
    pub fn at(&self, point: DVec3, normal: DVec3) -> Result<Vec<CutPiece>, AnalysisError> {
        let read = |_: PostError| AnalysisError::BadInput("the plane of a cut");
        let plane = Plane::new(point, normal).map_err(read)?;
        // A piece without an area is a plane that only touches.
        let pieces: Vec<(Section, DVec3)> = Section::new(self.model, plane)
            .pieces()
            .into_iter()
            .filter_map(|p| p.middle().map(|m| (p, m)))
            .collect();
        let by_nodes = match &self.solution {
            Some(own) if !pieces.is_empty() => {
                let areas: Vec<(&Section, f64)> =
                    pieces.iter().map(|p| (&p.0, p.0.sheet().area())).collect();
                Some(own.through(self.model.mesh(), plane, self.model.size(), &areas)?)
            }
            _ => None,
        };
        let mut out = Vec::with_capacity(pieces.len());
        for (i, (piece, middle)) in pieces.into_iter().enumerate() {
            let sum = resultant(self.model, Region::Section(&piece), &self.stress, middle);
            let sum = sum.map_err(read)?;
            let nodes = by_nodes.as_ref().map(|all| {
                let [force, about_origin] = all[i];
                [force, about_origin - middle.cross(force)]
            });
            let [force, moment] = nodes.unwrap_or([sum.force, sum.moment]);
            out.push(CutPiece {
                area: piece.sheet().area(),
                middle,
                force,
                moment,
                away: piece.distance(point),
                by_stress: nodes.map(|_| [sum.force, sum.moment]),
                in_front: self.is_in_front(&piece, plane),
            });
        }
        Ok(out)
    }

    fn is_in_front(&self, piece: &Section, plane: Plane) -> bool {
        let edge = 1e-10 * self.model.size();
        let of = |e: u32| self.model.element(e).iter().map(|n| self.model.node(*n));
        let mut nodes = piece.sheet().elements().flat_map(of);
        nodes.all(|p| plane.height(p) >= -edge)
    }
}
