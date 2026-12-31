// SPDX-License-Identifier: AGPL-3.0-or-later
//! Residual stresses of a printed part that go into another case
//! (docs/design/additive.md, "Into other cases").

use super::{Fed, Job};
use crate::analysis::{Study, CUT_FROM, RESIDUAL, TEMPERATURE};
use glam::DVec3;
use kangal_analysis::{residual_on, AnalysisError, Meshed, StaticResult};

const NONE: AnalysisError = AnalysisError::BadInput("the residual stresses of the other case");

impl<'a> Job<'a> {
    /// The studies whose fields are carried from their mesh to this one's.
    pub(crate) fn carried_from(&self) -> Vec<&'a Study> {
        let own = self.fed.iter().map(|f| f.input);
        let carried = own.filter(|i| [TEMPERATURE, RESIDUAL, CUT_FROM].contains(&i.what.as_str()));
        carried.filter_map(|i| self.a.study(i.from)).collect()
    }

    /// Of a single solid: the mesh of the study `id` whose result goes in.
    pub(super) fn mesh_from(&self, id: crate::analysis::ItemId) -> Option<&Meshed> {
        let own = self.meshes_from.iter().find(|m| m.0 == id);
        own.map(|m| &*m.1)
    }

    fn residual(&self) -> Option<&Fed<'a>> {
        self.fed.iter().find(|f| f.input.what == RESIDUAL)
    }

    /// The study the residual stresses come from.
    pub(super) fn printed_as(&self) -> Option<&'a Study> {
        self.a.study(self.residual()?.input.from)
    }

    /// Adds the residual stresses, if some go in, to `r` on the meshes `to`.
    /// `from`: the meshes they were computed on; none: that of the single
    /// solid.
    pub(super) fn add_residual(
        &self,
        r: &mut StaticResult,
        from: Option<&[&Meshed]>,
        to: &[&Meshed],
    ) -> Result<(), AnalysisError> {
        let Some(fed) = self.residual() else {
            return Ok(());
        };
        let single: Vec<&Meshed> = self.mesh_from(fed.input.from).into_iter().collect();
        let from = from.unwrap_or(&single);
        // The last picture is the part cut off its plate.
        let stress = &fed.fields.steps.last().ok_or(NONE)?.stress;
        r.add_residual(&residual_on(from, stress, to)?);
        Ok(())
    }

    /// The residual stresses at `nodes`, for a case without a mesh: both must
    /// have been computed on the same one.
    pub(super) fn residual_at(
        &self,
        nodes: &[DVec3],
    ) -> Result<Option<&[[f64; 6]]>, AnalysisError> {
        let Some(fed) = self.residual() else {
            return Ok(None);
        };
        if fed.fields.skin.nodes != nodes {
            return Err(AnalysisError::Condition(
                "the residual stresses and those that come and go stand on different meshes: \
                 give both cases the same mesh and switch off the refinement"
                    .into(),
            ));
        }
        let stress = &fed.fields.steps.last().ok_or(NONE)?.stress;
        Ok(Some(stress))
    }
}
