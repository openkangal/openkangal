// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodal results read at any place of the part (docs/design/
//! analysis-results-kept.md, "Values along a path").

use crate::section::Read;
use crate::{Between, Meshed};
use glam::DVec3;
use kangal_field::FieldKind;
use kangal_post::{
    linearise, linearise_widening, FieldInfo, Linearised, Location, Model, PostError, ResultField,
    Widened, Widening,
};

/// A mesh that finds the element at a point, and how its nodes come from those of the
/// part.
#[derive(Debug)]
pub struct Reader(pub(crate) Model, Read);

/// A place in the part: the nodes of its element and how much of each.
pub type Mix = Vec<(u32, f64)>;

impl Meshed {
    pub fn reader(&self) -> Result<Reader, PostError> {
        self.reader_between(Between::Elements)
    }

    /// The same for results that run `between` the nodes in their own way.
    pub fn reader_between(&self, between: Between) -> Result<Reader, PostError> {
        let read = between.read(self);
        Ok(Reader(Model::new(read.mesh())?, read))
    }
}

impl Reader {
    /// What is at `p`. A point outside is taken to the nearest one of the
    /// skin within `reach`: a point of a curved face lies a little off the
    /// mesh. `None` further out.
    pub fn at(&self, p: DVec3, reach: f64) -> Option<Mix> {
        let place = self.0.locate(p, reach)?;
        let weights = self.0.weights(&place);
        let nodes = self.0.element(place.element).iter().copied();
        Some(self.1.told(nodes.zip(weights)))
    }

    /// The stress at the nodes split along the line from `from` to `to`,
    /// which must stay in the part, but for `reach` at its ends.
    pub fn split(
        &self,
        stress: &[[f64; 6]],
        from: DVec3,
        to: DVec3,
        reach: f64,
    ) -> Result<Linearised, PostError> {
        let field = self.stresses(stress)?;
        linearise(&self.0, &field, from, to, None, reach)
    }

    /// The same for the stress along the axis of a body of revolution, on a cut
    /// that gets wider away from it.
    pub fn split_widening(
        &self,
        stress: &[[f64; 6]],
        ends: [DVec3; 2],
        reach: f64,
        by: Widening,
    ) -> Result<Widened, PostError> {
        let field = self.stresses(stress)?;
        linearise_widening(&self.0, &field, ends, None, reach, by)
    }

    fn stresses(&self, stress: &[[f64; 6]]) -> Result<ResultField, PostError> {
        ResultField::new(
            &self.0,
            FieldInfo::default(),
            Location::Node,
            FieldKind::Tensor,
            stress.iter().flatten().copied().collect(),
        )
    }
}
