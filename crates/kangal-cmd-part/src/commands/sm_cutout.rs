// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutout (Generative Sheetmetal Design): the Cutout Definition dialog
//! (docs/design/sheetmetal-flanges.md). The closed areas of a sketch are
//! cut through the wall they face, normal to it, or laid out in the flat sheet
//! and cut over its bends too, or it is drawn on the flat sheet and folded
//! with it (docs/design/sheetmetal-steps.md). The dialog opens with the
//! Profile box empty and waits: an empty box is never an error, OK says
//! what is missing.

use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, SmCutout};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const PROFILE: &str = "f_sm_cutout_profile";
const OVER: &str = "f_sm_cutout_over";
const FLAT: &str = "f_sm_cutout_flat";
const NOTE: &str = "f_sm_cutout_state";

/// The inputs a result was computed from.
struct Computed {
    data: SmCutout,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Cutout Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SmCutoutCommand {
    editing: Option<FeatureId>,
    data: SmCutout,
    computed: Option<Computed>,
    /// The sketch is drawn on the flat sheet.
    in_flat: bool,
    /// Why the sketch has no place there.
    lost: Option<Failure>,
}

impl SmCutoutCommand {
    pub fn edit(id: FeatureId, data: &SmCutout) -> Self {
        SmCutoutCommand {
            editing: Some(id),
            data: data.clone(),
            computed: None,
            in_flat: data.flat.is_some(),
            lost: None,
        }
    }

    /// Works out once where a sketch drawn in the flat belongs.
    fn find_home(&mut self, cx: &Cx) {
        let Some(sketch) = self.data.sketch.filter(|_| self.in_flat) else {
            self.data.flat = None;
            self.lost = None;
            return;
        };
        if self.data.flat.is_some() || self.lost.is_some() {
            return;
        }
        match crate::sheet_metal::flat_home(&cx.doc, &cx.build, self.editing, sketch) {
            Ok(home) => self.data.flat = Some(home),
            Err(why) => self.lost = Some(why),
        }
    }

    /// Selects the sketch the box holds (highlighted while the dialog is
    /// open).
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.sketch.map(SelItem::Feature).into_iter().collect();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.lost.as_ref().or(self.outcome().failure())
    }

    /// Brings the result up to date; the kernel runs only when the data
    /// changed (nothing else changes while the dialog is open).
    fn update(&mut self, cx: &Cx) {
        if self.computed.as_ref().is_some_and(|c| c.data == self.data)
            || kangal_kernel::interrupt::stopped()
        {
            return;
        }
        let mut solid = None;
        let outcome = if self.data.sketch.is_none() {
            Outcome::Missing("err_sm_cutout_no_sketch")
        } else {
            Outcome::of(crate::sheet_metal::preview(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmCutout(self.data.clone()),
            ))
            .map(|body| {
                let mesh = preview_mesh(&body.solid);
                solid = Some(body.solid);
                mesh
            })
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            outcome,
            solid,
        });
    }
}

impl Command for SmCutoutCommand {
    fn id(&self) -> &'static str {
        "sm_cutout"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_cutout_profile"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Sketch),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: PROFILE,
                value: FieldValue::Slot {
                    filled: self.data.sketch.map(Pick::Feature),
                    active: true,
                },
            },
            Field {
                key: FLAT,
                value: FieldValue::Bool(self.in_flat),
            },
        ];
        // What is drawn in the flat goes over bends anyway.
        if !self.in_flat {
            rows.push(Field {
                key: OVER,
                value: FieldValue::Bool(self.data.over_bends),
            });
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.find_home(cx);
        match self.lost {
            Some(_) => self.computed = None,
            None => self.update(cx),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PROFILE, FieldValue::Slot { filled: None, .. }) => {
                self.data.sketch = None;
                self.data.flat = None;
            }
            (FLAT, FieldValue::Bool(b)) => {
                self.in_flat = b;
                self.data.flat = None;
                self.lost = None;
            }
            (OVER, FieldValue::Bool(b)) => self.data.over_bends = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.sketch(*id).is_some() {
                self.data.sketch = if self.data.sketch == Some(*id) {
                    None
                } else {
                    Some(*id)
                };
                self.data.flat = None;
                self.lost = None;
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        super::dress_up_command::body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.sketch.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.find_home(cx);
        if let Some(why) = &self.lost {
            return Err(why.key);
        }
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Cutout",
            FeatureKind::SmCutout(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
