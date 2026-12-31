// SPDX-License-Identifier: AGPL-3.0-or-later
//! What pictures take from the meshes of the solved bodies: their inside
//! where they are cut, and the stress of single elements
//! (docs/design/analysis-results-kept.md, "Several bodies"). Each body is
//! read on its own mesh with its own material, so nothing is averaged from
//! one to the next.

use super::solved::{Part, Solved};
use super::surface::Surface;
use super::values::Values;
use crate::analysis::{ItemId, Shown};
use crate::analysis_fields::{face_order, Skin, Step};
use crate::material::Material;
use crate::units::Quantity;
use glam::DVec3;
use kangal_analysis::{
    AnalysisError, Between, CornerStress, Cut, CutStress, FreeStrain, Judged, Meshed, Reader,
    VolumePull,
};
use std::sync::Arc;

/// The mesh a body was computed on and what it is made of.
#[derive(Clone)]
pub(crate) struct Inside {
    pub(crate) meshed: Arc<Meshed>,
    elastic: kangal_analysis::Material,
    /// The strain the material takes without stress when it is evenly warmed.
    free_strain: f64,
    /// The stresses of its elements follow from what is kept.
    known: bool,
    /// What pulls at its volume, of a linear solution under loads that stand
    /// still; `None` of any other.
    pull: Option<VolumePull>,
}

/// Reads nodal results of the study in one body.
pub(crate) struct BodyReader {
    /// The number of its first node in the results.
    pub(crate) nodes: [usize; 2],
    pub(crate) yields: f64,
    pub(crate) reader: Reader,
}

impl Inside {
    /// Of a body of `material` that got `rise` K warmer.
    pub(crate) fn new(meshed: Arc<Meshed>, material: &Material, rise: f64) -> Inside {
        Inside {
            meshed,
            elastic: kangal_analysis::Material {
                young: material.young_modulus,
                poisson: material.poisson_ratio,
            },
            free_strain: rise * material.thermal_expansion,
            known: true,
            pull: None,
        }
    }

    /// The same of a linear solution under loads that stand still, `pull`
    /// among them.
    pub(crate) fn standing(self, pull: VolumePull) -> Inside {
        Inside {
            pull: Some(pull),
            ..self
        }
    }

    /// `cuts` with what tells the forces at the nodes, where it is known.
    pub(crate) fn balanced<'a>(
        &self,
        part: &Part,
        step: &Step,
        cuts: CutStress<'a>,
    ) -> Result<CutStress<'a>, AnalysisError> {
        let moved = step.displacement.get(part.nodes[0]..part.nodes[1]);
        let (true, Some(pull), Some(moved)) = (self.known, self.pull, moved) else {
            return Ok(cuts);
        };
        let warm = self.strain_at_nodes(part, step);
        let free = self.free(warm.as_deref());
        cuts.with_solution(moved, self.elastic, free, pull)
    }

    /// The same where only the mean stresses kept with the solution are known.
    pub(crate) fn with_means_alone(self) -> Inside {
        Inside {
            known: false,
            ..self
        }
    }

    /// Young's modulus, MPa, and Poisson's ratio of its material.
    pub(super) fn stiffness(&self) -> [f64; 2] {
        [self.elastic.young, self.elastic.poisson]
    }

    /// The strain at the nodes of `part` in `step` its material takes without
    /// stress; `None` when it is the same everywhere.
    fn strain_at_nodes(&self, part: &Part, step: &Step) -> Option<Vec<f64>> {
        let own = step.free_strain.get(part.nodes[0]..part.nodes[1])?;
        Some(own.iter().map(|e| e + self.free_strain).collect())
    }

    fn free<'a>(&self, at_nodes: Option<&'a [f64]>) -> FreeStrain<'a> {
        at_nodes.map_or(FreeStrain::Even(self.free_strain), FreeStrain::AtNodes)
    }

    /// The solution `step` of the body, which is `part`, judged on its mesh.
    pub(crate) fn judge(&self, part: &Part, step: &Step) -> Option<Judged> {
        if !self.known {
            return None;
        }
        let moved = step.displacement.get(part.nodes[0]..part.nodes[1])?;
        let warm = self.strain_at_nodes(part, step);
        let free = self.free(warm.as_deref());
        self.meshed.judge(moved, self.elastic, free).ok()
    }

    /// The stresses of the elements at the corners of the triangles of
    /// `part`, in the order they have in `skin`.
    fn corner_stress(&self, part: &Part, skin: &Skin, step: &Step) -> Option<Vec<CornerStress>> {
        if !self.known {
            return None;
        }
        let moved = step.displacement.get(part.nodes[0]..part.nodes[1])?;
        let warm = self.strain_at_nodes(part, step);
        let free = self.free(warm.as_deref());
        let all = self.meshed.skin_stress(moved, self.elastic, free).ok()?;
        if all.len() != part.skin[1] - part.skin[0] {
            return None;
        }
        // Where its faces are not known, it has the order of the solver.
        if skin.faces.is_empty() {
            return Some(all);
        }
        let order = face_order(&self.meshed.skin_faces(), skin.parabolic);
        Some(order.into_iter().map(|t| all[t]).collect())
    }
}

/// The displacement and the value of each node of `part`, as the cuts take
/// them.
fn nodal_results(part: &Part, step: &Step, values: Option<&Values>) -> Option<Vec<Vec<f64>>> {
    let nodes = part.nodes[0]..part.nodes[1];
    let mut out: Vec<Vec<f64>> = if step.displacement.is_empty() {
        vec![vec![0.0; nodes.len()]; 3]
    } else {
        let moved = step.displacement.get(nodes.clone())?;
        let along = (0..3).map(|k| moved.iter().map(|d| d[k]).collect());
        along.collect()
    };
    if let Some(v) = values {
        out.push(v.on_nodes.get(nodes)?.to_vec());
    }
    Some(out)
}

impl Solved {
    /// The stresses of each skin triangle's own element at its corners;
    /// `None` while a mesh is missing.
    pub(super) fn corner_stress(&self, step: &Step) -> Option<Vec<CornerStress>> {
        // They are worked out as those of an elastic body.
        if !step.plastic_strain.is_empty() || !step.creep_strain.is_empty() {
            return None;
        }
        let skin = &self.fields.skin;
        let mut out = Vec::with_capacity(skin.triangles.len());
        for part in &self.parts {
            out.extend(part.inside.as_ref()?.corner_stress(part, skin, step)?);
        }
        (out.len() == skin.triangles.len() && !step.stress.is_empty()).then_some(out)
    }

    /// How values run between the nodes, `warmth` when they are temperatures.
    fn between(&self, warmth: bool) -> Between {
        match warmth && self.fields.is_heat_over_time() {
            true => Between::Pieces,
            false => Between::Elements,
        }
    }

    /// The bodies `shown` each cut by `how`, put together; `None` while the
    /// mesh of one is missing.
    fn each_cut(
        &self,
        shown: &[ItemId],
        step: &Step,
        values: Option<&Values>,
        how: &dyn Fn(&Part, &Meshed, &[Vec<f64>]) -> Option<Cut>,
    ) -> Option<Surface> {
        let mut out = Surface::default();
        for part in self.parts.iter().filter(|p| p.is_among(shown)) {
            let results = nodal_results(part, step, values)?;
            let cut = how(part, &part.inside.as_ref()?.meshed, &results)?;
            out.append(Surface::of_cut(cut, values.is_some()));
        }
        Some(out)
    }

    /// What of the bodies `shown` lies behind the plane through `point`,
    /// with their inside where it cuts them.
    pub(super) fn behind(
        &self,
        shown: &[ItemId],
        step: &Step,
        values: Option<&Values>,
        [point, normal]: [DVec3; 2],
    ) -> Option<Surface> {
        let between = values.map_or(Between::Elements, |v| {
            self.between(v.what == Quantity::Temperature)
        });
        self.each_cut(shown, step, values, &|_, meshed, results| {
            kangal_analysis::cut(meshed, point, normal, results, between).ok()
        })
    }

    /// The surface in the bodies `shown` where the value is `level`.
    pub(super) fn level(
        &self,
        shown: &[ItemId],
        step: &Step,
        values: &Values,
        level: f64,
    ) -> Option<Surface> {
        let between = self.between(values.what == Quantity::Temperature);
        self.each_cut(shown, step, Some(values), &|part, meshed, results| {
            let own = values.on_nodes.get(part.nodes[0]..part.nodes[1])?;
            kangal_analysis::level_surface(meshed, own, level, results, between).ok()
        })
    }

    /// Readers of all bodies for `shown`; `None` while a mesh is missing.
    pub(crate) fn readers(&self, shown: Shown) -> Option<Vec<BodyReader>> {
        let between = self.between(shown == Shown::Temperature);
        let of = |p: &Part| {
            Some(BodyReader {
                nodes: p.nodes,
                yields: p.yields,
                reader: p.inside.as_ref()?.meshed.reader_between(between).ok()?,
            })
        };
        let all: Vec<_> = self.parts.iter().map(of).collect::<Option<_>>()?;
        (!all.is_empty()).then_some(all)
    }
}

#[cfg(test)]
#[path = "inside_tests.rs"]
mod tests;
