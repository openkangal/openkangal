// SPDX-License-Identifier: AGPL-3.0-or-later
//! An OpenKangal B-rep solid as a distance leaf
//! (docs/design/implicit-core.md §6).
//!
//! The magnitude is the distance to the nearest boundary point and the sign
//! comes from the kernel's inside test ([`SolidDistance`]): exact on
//! analytic faces. The interval over a box is the value at its centre plus
//! or minus the half diagonal (the default of [`DistanceLeaf`]), which keeps
//! it a bound.

use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::solid_distance::{SolidDistance, SolidDistanceError};
use std::sync::Arc;

/// Signed distance to a B-rep solid.
#[derive(Debug)]
pub struct BrepDistance {
    name: String,
    inner: Arc<SolidDistance>,
}

impl BrepDistance {
    /// Prepares `solid` (it must pass the kernel's checker). `name` is what
    /// a saved expression calls the leaf (e.g. the body's stable id).
    pub fn new(name: impl Into<String>, solid: &Solid) -> Result<BrepDistance, SolidDistanceError> {
        Ok(BrepDistance {
            name: name.into(),
            inner: Arc::new(SolidDistance::new(solid)?),
        })
    }

    /// The prepared solid, for direct queries.
    pub fn solid_distance(&self) -> &SolidDistance {
        &self.inner
    }

    /// The prepared solid, to share with a [`FaceDistance`].
    pub fn shared(&self) -> Arc<SolidDistance> {
        self.inner.clone()
    }
}

impl DistanceLeaf for BrepDistance {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Exact
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.inner.signed_distance(p)
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        self.inner.signed_with_gradient(p)
    }

    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        Some(self.inner.bounds())
    }
}

/// The unsigned distance from some faces of a B-rep solid (their insides
/// and their edges): a field that grows away from them, for walls or
/// struts that thicken near a bore. 1-Lipschitz, so a bound; it is never
/// negative (it has no inside).
#[derive(Debug)]
pub struct FaceDistance {
    name: String,
    inner: Arc<SolidDistance>,
    faces: Vec<bool>,
}

impl FaceDistance {
    /// The distance from the faces of `solid` whose index `faces` marks.
    /// With none marked the value is `f64::MAX`: the caller refuses an
    /// empty set ([`FaceDistance::is_empty`]).
    pub fn new(
        name: impl Into<String>,
        solid: Arc<SolidDistance>,
        faces: Vec<bool>,
    ) -> FaceDistance {
        FaceDistance {
            name: name.into(),
            inner: solid,
            faces,
        }
    }

    /// Whether no face is marked.
    pub fn is_empty(&self) -> bool {
        !self.faces.iter().any(|&f| f)
    }
}

impl DistanceLeaf for FaceDistance {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Bound
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.inner
            .nearest_on_faces(p, &self.faces)
            .map_or(f64::MAX, |n| n.distance)
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        match self.inner.nearest_on_faces(p, &self.faces) {
            Some(n) if n.distance > 0.0 => (n.distance, (p - n.point) / n.distance),
            Some(n) => (n.distance, DVec3::ZERO),
            None => (f64::MAX, DVec3::ZERO),
        }
    }
}
