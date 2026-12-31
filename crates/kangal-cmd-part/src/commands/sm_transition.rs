// SPDX-License-Identifier: AGPL-3.0-or-later
//! Transition (docs/design/sheetmetal-rolled.md): the sheet between two closed
//! outlines on parallel planes, such as square to round, folded or rolled.

use super::feature;
use super::sm_shown::Shown;
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{Document, FeatureId, FeatureKind, SmTransition};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;

const ENDS: [&str; 2] = ["f_sm_transition_first", "f_sm_transition_second"];
const FORM: &str = "f_sm_transition_form";
const FORMS: &[&str] = &["sm_transition_folded", "sm_transition_smooth"];
const FOLDS: &str = "f_sm_transition_folds";
const RADIUS: &str = "f_sm_transition_radius";
const SEAM: &str = "f_sm_transition_seam";
const NOTE: &str = "f_sm_transition_state";
const MOST_FOLDS: i64 = 32;

/// The Transition Definition dialog; also used to redefine one.
pub struct SmTransitionCommand {
    editing: Option<FeatureId>,
    data: SmTransition,
    /// The box the next pick fills.
    active: usize,
    /// The part's bend radius, for folds that have none of their own.
    part_radius: f64,
    shown: Shown<SmTransition>,
}

impl SmTransitionCommand {
    pub fn new(doc: &Document) -> Self {
        SmTransitionCommand {
            editing: None,
            data: SmTransition::default(),
            active: 0,
            part_radius: doc.sheet_parameters().map_or(4.0, |(_, p)| p.bend_radius),
            shown: Shown::default(),
        }
    }

    pub fn edit(doc: &Document, id: FeatureId, data: &SmTransition) -> Self {
        SmTransitionCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmTransitionCommand::new(doc)
        }
    }

    /// Selects the sketches the boxes hold.
    pub fn show_selection(&self, cx: &mut Cx) {
        let ends = self.data.ends.iter().flatten();
        cx.selection = ends.map(|id| SelItem::Feature(*id)).collect();
    }

    fn note(&self) -> Option<&Failure> {
        self.shown.note()
    }

    fn update(&mut self, cx: &Cx) {
        let kind = match self.data.ends {
            [Some(_), Some(_)] => Ok(FeatureKind::SmTransition(self.data.clone())),
            _ => Err("err_sm_transition_no_sketch"),
        };
        self.shown.update(cx, self.editing, &self.data, kind);
    }
}

impl Command for SmTransitionCommand {
    fn id(&self) -> &'static str {
        "sm_transition"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            0 => "prompt_sm_transition_first",
            _ => "prompt_sm_transition_second",
        }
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
        let slot = |i: usize| {
            let value = FieldValue::Slot {
                filled: x.ends[i].map(Pick::Feature),
                active: self.active == i,
            };
            row(ENDS[i], value)
        };
        let form = FieldValue::Choice {
            options: FORMS,
            selected: usize::from(x.folds.is_none()),
        };
        let mut rows = vec![slot(0), slot(1), row(FORM, form)];
        if let Some(folds) = x.folds {
            let value = FieldValue::Integer {
                value: i64::from(folds),
                min: 1,
                max: MOST_FOLDS,
            };
            rows.push(row(FOLDS, value));
            let radius = x.radius.unwrap_or(self.part_radius);
            rows.push(row(RADIUS, FieldValue::Length(radius)));
        }
        rows.push(row(SEAM, FieldValue::Angle(x.seam)));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let x = &mut self.data;
        if let Some(i) = ENDS.iter().position(|k| *k == key) {
            if let FieldValue::Slot { filled, .. } = value {
                // A click on the active box empties it.
                if filled.is_none() && self.active == i {
                    x.ends[i] = None;
                }
                self.active = i;
            }
            return;
        }
        match (key, value) {
            (FORM, FieldValue::Choice { selected: 1, .. }) => {
                x.folds = None;
                x.radius = None;
            }
            (FORM, FieldValue::Choice { .. }) => {
                x.folds.get_or_insert(4);
            }
            (FOLDS, FieldValue::Integer { value, .. }) if x.folds.is_some() => {
                x.folds = Some(value.clamp(1, MOST_FOLDS) as u32);
            }
            (RADIUS, FieldValue::Length(v)) => x.radius = Some(v),
            (SEAM, FieldValue::Angle(v)) => x.seam = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.sketch(*id).is_some() {
                let ends = &mut self.data.ends;
                match ends.iter().position(|e| *e == Some(*id)) {
                    Some(i) => {
                        ends[i] = None;
                        self.active = i;
                    }
                    None => {
                        ends[self.active] = Some(*id);
                        self.active = ends.iter().position(Option::is_none).unwrap_or(self.active);
                    }
                }
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.outcome().made().cloned()
    }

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
        self.data.ends != [None; 2]
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.shown.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Transition",
            FeatureKind::SmTransition(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
