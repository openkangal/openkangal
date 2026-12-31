// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolled Wall (docs/design/sheetmetal-rolled.md): a tube, a part of one or a
//! cone, standing on the circle or the arc of a sketch.

use super::feature;
use super::sm_shown::Shown;
use crate::body::Failure;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SmRollSize, SmRolled};
use crate::i18n::Lang;
use crate::sketch::SketchEntity;
use kangal_kernel::geom::Mesh;

const SKETCH: &str = "f_sm_rolled_sketch";
const FORM: &str = "f_sm_rolled_form";
const FORMS: &[&str] = &["sm_rolled_tube", "sm_rolled_cone"];
const SIZE: &str = "f_sm_rolled_size";
const SIZES: &[&str] = &["sm_rolled_outer", "sm_rolled_middle", "sm_rolled_inner"];
const LENGTH: &str = "f_sm_rolled_length";
const OTHER: &str = "f_sm_rolled_other";
const LEVEL: &str = "f_sm_rolled_level";
const LEVELS: &[&str] = &["sm_rolled_square", "sm_rolled_level"];
const SLIT: &str = "f_sm_rolled_slit";
const SEAM: &str = "f_sm_rolled_seam";
const REVERSE: &str = "f_sm_rolled_reverse";
const BACK: &str = "f_sm_rolled_back";
const START: &str = "f_sm_rolled_start";
const END: &str = "f_sm_rolled_end";
const NOTE: &str = "f_sm_rolled_state";

/// What the sketch of a Rolled Wall holds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Round {
    radius: f64,
    /// All round, not an arc.
    whole: bool,
}

fn round(cx: &Cx, sketch: Option<FeatureId>) -> Option<Round> {
    let sketch = cx.doc.sketch(sketch?)?;
    let elements = sketch.profile_elements();
    elements.iter().find_map(|e| match &e.curve {
        SketchEntity::Circle { radius, .. } => Some(Round {
            radius: *radius,
            whole: true,
        }),
        SketchEntity::Arc { center, start, .. } => Some(Round {
            radius: center.distance(*start),
            whole: false,
        }),
        _ => None,
    })
}

/// The Rolled Wall Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SmRolledCommand {
    editing: Option<FeatureId>,
    data: SmRolled,
    round: Option<Round>,
    shown: Shown<SmRolled>,
}

impl SmRolledCommand {
    pub fn edit(id: FeatureId, data: &SmRolled) -> Self {
        SmRolledCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmRolledCommand::default()
        }
    }

    /// Selects the sketch the box holds.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.sketch.map(SelItem::Feature).into_iter().collect();
    }

    fn note(&self) -> Option<&Failure> {
        self.shown.note()
    }

    /// The data without the values whose rows are not shown.
    fn told(&self) -> SmRolled {
        let mut x = self.data.clone();
        if x.other.is_some() {
            x.back = 0.0;
            x.straight = [0.0; 2];
        } else {
            x.level = false;
        }
        match self.round {
            Some(r) if r.whole => x.straight = [0.0; 2],
            Some(_) => {
                x.slit = 0.0;
                x.seam = 0.0;
            }
            None => {}
        }
        x
    }

    fn update(&mut self, cx: &Cx) {
        self.round = round(cx, self.data.sketch);
        let data = self.told();
        let kind = match data.sketch {
            None => Err("err_sm_rolled_no_sketch"),
            Some(_) => Ok(FeatureKind::SmRolled(data.clone())),
        };
        self.shown.update(cx, self.editing, &data, kind);
    }
}

impl Command for SmRolledCommand {
    fn id(&self) -> &'static str {
        "sm_rolled"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_rolled"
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
        let length = |key, v| row(key, FieldValue::Length(v));
        let cone = x.other.is_some();
        let whole = self.round.is_none_or(|r| r.whole);
        let choice = |key, options, selected| {
            let value = FieldValue::Choice { options, selected };
            row(key, value)
        };
        let mut rows = vec![
            row(
                SKETCH,
                FieldValue::Slot {
                    filled: x.sketch.map(Pick::Feature),
                    active: true,
                },
            ),
            choice(FORM, FORMS, usize::from(cone)),
            choice(
                SIZE,
                SIZES,
                match x.size {
                    SmRollSize::Outer => 0,
                    SmRollSize::Middle => 1,
                    SmRollSize::Inner => 2,
                },
            ),
        ];
        if let Some(other) = x.other {
            rows.push(length(OTHER, other));
        }
        rows.push(length(LENGTH, x.length));
        if whole {
            rows.push(length(SLIT, x.slit));
            rows.push(row(SEAM, FieldValue::Angle(x.seam)));
        }
        rows.push(row(REVERSE, FieldValue::Bool(x.reverse)));
        rows.push(more_heading());
        if cone {
            rows.push(choice(LEVEL, LEVELS, usize::from(x.level)));
        } else {
            rows.push(length(BACK, x.back));
            if !whole {
                rows.push(length(START, x.straight[0]));
                rows.push(length(END, x.straight[1]));
            }
        }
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
        let drawn = self.round.map_or(50.0, |r| 2.0 * r.radius);
        let x = &mut self.data;
        match (key, value) {
            (SKETCH, FieldValue::Slot { filled: None, .. }) => x.sketch = None,
            (FORM, FieldValue::Choice { selected: 1, .. }) => {
                x.other.get_or_insert(0.6 * drawn);
            }
            (FORM, FieldValue::Choice { .. }) => x.other = None,
            (SIZE, FieldValue::Choice { selected, .. }) => {
                x.size = match selected {
                    1 => SmRollSize::Middle,
                    2 => SmRollSize::Inner,
                    _ => SmRollSize::Outer,
                }
            }
            (OTHER, FieldValue::Length(v)) => x.other = Some(v),
            (LENGTH, FieldValue::Length(v)) => x.length = v,
            (LEVEL, FieldValue::Choice { selected, .. }) => x.level = selected == 1,
            (SLIT, FieldValue::Length(v)) => x.slit = v,
            (SEAM, FieldValue::Angle(v)) => x.seam = v,
            (REVERSE, FieldValue::Bool(b)) => x.reverse = b,
            (BACK, FieldValue::Length(v)) => x.back = v,
            (START, FieldValue::Length(v)) => x.straight[0] = v,
            (END, FieldValue::Length(v)) => x.straight[1] = v,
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
            "Rolled Wall",
            FeatureKind::SmRolled(self.told()),
        );
        Ok(Flow::Finish)
    }
}
