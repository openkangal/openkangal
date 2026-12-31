// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfer (Part Design dress-up): edges of the body, selected directly or
//! through a face, cut back or filled by a chamfer face (docs/design/
//! features.md §7, chamfer.md). Not the Sketcher's Chamfer (`corner.rs`).

use super::dress_up_command::{BoxPick, DressUp, DressUpCommand, PickBox};
use super::fillet_options;
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::command::SelFilter;
use crate::command::{Field, FieldValue};
use crate::doc::{
    Chamfer, ChamferHold, ChamferMode, ChamferObject, Document, FeatureId, FeatureKind, Propagation,
};
use crate::dress_up;
use crate::dress_up::corner::{lengths, Corner};
use crate::grip::Grip;
use crate::naming::Role;

/// The Mode list, in the order of [`ChamferMode::ALL`].
pub const MODES: &[&str] = &[
    "chamfer_length_angle",
    "chamfer_two_lengths",
    "chamfer_chord_angle",
    "chamfer_height_angle",
];
/// The Propagation list.
pub const PROPAGATIONS: &[&str] = &["propagation_tangency", "propagation_minimal"];

/// The list of what a chamfer does on a face too narrow for it.
pub const HOLDS: &[&str] = &["hold_none", "hold_length", "hold_angle"];

/// The Chamfer Definition dialog; also used to redefine one.
pub type ChamferCommand = DressUpCommand<Chamfer>;

impl DressUp for Chamfer {
    const ID: &'static str = "edge_chamfer";
    const BASE: &'static str = "Chamfer";
    const OWN: Role = Role::Chamfer;
    const OBJECTS: &'static str = "f_chamfer_objects";
    const NOTE: &'static str = "f_chamfer_state";
    const PROMPT_OBJECTS: &'static str = "prompt_chamfer_objects";
    const PROMPT_DEFINE: &'static str = "prompt_chamfer_define";
    const NO_OBJECTS: &'static str = "err_chamfer_no_objects";
    const BOXES: &'static [PickBox] = &[
        PickBox {
            more: true,
            key: "f_chamfer_flipped",
            filter: SelFilter::EdgeOrFace,
        },
        fillet_options::LIMITS,
    ];

    fn defaults() -> Self {
        Chamfer::new(Vec::new())
    }

    fn starting(self, options: &kangal_core::options::Options) -> Self {
        let length = options.length(&crate::settings::CHAMFER_LENGTH);
        Chamfer {
            length1: length,
            length2: length,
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
        let mode = ChamferMode::ALL.iter().position(|m| *m == self.mode);
        vec![
            Field {
                key: "f_chamfer_mode",
                value: FieldValue::Choice {
                    options: MODES,
                    selected: mode.unwrap_or(0),
                },
            },
            Field {
                key: match self.mode {
                    ChamferMode::LengthAngle | ChamferMode::TwoLengths => "f_chamfer_length1",
                    ChamferMode::ChordAngle => "f_chamfer_chord",
                    ChamferMode::HeightAngle => "f_chamfer_height",
                },
                value: FieldValue::Length(self.length1),
            },
            match self.mode {
                ChamferMode::TwoLengths => Field {
                    key: "f_chamfer_length2",
                    value: FieldValue::Length(self.length2),
                },
                _ => Field {
                    key: "f_chamfer_angle",
                    value: FieldValue::Angle(self.angle),
                },
            },
        ]
    }

    fn rows_after(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_propagation",
                value: FieldValue::Choice {
                    options: PROPAGATIONS,
                    selected: match self.propagation {
                        Propagation::Tangency => 0,
                        Propagation::Minimal => 1,
                    },
                },
            },
            Field {
                key: "f_chamfer_reverse",
                value: FieldValue::Bool(self.reversed),
            },
        ]
    }

    fn rows_more(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: "f_chamfer_hold",
            value: FieldValue::Choice {
                options: HOLDS,
                selected: match self.hold {
                    None => 0,
                    Some(ChamferHold::OtherLength) => 1,
                    Some(ChamferHold::Angle) => 2,
                },
            },
        }];
        rows.extend(fillet_options::limit_rows(&self.limits));
        rows
    }

    fn refined(&self) -> bool {
        !self.flipped.is_empty() || !self.limits.is_empty() || self.hold.is_some()
    }

    fn set(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_chamfer_mode", FieldValue::Choice { selected, .. }) => {
                self.mode = ChamferMode::ALL.get(selected).copied().unwrap_or_default();
            }
            (
                "f_chamfer_length1" | "f_chamfer_chord" | "f_chamfer_height",
                FieldValue::Length(v),
            ) => self.length1 = v,
            ("f_chamfer_length2", FieldValue::Length(v)) => self.length2 = v,
            ("f_chamfer_angle", FieldValue::Angle(v)) => self.angle = v,
            ("f_propagation", FieldValue::Choice { selected, .. }) => {
                self.propagation = if selected == 1 {
                    Propagation::Minimal
                } else {
                    Propagation::Tangency
                }
            }
            ("f_chamfer_reverse", FieldValue::Bool(v)) => self.reversed = v,
            ("f_chamfer_hold", FieldValue::Choice { selected, .. }) => {
                self.hold = match selected {
                    1 => Some(ChamferHold::OtherLength),
                    2 => Some(ChamferHold::Angle),
                    _ => None,
                }
            }
            (key, value) => {
                fillet_options::set_limit(&mut self.limits, key, &value);
            }
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        let positive = |l: f64| l.is_finite() && l > 0.0;
        let values = positive(self.length1)
            && match self.mode {
                // 90° or more is never taken.
                ChamferMode::TwoLengths => positive(self.length2),
                _ => self.angle > 0.0 && self.angle < std::f64::consts::FRAC_PI_2,
            };
        if values {
            Ok(())
        } else {
            Err("err_chamfer_value")
        }
    }

    fn apply(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Result<Body, Failure> {
        dress_up::chamfer(doc, built, self, feature, input)
    }

    fn into_kind(self) -> FeatureKind {
        FeatureKind::Chamfer(self)
    }

    const LEAVES: bool = true;

    fn without_failed(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Option<Self> {
        dress_up::without_failed_chamfer(doc, built, self, feature, input)
    }

    fn grips(&self, doc: &Document, body: &Body, corner: &Corner) -> Vec<Grip> {
        let [first, second] = lengths(doc, body, self, corner);
        let rows = [("f_chamfer_length1", first), ("f_chamfer_length2", second)];
        rows.map(|(key, dir)| Grip::line(key, corner.at, dir).range(0.0, f64::INFINITY))
            .to_vec()
    }

    fn box_len(&self, i: usize) -> usize {
        if i == 0 {
            self.flipped.len()
        } else {
            self.limits.len()
        }
    }

    fn clear_box(&mut self, i: usize) {
        if i == 0 {
            self.flipped.clear();
        } else {
            self.limits.clear();
        }
    }

    /// An edge picked into Reversed edges swaps the sides of its chain
    /// alone; picked again it goes back.
    fn toggle(&mut self, i: usize, pick: &BoxPick) -> Result<(), &'static str> {
        if i > 0 {
            return fillet_options::toggle_limit(&mut self.limits, pick);
        }
        let Some(edge @ ChamferObject::Edge(_)) = pick.name.and_then(ChamferObject::from_sub)
        else {
            return Err("err_chamfer_flip_edge");
        };
        match self.flipped.iter().position(|o| *o == edge) {
            Some(i) => {
                self.flipped.remove(i);
            }
            None => self.flipped.push(edge),
        }
        Ok(())
    }
}
