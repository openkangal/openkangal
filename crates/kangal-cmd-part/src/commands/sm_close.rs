// SPDX-License-Identifier: AGPL-3.0-or-later
//! Close Corner (docs/design/sheetmetal-walls.md): walls that stand beside each
//! other drawn on or cut back until they meet at their corner, all corners of
//! the sheet or picked ones. With the rule the box holds the corners that stay
//! open.

use super::dress_up_command::body;
use super::feature::{self, Outcome};
use super::sm_wall_on_edge::{filled, input_sub, toggle};
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, SmClose, SmCloseForm};
use crate::i18n::Lang;
use crate::naming::SubName;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const WHICH: &str = "f_sm_close_which";
const WHICHES: &[&str] = &["sm_corners_all", "sm_corners_picked"];
const FORM: &str = "f_sm_close_form";
const FORMS: &[&str] = &["sm_close_edges", "sm_close_over"];
const COVER: &str = "f_sm_close_cover";
const SWAP: &str = "f_sm_close_swap";
const GAP: &str = "f_sm_close_gap";
const PICKED: &str = "f_sm_close_picked";
const EXCEPT: &str = "f_sm_close_except";
const NOTE: &str = "f_sm_close_state";

/// The inputs a result was computed from.
struct Computed {
    data: SmClose,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// What the feature says of its result.
    note: Option<Failure>,
}

/// The Close Corner dialog; also used to redefine one.
pub struct SmCloseCommand {
    editing: Option<FeatureId>,
    data: SmClose,
    /// What the box shows, as of the last update.
    filled: Option<Pick>,
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl SmCloseCommand {
    pub fn new(doc: &crate::doc::Document) -> Self {
        let thickness = doc.sheet_parameters().map_or(2.0, |(_, p)| p.thickness);
        SmCloseCommand {
            editing: None,
            data: SmClose::new(thickness),
            filled: None,
            refused: None,
            computed: None,
        }
    }

    pub fn edit(id: FeatureId, data: &SmClose) -> Self {
        SmCloseCommand {
            editing: Some(id),
            data: data.clone(),
            filled: None,
            refused: None,
            computed: None,
        }
    }

    fn subs(&self) -> Vec<SubName> {
        let edges = self.data.ends.iter();
        edges.map(|m| SubName::Edge(m.clone())).collect()
    }

    /// Selects the corners of the box in the view, as far as they exist in
    /// the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.subs() {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
        cx.selection = items;
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        let made = || self.computed.as_ref()?.note.as_ref();
        self.refused
            .as_ref()
            .or(self.outcome().failure())
            .or_else(made)
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut solid = None;
        let mut note = None;
        let outcome = if !self.data.all && self.data.ends.is_empty() {
            Outcome::Missing("err_sm_close_none")
        } else {
            Outcome::of(crate::sheet_metal::preview_noted(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmClose(self.data.clone()),
            ))
            .map(|(body, left)| {
                note = left;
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
            input,
            outcome,
            solid,
            note,
        });
    }
}

impl Command for SmCloseCommand {
    fn id(&self) -> &'static str {
        "sm_close"
    }

    fn prompt(&self) -> &'static str {
        match self.data.all {
            true => "prompt_sm_close_all",
            false => "prompt_sm_close_pick",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Edge),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let row = |key, value| Field { key, value };
        let over = x.form == SmCloseForm::Over;
        let mut rows = vec![
            row(
                WHICH,
                FieldValue::Choice {
                    options: WHICHES,
                    selected: usize::from(!x.all),
                },
            ),
            row(
                if x.all { EXCEPT } else { PICKED },
                FieldValue::Slot {
                    filled: self.filled,
                    active: true,
                },
            ),
            row(
                FORM,
                FieldValue::Choice {
                    options: FORMS,
                    selected: usize::from(over),
                },
            ),
        ];
        if over {
            rows.push(row(SWAP, FieldValue::Bool(x.swap)));
            rows.push(row(COVER, FieldValue::Number(x.cover)));
        }
        rows.push(row(GAP, FieldValue::Length(x.gap)));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = filled(cx, self.editing, &self.subs());
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let x = &mut self.data;
        match (key, value) {
            // Picked corners are no exceptions, and the other way round.
            (WHICH, FieldValue::Choice { selected, .. }) => {
                if x.all != (selected == 0) {
                    x.all = selected == 0;
                    x.ends.clear();
                }
            }
            (FORM, FieldValue::Choice { selected, .. }) => {
                x.form = match selected {
                    1 => SmCloseForm::Over,
                    _ => SmCloseForm::Edges,
                }
            }
            (SWAP, FieldValue::Bool(b)) => x.swap = b,
            (COVER, FieldValue::Number(v)) => x.cover = v.clamp(0.0, 1.0),
            (GAP, FieldValue::Length(v)) => x.gap = v,
            (PICKED | EXCEPT, FieldValue::Slot { filled: None, .. }) => x.ends.clear(),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match input_sub(self.editing, cx, item) {
            Ok(Some(SubName::Edge(edge))) => toggle(&mut self.data.ends, edge),
            Ok(_) => {}
            Err(why) => self.refused = Some(why),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The box is shown as the selection: Cancel takes it back.
    fn holds_pick(&self) -> bool {
        !self.data.ends.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Close Corner",
            FeatureKind::SmClose(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
