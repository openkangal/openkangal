// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the data of a sheet metal dialog make, kept until the data change.

use super::feature::Outcome;
use crate::body::Failure;
use crate::command::Cx;
use crate::doc::{FeatureId, FeatureKind};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

struct Made<D> {
    data: D,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    /// What the feature says of its result.
    note: Option<Failure>,
}

/// The result shown for a dialog's data `D`.
pub(super) struct Shown<D>(Option<Made<D>>);

impl<D> Default for Shown<D> {
    fn default() -> Self {
        Shown(None)
    }
}

impl<D: Clone + PartialEq> Shown<D> {
    pub fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.0.as_ref().map_or(NONE, |c| &c.outcome)
    }

    /// Why there is no result, or what is to be said of it.
    pub fn note(&self) -> Option<&Failure> {
        let of_result = || self.0.as_ref()?.note.as_ref();
        self.outcome().failure().or_else(of_result)
    }

    pub fn solid(&self) -> Option<&Solid> {
        self.0.as_ref()?.solid.as_ref()
    }

    /// Brings the result up to date; the kernel runs only when the data
    /// changed (nothing else changes while the dialog is open). `kind`: the
    /// feature, or the text of what is missing.
    pub fn update(
        &mut self,
        cx: &Cx,
        editing: Option<FeatureId>,
        data: &D,
        kind: Result<FeatureKind, &'static str>,
    ) {
        if self.0.as_ref().is_some_and(|c| c.data == *data) || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut solid = None;
        let mut note = None;
        let outcome = match kind {
            Err(missing) => Outcome::Missing(missing),
            Ok(kind) => Outcome::of(crate::sheet_metal::preview_noted(
                &cx.doc, &cx.build, editing, kind,
            ))
            .map(|(body, said)| {
                note = said;
                let mesh = preview_mesh(&body.solid);
                solid = Some(body.solid);
                mesh
            }),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.0 = Some(Made {
            data: data.clone(),
            outcome,
            solid,
            note,
        });
    }
}
