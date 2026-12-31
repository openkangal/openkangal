// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet Mark (docs/design/sheetmetal-stamps.md, "Marks"): the lines or the
//! areas of a sketch, and letters at its points, on one face of a wall. The
//! flat pattern has them on a layer that is not cut.

use super::feature;
use super::sm_shown::Shown;
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, SmMark, SmMarkText};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;

const SKETCH: &str = "f_sm_mark_sketch";
const TAKE: &str = "f_sm_mark_take";
const TAKES: &[&str] = &["sm_mark_lines", "sm_mark_areas"];
const DEPTH: &str = "f_sm_mark_depth";
const WIDTH: &str = "f_sm_mark_width";
const TEXT: &str = "f_sm_mark_text";
const HEIGHT: &str = "f_sm_mark_height";
const TURN: &str = "f_sm_mark_turn";
const REVERSE: &str = "f_sm_mark_reverse";
const NOTE: &str = "f_sm_mark_state";

/// The Sheet Mark Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SmMarkCommand {
    editing: Option<FeatureId>,
    data: SmMark,
    shown: Shown<SmMark>,
}

impl SmMarkCommand {
    pub fn edit(id: FeatureId, data: &SmMark) -> Self {
        SmMarkCommand {
            editing: Some(id),
            data: data.clone(),
            shown: Shown::default(),
        }
    }

    /// Selects the sketch the box holds.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.sketch.map(SelItem::Feature).into_iter().collect();
    }

    fn note(&self) -> Option<&Failure> {
        self.shown.note()
    }

    fn update(&mut self, cx: &Cx) {
        let kind = match self.data.sketch {
            None => Err("err_sm_mark_no_sketch"),
            Some(_) => Ok(FeatureKind::SmMark(self.data.clone())),
        };
        self.shown.update(cx, self.editing, &self.data, kind);
    }
}

impl Command for SmMarkCommand {
    fn id(&self) -> &'static str {
        "sm_mark"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_mark"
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
        let x = &self.data;
        let row = |key, value| Field { key, value };
        let mut rows = vec![
            row(
                SKETCH,
                FieldValue::Slot {
                    filled: x.sketch.map(Pick::Feature),
                    active: true,
                },
            ),
            row(
                TAKE,
                FieldValue::Choice {
                    options: TAKES,
                    selected: usize::from(x.areas),
                },
            ),
            row(DEPTH, FieldValue::Length(x.depth)),
        ];
        // Lines that are only drawn have no width.
        if !x.areas && x.depth > 0.0 {
            rows.push(row(WIDTH, FieldValue::Length(x.width)));
        }
        rows.push(row(TEXT, FieldValue::Edit));
        if let Some(t) = &x.text {
            rows.push(row(HEIGHT, FieldValue::Length(t.height)));
            rows.push(row(TURN, FieldValue::Angle(t.turn)));
        }
        rows.push(row(REVERSE, FieldValue::Bool(x.reverse)));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.data.text) {
            (TEXT, Some(t)) => t.text.clone(),
            (TEXT, None) => String::new(),
            _ => feature::note_text(key, NOTE, self.note(), lang),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == TEXT {
            let before = self.data.text.take().unwrap_or_default();
            self.data.text = (!text.trim().is_empty()).then(|| SmMarkText {
                text: text.trim().to_owned(),
                ..before
            });
        }
        Ok(())
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let x = &mut self.data;
        match (key, value) {
            (SKETCH, FieldValue::Slot { filled: None, .. }) => x.sketch = None,
            (TAKE, FieldValue::Choice { selected, .. }) => x.areas = selected == 1,
            (DEPTH, FieldValue::Length(v)) => x.depth = v,
            (WIDTH, FieldValue::Length(v)) => x.width = v,
            (REVERSE, FieldValue::Bool(b)) => x.reverse = b,
            (HEIGHT, FieldValue::Length(v)) => {
                if let Some(t) = &mut x.text {
                    t.height = v;
                }
            }
            (TURN, FieldValue::Angle(v)) => {
                if let Some(t) = &mut x.text {
                    t.turn = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.sketch(*id).is_some() {
                self.data.sketch = (self.data.sketch != Some(*id)).then_some(*id);
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        super::dress_up_command::body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.shown.solid()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.sketch.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.shown.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Sheet Mark",
            FeatureKind::SmMark(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
