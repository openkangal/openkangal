// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet Corners (docs/design/sheetmetal-steps.md): the free corners of a
//! sheet rounded or cut, by a rule (all of them, also those a later change
//! adds) or picked as edges through the thickness. With the rule the box holds
//! the corners that stay as they are.

use super::dress_up_command::body;
use super::feature::{self, Outcome};
use super::sm_wall_on_edge::{filled, input_sub, toggle};
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, SmCornerShape, SmCorners};
use crate::i18n::Lang;
use crate::naming::SubName;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const WHICH: &str = "f_sm_corners_which";
const WHICHES: &[&str] = &["sm_corners_all", "sm_corners_picked"];
const SHAPE: &str = "f_sm_corners_shape";
const SHAPES: &[&str] = &["sm_corners_round", "sm_corners_cut"];
const SIZE: &str = "f_sm_corners_size";
const UNEQUAL: &str = "f_sm_corners_unequal";
const SECOND: &str = "f_sm_corners_second";
const PICKED: &str = "f_sm_corners_picked";
const EXCEPT: &str = "f_sm_corners_except";
const HOLLOW: &str = "f_sm_corners_hollow";
const OPENINGS: &str = "f_sm_corners_openings";
const SKIP: &str = "f_sm_corners_skip";
const FIT: &str = "f_sm_corners_fit";
const NOTE: &str = "f_sm_corners_state";

/// The inputs a result was computed from.
struct Computed {
    data: SmCorners,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// What the corners leave out.
    note: Option<Failure>,
}

/// The Sheet Corners dialog; also used to redefine one.
pub struct SmCornersCommand {
    editing: Option<FeatureId>,
    data: SmCorners,
    /// What the box shows, as of the last update.
    filled: Option<Pick>,
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl SmCornersCommand {
    pub fn new(doc: &crate::doc::Document) -> Self {
        let thickness = doc.sheet_parameters().map_or(2.0, |(_, p)| p.thickness);
        SmCornersCommand {
            editing: None,
            data: SmCorners::new(thickness),
            filled: None,
            refused: None,
            computed: None,
        }
    }

    pub fn edit(id: FeatureId, data: &SmCorners) -> Self {
        SmCornersCommand {
            editing: Some(id),
            data: data.clone(),
            filled: None,
            refused: None,
            computed: None,
        }
    }

    fn subs(&self) -> Vec<SubName> {
        let edges = self.data.corners.iter();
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
        let outcome = if !self.data.all && self.data.corners.is_empty() {
            Outcome::Missing("err_sm_corners_none")
        } else {
            Outcome::of(crate::sheet_metal::preview_noted(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmCorners(self.data.clone()),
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

impl Command for SmCornersCommand {
    fn id(&self) -> &'static str {
        "sm_corners"
    }

    fn prompt(&self) -> &'static str {
        match self.data.all {
            true => "prompt_sm_corners_all",
            false => "prompt_sm_corners_pick",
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
        let cut = x.shape == SmCornerShape::Cut;
        let mut rows = vec![
            row(
                WHICH,
                FieldValue::Choice {
                    options: WHICHES,
                    selected: usize::from(!x.all),
                },
            ),
            row(
                SHAPE,
                FieldValue::Choice {
                    options: SHAPES,
                    selected: usize::from(cut),
                },
            ),
            row(SIZE, FieldValue::Length(x.size)),
        ];
        if cut {
            rows.push(row(UNEQUAL, FieldValue::Bool(x.second.is_some())));
            if let Some(second) = x.second {
                rows.push(row(SECOND, FieldValue::Length(second)));
            }
        }
        rows.push(row(
            if x.all { EXCEPT } else { PICKED },
            FieldValue::Slot {
                filled: self.filled,
                active: true,
            },
        ));
        if x.all {
            rows.push(row(HOLLOW, FieldValue::Bool(x.hollow)));
            rows.push(row(OPENINGS, FieldValue::Bool(x.openings)));
            rows.push(row(SKIP, FieldValue::Length(x.skip_below)));
        }
        rows.push(row(FIT, FieldValue::Bool(x.fit)));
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
                    x.corners.clear();
                }
            }
            (SHAPE, FieldValue::Choice { selected, .. }) => {
                x.shape = match selected {
                    1 => SmCornerShape::Cut,
                    _ => SmCornerShape::Round,
                };
                if x.shape == SmCornerShape::Round {
                    x.second = None;
                }
            }
            (SIZE, FieldValue::Length(v)) => x.size = v,
            (UNEQUAL, FieldValue::Bool(b)) => x.second = b.then_some(x.second.unwrap_or(x.size)),
            (SECOND, FieldValue::Length(v)) if x.second.is_some() => x.second = Some(v),
            (PICKED | EXCEPT, FieldValue::Slot { filled: None, .. }) => x.corners.clear(),
            (HOLLOW, FieldValue::Bool(b)) => x.hollow = b,
            (OPENINGS, FieldValue::Bool(b)) => x.openings = b,
            (SKIP, FieldValue::Length(v)) => x.skip_below = v.max(0.0),
            (FIT, FieldValue::Bool(b)) => x.fit = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match input_sub(self.editing, cx, item) {
            Ok(Some(SubName::Edge(edge))) => toggle(&mut self.data.corners, edge),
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
        !self.data.corners.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Sheet Corners",
            FeatureKind::SmCorners(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
