// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Variable Offset whose distance runs along a curve
//! (docs/design/surface-options.md §19): from one value to another, or as a
//! Knowledge Law says. A place of the surface takes the distance at the
//! place of the curve nearest to it.

use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::gsd_surface::SweepLaw;
use crate::law::Chain;
use crate::params::ParamKind;
use crate::wireframe::BodyOf;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Along what, and how, the distance of a Variable Offset runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffsetLaw {
    /// The curve the distance runs along.
    pub along: Reference,
    /// How it runs from the offset's own distance to `end`.
    #[serde(default)]
    pub law: SweepLaw,
    /// mm, at the end of the curve (parameter `EndOffset`).
    #[serde(default)]
    pub end: f64,
    /// A Knowledge Law giving a length: it replaces both distances.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Reference>,
}

impl OffsetLaw {
    /// Along `along`, evenly from the distance `from` to twice of it.
    pub fn new(along: Reference, from: f64) -> OffsetLaw {
        OffsetLaw {
            along,
            law: SweepLaw::Linear,
            end: 2.0 * from,
            by: None,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        std::iter::once(&self.along).chain(&self.by)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        std::iter::once(&mut self.along).chain(&mut self.by)
    }

    /// The distance at a place, `start` being the offset's own.
    pub fn distance(
        &self,
        doc: &Document,
        built: &Build,
        start: f64,
        body_of: BodyOf,
    ) -> Result<Box<dyn Fn(DVec3) -> f64 + Sync>, Failure> {
        let chain = Chain::gather(doc, built, body_of, &self.along)
            .map_err(|_| Failure::from("err_offset_along"))?;
        let value = match &self.by {
            Some(r) => crate::gsd_surface::law_value(doc, built, body_of, r, ParamKind::Length)?,
            None if !self.end.is_finite() => return Err("err_offset_value".into()),
            None => self.law.between(start, self.end),
        };
        let length = chain.length();
        Ok(Box::new(move |p| value.at(chain.nearest(p) / length)))
    }
}

/// The features `law` reads.
pub(super) fn features(law: &Option<OffsetLaw>) -> impl Iterator<Item = FeatureId> + '_ {
    let refs = law.iter().flat_map(OffsetLaw::references);
    refs.flat_map(|r| r.features())
}
