// SPDX-License-Identifier: AGPL-3.0-or-later
//! Animate Constraint: a dimension runs from one value to another and the
//! sketch moves with it (docs/design/sketch-options.md, "Animate Constraint").
//! The moving sketch is a preview; the document stays as it is until Keep.

use super::edit_dimensions::dimensions_of;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem, Unit,
};
use crate::constrain;
use crate::doc::FeatureId;
use crate::sketch::{ConstraintId, Sketch, SketchEntity};

const LIST: &str = "f_anim_dimensions";
const VALUE: &str = "f_anim_value";
const FROM: &str = "f_anim_from";
const TO: &str = "f_anim_to";
const STATE: &str = "f_anim_state";
const PLAY: &str = "f_anim_play";
const PAUSE: &str = "f_anim_pause";
const SECONDS: &str = "f_anim_seconds";
const WAY: &str = "f_anim_way";
const BACK: &str = "f_anim_back";
const FORWARD: &str = "f_anim_forward";
const STEPS: &str = "f_anim_steps";
const RESET: &str = "f_anim_reset";
const KEEP: &str = "f_anim_keep";

/// How Play goes on at the end.
const WAYS: &[&str] = &["anim_once", "anim_again", "anim_to_and_fro"];
const AGAIN: usize = 1;
const TO_AND_FRO: usize = 2;

/// A dimension that can be run, with its range.
struct Row {
    id: ConstraintId,
    name: String,
    angle: bool,
    from: f64,
    to: f64,
}

pub struct Animate {
    sketch: Option<FeatureId>,
    rows: Vec<Row>,
    chosen: usize,
    /// The sketch as it was, and as the value has it now.
    start: Option<Sketch>,
    moved: Option<Sketch>,
    value: f64,
    /// The parts of the range one step goes, and how long the whole takes.
    steps: i64,
    seconds: f64,
    way: usize,
    playing: bool,
    back: bool,
    /// The sketch cannot take the next value.
    stuck: bool,
}

impl Default for Animate {
    fn default() -> Self {
        Animate {
            sketch: None,
            rows: Vec::new(),
            chosen: 0,
            start: None,
            moved: None,
            value: 0.0,
            steps: 40,
            seconds: 4.0,
            way: TO_AND_FRO,
            playing: false,
            back: false,
            stuck: false,
        }
    }
}

/// The sketch with dimension `id` at `value`; `None` where it cannot be.
fn at(sketch: &Sketch, id: ConstraintId, value: f64) -> Option<Sketch> {
    let mut trial = sketch.clone();
    let c = trial.constraints.iter_mut().find(|c| c.id == id)?;
    c.kind.set_value(value);
    constrain::solve(&mut trial, &[])
        .conflicting
        .is_empty()
        .then_some(trial)
}

impl Animate {
    fn row(&self) -> Option<&Row> {
        self.rows.get(self.chosen)
    }

    /// Takes dimension `row`, at the value it has.
    fn choose(&mut self, cx: &mut Cx, row: usize) {
        self.chosen = row;
        self.reset();
        cx.selection.clear();
        if let (Some(sketch), Some(row)) = (self.sketch, self.row()) {
            cx.selection
                .push(SelItem::Constraint { sketch, id: row.id });
        }
    }

    fn reset(&mut self) {
        self.playing = false;
        self.back = false;
        self.stuck = false;
        self.moved = None;
        let own = self.row().and_then(|r| {
            let c = self.start.as_ref()?.constraint(r.id)?;
            Some(c.kind.value()?.abs())
        });
        self.value = own.unwrap_or_default();
    }

    /// Runs to `to` in small steps, so the sketch keeps to its branch;
    /// stops at the last value it can take.
    fn drive(&mut self, to: f64) {
        let Some(row) = self.row() else {
            return;
        };
        let (id, lo, hi) = (row.id, row.from.min(row.to), row.from.max(row.to));
        let Some(start) = &self.start else {
            return;
        };
        let step = ((hi - lo) / self.steps as f64).max(1.0e-9);
        let n = ((to - self.value).abs() / step).ceil().clamp(1.0, 1000.0) as usize;
        let from = self.value;
        self.stuck = false;
        for k in 1..=n {
            let v = from + (to - from) * k as f64 / n as f64;
            let now = self.moved.as_ref().unwrap_or(start);
            match at(now, id, v) {
                Some(moved) => {
                    self.moved = Some(moved);
                    self.value = v;
                }
                None => {
                    self.stuck = true;
                    self.playing = false;
                    return;
                }
            }
        }
    }

    /// Where the range ends in the direction it runs now.
    fn end(&self) -> f64 {
        let (from, to) = self.row().map_or((0.0, 0.0), |r| (r.from, r.to));
        if self.back {
            from
        } else {
            to
        }
    }
}

impl Command for Animate {
    fn id(&self) -> &'static str {
        "animate_constraint"
    }

    fn prompt(&self) -> &'static str {
        "prompt_animate_constraint"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        self.sketch = Some(id);
        self.start = cx.doc.sketch(id).cloned();
        self.rows = dimensions_of(cx, id)
            .into_iter()
            .map(|d| Row {
                id: d.id,
                name: d.name,
                angle: d.angle,
                from: 0.5 * d.value,
                to: 1.5 * d.value,
            })
            .collect();
        let picked = cx.selection.iter().find_map(|i| match i {
            SelItem::Constraint { sketch, id: c } if *sketch == id => Some(*c),
            _ => None,
        });
        let row = self.rows.iter().position(|r| Some(r.id) == picked);
        self.choose(cx, row.unwrap_or(0));
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let button = |key, enabled| field(key, FieldValue::Button { enabled });
        let Some(row) = self.row() else {
            return vec![field(STATE, FieldValue::Info("no_dimensions"))];
        };
        let size = |v| {
            if row.angle {
                FieldValue::Angle(v)
            } else {
                FieldValue::Length(v)
            }
        };
        let mut out = vec![
            field(
                LIST,
                FieldValue::List {
                    rows: self.rows.len(),
                    selected: Some(self.chosen),
                },
            ),
            field(FROM, size(row.from)),
            field(TO, size(row.to)),
            field(
                VALUE,
                FieldValue::Slider {
                    value: self.value,
                    min: row.from.min(row.to),
                    max: row.from.max(row.to),
                    unit: if row.angle { Unit::Angle } else { Unit::Length },
                },
            ),
        ];
        if self.stuck {
            out.push(field(STATE, FieldValue::Info("anim_stuck")));
        }
        out.extend([
            button(if self.playing { PAUSE } else { PLAY }, row.from != row.to),
            field(SECONDS, FieldValue::Number(self.seconds)),
            field(
                WAY,
                FieldValue::Choice {
                    options: WAYS,
                    selected: self.way,
                },
            ),
            button(BACK, true),
            button(FORWARD, true),
            field(
                STEPS,
                FieldValue::Integer {
                    value: self.steps,
                    min: 1,
                    max: 1000,
                },
            ),
            button(RESET, self.moved.is_some()),
            button(KEEP, self.moved.is_some()),
        ]);
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let text = |r: &Row, k: usize| {
            let own = self.start.as_ref().and_then(|s| s.constraint(r.id));
            let own = own.and_then(|c| c.kind.value()).unwrap_or_default().abs();
            let v = if k == self.chosen { self.value } else { own };
            if r.angle {
                format!("{}: {}°", r.name, number_text(v.to_degrees(), 3))
            } else {
                format!("{}: {} mm", r.name, number_text(v, 3))
            }
        };
        self.rows
            .iter()
            .enumerate()
            .map(|(k, r)| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(text(r, k)),
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (LIST, Some(row)) = (key, row.filter(|r| *r < self.rows.len())) {
            self.choose(cx, row);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (VALUE, FieldValue::Slider { value, .. }) if value.is_finite() => {
                self.drive(value);
                let done = (self.value - self.end()).abs() <= 1.0e-9;
                if done && self.way == TO_AND_FRO {
                    self.back = !self.back;
                } else if done && self.way != AGAIN {
                    self.playing = false;
                }
            }
            (FROM | TO, FieldValue::Length(v) | FieldValue::Angle(v)) if v.is_finite() => {
                if let Some(r) = self.rows.get_mut(self.chosen) {
                    let at = if key == FROM { &mut r.from } else { &mut r.to };
                    *at = v.max(0.0);
                }
                self.playing = false;
            }
            (SECONDS, FieldValue::Number(v)) if v.is_finite() => {
                self.seconds = v.clamp(0.1, 3600.0);
            }
            (STEPS, FieldValue::Integer { value, .. }) => self.steps = value.clamp(1, 1000),
            (WAY, FieldValue::Choice { selected, .. }) => {
                self.way = selected.min(TO_AND_FRO);
                self.back = false;
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some((from, to)) = self.row().map(|r| (r.from, r.to)) else {
            return Ok(Flow::Continue);
        };
        let step = (to - from) / self.steps as f64;
        let (lo, hi) = (from.min(to), from.max(to));
        match key {
            PLAY => {
                // From the start once it has reached the end; a value
                // outside the range comes into it.
                if (self.value - to).abs() <= 1.0e-9 && self.way != TO_AND_FRO {
                    self.drive(from);
                } else if !(lo..=hi).contains(&self.value) {
                    self.drive(self.value.clamp(lo, hi));
                }
                self.playing = !self.stuck;
            }
            PAUSE => self.playing = false,
            BACK | FORWARD => {
                self.playing = false;
                let by = if key == BACK { -step } else { step };
                self.drive((self.value + by).clamp(lo, hi));
            }
            RESET => self.reset(),
            KEEP => {
                self.playing = false;
                if let (Some(id), Some(moved)) = (self.sketch, self.moved.take()) {
                    cx.doc.checkpoint();
                    if let Some(s) = cx.doc.sketch_mut(id) {
                        *s = moved.clone();
                    }
                    self.start = Some(moved);
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        let row = self.row().filter(|_| self.playing)?;
        let (min, max) = (row.from.min(row.to), row.from.max(row.to));
        let end = self.end();
        let far = (max - min) * seconds / self.seconds;
        let left = end - self.value;
        let value = if left.abs() <= 1.0e-9 && self.way == AGAIN {
            row.from
        } else {
            self.value + left.signum() * far.min(left.abs())
        };
        Some((
            VALUE,
            FieldValue::Slider {
                value,
                min,
                max,
                unit: if row.angle { Unit::Angle } else { Unit::Length },
            },
        ))
    }

    /// The sketch where the value has it.
    fn rubber(&self) -> Vec<SketchEntity> {
        self.moved.as_ref().map_or_else(Vec::new, |s| {
            s.elements.iter().map(|e| e.curve.clone()).collect()
        })
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
