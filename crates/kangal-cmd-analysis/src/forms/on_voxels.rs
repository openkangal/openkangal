// SPDX-License-Identifier: AGPL-3.0-or-later
//! One body with its loads and supports, as the kinds that change its shape on
//! voxels take it: Optimise Shape, Even Out Stress and Improve Shape
//! (docs/design/optimise-shape.md).

use crate::analysis::{Load as Kept, Study, Support};
use crate::analysis_bodies::{face_among, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::loaded::single;
use crate::engines::Job;
use glam::DVec3;
use kangal_analysis::structure::{
    placed_actions, placed_holds, placed_loads, placed_masses, Body, BodyFace, Load, PlacedHold,
    PlacedLoad, Structure,
};
use kangal_analysis::{AnalysisError, Meshed, Stage, StaticCase, Watch};
use kangal_generate::{Space, SpaceError};
use kangal_implicit::BrepDistance;
use kangal_topology::elastic::{ElasticError, Force};
use kangal_topology::Drive;
use std::sync::Arc;

/// Voxels in the box around the body when no size is given: a few seconds a
/// round.
pub(super) const USUAL_VOXELS: f64 = 60_000.0;
/// More would need too much memory and time.
const MOST_VOXELS: f64 = 2_000_000.0;

pub(super) fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

pub(super) fn of_space(e: SpaceError) -> AnalysisError {
    match e {
        SpaceError::Stopped => AnalysisError::Stopped,
        e => refuse(e.to_string()),
    }
}

pub(super) fn of_elastic(e: ElasticError) -> AnalysisError {
    match e {
        ElasticError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Solve(e.to_string()),
    }
}

/// Says that `stage` begins; an error when the user stopped it.
pub(super) fn stage(watch: &mut Watch, stage: Stage) -> Result<(), AnalysisError> {
    match (watch.stage)(stage) {
        true => Ok(()),
        false => Err(AnalysisError::Stopped),
    }
}

/// The side of a voxel for a body in the box `bounds`, mm; `asked` 0: from
/// the size of the box, at most `coarsest`.
pub(super) fn cell(
    asked: f64,
    bounds: (DVec3, DVec3),
    coarsest: f64,
) -> Result<f64, AnalysisError> {
    let size = bounds.1 - bounds.0;
    let volume = size.element_product();
    if asked == 0.0 {
        // At least four across the thinnest side of the box.
        let even = (volume / USUAL_VOXELS).cbrt();
        let fine = (volume / MOST_VOXELS).cbrt();
        return Ok(even.min(size.min_element() / 4.0).min(coarsest).max(fine));
    }
    let count = (size / asked).ceil().element_product();
    if count > MOST_VOXELS {
        return Err(refuse(format!(
            "{:.1} million voxels are too many (at most {:.0} million): use a larger voxel",
            count / 1e6,
            MOST_VOXELS / 1e6
        )));
    }
    Ok(asked)
}

/// The names of the `count` loads the engine gets, when each stands for one of
/// the study.
fn names(study: &Study, count: usize) -> Vec<String> {
    let acting = (study.loads.iter()).filter(|l| !matches!(l.what, Kept::Form(_)));
    let own: Vec<String> = acting.map(|l| l.name.clone()).collect();
    match own.len() == count {
        true => own,
        false => (1..=count).map(|n| format!("Load {n}")).collect(),
    }
}

/// The body of a study with what holds and loads it.
pub(super) struct OneBody<'a> {
    structure: Structure<'a>,
    loads: Vec<Load>,
    /// The names of the loads, in their order.
    names: Vec<String>,
    /// The numbers of the faces some supports stand on.
    on: Box<dyn Fn(&[Support]) -> Vec<usize> + 'a>,
}

impl<'a> OneBody<'a> {
    /// The single `solid` of a part.
    pub(super) fn alone(job: &Job, solid: &'a Shape) -> Result<OneBody<'a>, AnalysisError> {
        let (structure, loads) = single(job, job.study, solid)?;
        Ok(OneBody {
            names: names(job.study, loads.len()),
            structure,
            loads,
            on: Box::new(|supports| faces(solid, supports)),
        })
    }

    /// The one body that takes part, with its mesh.
    pub(super) fn among(
        job: &Job<'a>,
        meshes: &mut BodyMeshes,
        watch: &mut Watch,
    ) -> Result<(OneBody<'a>, Arc<Meshed>), AnalysisError> {
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        if case.bodies.len() != 1 {
            return Err(refuse(
                "only one body can change its shape: leave the others out, or unite them in the part",
            ));
        }
        let mut loads = case.loads;
        // Forms that only mark faces come as a weight of nothing.
        loads.retain(|l| !matches!(l, Load::Gravity { pull } if *pull == DVec3::ZERO));
        let all = taking(job.a, job.source);
        let body = OneBody {
            names: names(job.study, loads.len()),
            structure: case.structure,
            loads,
            on: Box::new(move |supports| {
                let found = supports.iter().filter_map(|s| face_among(&all, s));
                found.map(|(_, face)| face).collect()
            }),
        };
        let made = meshes.make(job.a, job.study, None, watch)?;
        Ok((body, made[0].clone()))
    }

    pub(super) fn body(&self) -> &Body<'a> {
        &self.structure.bodies[0]
    }

    /// It as a static case of one part; else what of it none can have.
    pub(super) fn case(&self) -> Result<StaticCase<'a>, AnalysisError> {
        kangal_analysis::adjoint::alone(&self.structure, &self.loads)
    }

    pub(super) fn holds(&self) -> Result<Vec<PlacedHold>, AnalysisError> {
        placed_holds(&self.structure)
    }

    /// The faces of the loads `id` only this kind has, each with its settings.
    pub(super) fn marked<T>(
        &self,
        job: &Job,
        id: &str,
        of: impl Fn(Vec<usize>, &crate::analysis::Settings) -> T,
    ) -> Vec<T> {
        let one = |l: &crate::analysis::Item<Kept>| match &l.what {
            Kept::Form(f) if f.of.id == id => {
                let on = (self.on)(&job.a.with_groups(&l.supports, &l.groups));
                Some(of(on, &f.settings))
            }
            _ => None,
        };
        job.study.loads.iter().filter_map(one).collect()
    }

    /// The distance to the body, as `in0` of an expression.
    pub(super) fn solid(&self) -> Result<Arc<BrepDistance>, AnalysisError> {
        let solid = BrepDistance::new(crate::implicit::leaf_name(0), self.body().solid);
        Ok(Arc::new(solid.map_err(|e| refuse(e.to_string()))?))
    }

    /// The faces loads stand on, load by load.
    pub(super) fn loaded(&self, meshed: &Meshed) -> Result<Vec<Vec<usize>>, AnalysisError> {
        let placed = placed_loads(&self.structure, meshed, &self.loads)?;
        Ok(placed.into_iter().map(|l| l.faces).collect())
    }

    /// The faces what loads it or is carried stands on, also when the material
    /// itself is loaded.
    pub(super) fn stood_on(&self, meshed: &Meshed) -> Result<Vec<Vec<usize>>, AnalysisError> {
        let placed = placed_actions(&self.structure, meshed, &self.loads)?;
        let acting = placed.into_iter().flat_map(|a| a.on).map(|l| l.faces);
        let masses = self.structure.masses.iter();
        let carried = masses.map(|m| m.faces.iter().map(|f| f.face).collect());
        Ok(acting.chain(carried).collect())
    }

    /// One load carried to the grid.
    fn on_grid(&self, space: &Space, l: &PlacedLoad) -> Result<Vec<(usize, DVec3)>, AnalysisError> {
        if l.forces.is_empty() {
            return Ok(Vec::new());
        }
        // The nodes of the mesh stand farther apart than those of the grid.
        let reach = 1.5 * self.body().mesh.size;
        let force = space.force(&l.faces, &l.forces, reach);
        Ok(force.map_err(of_space)?.on)
    }

    /// The load cases with their names, what the mass of the material does
    /// included: all loads as one, or each its own.
    pub(super) fn cases(
        &self,
        space: &Space,
        meshed: &Meshed,
        together: bool,
    ) -> Result<Vec<(String, kangal_topology::Load)>, AnalysisError> {
        let per_volume = self.per_volume();
        let mut each = Vec::new();
        let placed = placed_actions(&self.structure, meshed, &self.loads)?;
        for (name, action) in self.names.iter().zip(&placed) {
            let mut on = Vec::new();
            for l in &action.on {
                on.extend(self.on_grid(space, l)?);
            }
            let drive = action.pull.map(|p| Drive {
                per_volume,
                even: p.even,
                about: p.about,
                speed: p.speed,
                gain: p.gain,
            });
            let still = |d: &Drive| [d.even, d.speed, d.gain] == [DVec3::ZERO; 3];
            let own: Vec<Drive> = drive.into_iter().filter(|d| !still(d)).collect();
            if !(on.is_empty() && own.is_empty()) {
                let force = Force { on };
                let load = kangal_topology::Load::new(force);
                each.push((name.clone(), kangal_topology::Load { own, ..load }));
            }
        }
        if each.is_empty() {
            return Err(refuse("every load is 0: give one of them a value"));
        }
        if together && each.len() > 1 {
            let mut all = kangal_topology::Load::new(Force::default());
            for (_, l) in each {
                all.force.on.extend(l.force.on);
                all.own.extend(l.own);
            }
            return Ok(vec![("all loads".into(), all)]);
        }
        Ok(each)
    }

    /// The mass of its material, t/mm³.
    pub(super) fn per_volume(&self) -> f64 {
        1e-12 * self.body().density.unwrap_or(0.0)
    }

    /// What it carries, t, spread over the nodes of the grid at its faces.
    pub(super) fn carried(&self, space: &Space) -> Result<Vec<(usize, f64)>, AnalysisError> {
        let mut out = Vec::new();
        for m in placed_masses(&self.structure)? {
            let nodes = space.nodes_at(&m.faces);
            if nodes.is_empty() {
                return Err(of_space(SpaceError::NoVoxelAt("a carried mass")));
            }
            let each = m.mass / nodes.len() as f64;
            out.extend(nodes.into_iter().map(|n| (n, each)));
        }
        Ok(out)
    }

    /// It for a study of heat, whose loads this case does not know: of the body
    /// only the shape counts.
    pub(super) fn for_heat(mut self) -> OneBody<'a> {
        self.loads.clear();
        self.names.clear();
        // The checks of a structure want a material that can bear something.
        self.structure.bodies[0].material = kangal_analysis::Material {
            young: 1.0,
            poisson: 0.0,
        };
        self
    }

    /// What `action` does on `faces`, on the nodes of the grid.
    pub(super) fn carried_over(
        &self,
        space: &Space,
        meshed: &Meshed,
        action: kangal_analysis::Action,
        faces: &[usize],
    ) -> Result<Vec<(usize, DVec3)>, AnalysisError> {
        let faces = faces.iter().map(|&face| BodyFace { body: 0, face });
        let load = Load::Faces {
            action,
            faces: faces.collect(),
        };
        let mut out = Vec::new();
        for l in placed_loads(&self.structure, meshed, &[load])? {
            out.extend(self.on_grid(space, &l)?);
        }
        Ok(out)
    }

    /// The faces a load of the study stands on.
    pub(super) fn faces_of(&self, job: &Job, l: &crate::analysis::Item<Kept>) -> Vec<usize> {
        (self.on)(&job.a.with_groups(&l.supports, &l.groups))
    }

    /// The load cases with their names: all loads as one, or each its own.
    pub(super) fn forces(
        &self,
        space: &Space,
        meshed: &Meshed,
        together: bool,
    ) -> Result<Vec<(String, Force)>, AnalysisError> {
        let placed = placed_loads(&self.structure, meshed, &self.loads)?;
        let mut each = Vec::new();
        for (name, l) in self.names.iter().zip(&placed) {
            let on = self.on_grid(space, l)?;
            if !on.is_empty() {
                each.push((name.clone(), Force { on }));
            }
        }
        if each.is_empty() {
            return Err(refuse("every load is 0: give one of them a value"));
        }
        if together && each.len() > 1 {
            let on = each.into_iter().flat_map(|(_, f)| f.on).collect();
            return Ok(vec![("all loads".into(), Force { on })]);
        }
        Ok(each)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: (DVec3, DVec3) = (DVec3::ZERO, DVec3::new(100.0, 40.0, 10.0));

    #[test]
    fn voxels_are_as_many_as_a_quick_run_takes() {
        let any = f64::INFINITY;
        let usual = cell(0.0, BOX, any).unwrap();
        let count = 40_000.0 / usual.powi(3);
        assert!((count / USUAL_VOXELS - 1.0).abs() < 0.01, "{count}");
        assert_eq!(cell(2.0, BOX, any).unwrap(), 2.0);
        assert!(cell(0.1, BOX, any).is_err());
        // A thin sheet still has some across it.
        let sheet = (DVec3::ZERO, DVec3::new(100.0, 100.0, 1.0));
        assert!(cell(0.0, sheet, any).unwrap() <= 0.25);
        assert_eq!(cell(0.0, BOX, 0.5).unwrap(), 0.5);
    }
}
