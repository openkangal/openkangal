// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge Fillet (Part Design dress-up): edges of the body, selected directly
//! or through a face, rounded with a constant radius or width, in a circular or
//! another section (docs/design/features.md §10, fillet.md,
//! fillet-options.md). Not the Sketcher's Corner (`corner.rs`).

use super::chamfer::PROPAGATIONS;
use super::dress_up_command::{BoxPick, DressUp, DressUpCommand, PickBox};
use super::{fillet_corners, fillet_options};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::command::{Field, FieldValue};
use crate::doc::{
    ChamferObject, Document, EdgeFillet, FeatureId, FeatureKind, FilletSize, Propagation,
};
use crate::dress_up;
use crate::dress_up::corner::Corner;
use crate::grip::Grip;
use crate::naming::Role;

/// The Edge Fillet Definition dialog; also used to redefine one.
pub type FilletCommand = DressUpCommand<EdgeFillet>;

impl DressUp for EdgeFillet {
    const ID: &'static str = "edge_fillet";
    const BASE: &'static str = "EdgeFillet";
    const OWN: Role = Role::Fillet;
    const OBJECTS: &'static str = "f_fillet_objects";
    const NOTE: &'static str = "f_fillet_state";
    const PROMPT_OBJECTS: &'static str = "prompt_fillet_objects";
    const PROMPT_DEFINE: &'static str = "prompt_fillet_define";
    const NO_OBJECTS: &'static str = "err_fillet_no_objects";

    const BOXES: &'static [PickBox] = fillet_options::BOXES;

    fn defaults() -> Self {
        EdgeFillet::new(Vec::new())
    }

    fn starting(self, options: &kangal_core::options::Options) -> Self {
        EdgeFillet {
            radius: options.length(&crate::settings::FILLET_RADIUS),
            ..self
        }
    }

    fn objects(&self) -> &[ChamferObject] {
        &self.objects
    }

    fn objects_mut(&mut self) -> &mut Vec<ChamferObject> {
        &mut self.objects
    }

    fn rows_before(&self) -> Vec<Field> {
        fillet_options::length_row(self).into_iter().collect()
    }

    fn rows_after(&self) -> Vec<Field> {
        // Tangency or Minimal, as the chamfer's list (fillet.md §1).
        vec![Field {
            key: "f_propagation",
            value: FieldValue::Choice {
                options: PROPAGATIONS,
                selected: match self.propagation {
                    Propagation::Tangency => 0,
                    Propagation::Minimal => 1,
                },
            },
        }]
    }

    fn rows_more(&self) -> Vec<Field> {
        let o = &self.options;
        let mut rows = fillet_options::limit_rows(&o.limits);
        rows.push(fillet_options::size_row(o.size));
        rows.extend(fillet_options::hollow_row(o));
        rows.extend(fillet_options::ridge_row(o));
        rows.extend(fillet_options::section_rows(o.section, o.conic, o.tension));
        rows.extend(fillet_corners::rows(o));
        rows
    }

    fn refined(&self) -> bool {
        fillet_options::refined(&self.options)
    }

    fn set(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_fillet_radius", FieldValue::Length(v)) => self.radius = v,
            ("f_propagation", FieldValue::Choice { selected, .. }) => {
                self.propagation = if selected == 1 {
                    Propagation::Minimal
                } else {
                    Propagation::Tangency
                }
            }
            (key, value) => {
                let o = &mut self.options;
                if !fillet_corners::set(o, key, &value) {
                    fillet_options::set(o, key, &value);
                }
            }
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        dress_up::check_fillet(self)
    }

    fn apply(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Result<Body, Failure> {
        dress_up::fillet(doc, built, self, feature, input)
    }

    fn into_kind(self) -> FeatureKind {
        FeatureKind::EdgeFillet(self)
    }

    const LEAVES: bool = true;

    fn without_failed(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Option<Self> {
        dress_up::without_failed_fillet(doc, built, self, feature, input)
    }

    fn has_largest(&self) -> bool {
        self.options.size == FilletSize::Radius
    }

    fn as_large_as_fits(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Option<Self> {
        let radius = dress_up::largest_radius(doc, built, self, feature, input)?;
        Some(EdgeFillet {
            radius,
            ..self.clone()
        })
    }

    fn grips(&self, _doc: &Document, _body: &Body, corner: &Corner) -> Vec<Grip> {
        let Some((dir, far)) = corner.round() else {
            return Vec::new();
        };
        // The arrow head stands in the middle of the round.
        let radius = Grip::line("f_fillet_radius", corner.at, dir);
        vec![radius.per(1.0 / far).range(0.0, f64::INFINITY)]
    }

    fn box_len(&self, i: usize) -> usize {
        fillet_options::box_len(&self.options, i)
    }

    fn clear_box(&mut self, i: usize) {
        fillet_options::clear_box(&mut self.options, i);
    }

    fn toggle(&mut self, i: usize, pick: &BoxPick) -> Result<(), &'static str> {
        fillet_options::toggle(self, i, pick)
    }
}
