// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend From Flat (Generative Sheetmetal Design): the Bend From Flat
//! Definition dialog (docs/design/sheetmetal-flanges.md). Each line of a
//! sketch drawn on a wall becomes the middle of a bend; the flat pattern
//! keeps the outline it had. The dialog opens with the Profile box empty
//! and waits.

use super::feature::{self, Outcome};
use super::sm_options;
use crate::body::Failure;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SmBendFromFlat};
use crate::i18n::Lang;
use crate::sheet_metal::{SmBendLine, SmLineAngle};
use crate::sketch::ElementId;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const PROFILE: &str = "f_sm_bend_profile";
const ANGLE: &str = "f_sm_bend_angle";
const REVERSE: &str = "f_sm_bend_reverse";
const FLIP: &str = "f_sm_bend_flip_fixed";
const OWN_RADIUS: &str = "f_sm_bend_own_radius";
const RADIUS: &str = "f_sm_bend_radius_own";
const LINE: &str = "f_sm_bend_line";
const LINES: &[&str] = &[
    "sm_line_middle",
    "sm_line_start",
    "sm_line_end",
    "sm_line_outer",
];
const WHICH: &str = "f_sm_bend_which";
const OWN_ANGLE: &str = "f_sm_bend_own_angle";
const LINE_ANGLE: &str = "f_sm_bend_line_angle";
const HEIGHT: &str = "f_sm_joggle_height";
const NOTE: &str = "f_sm_bend_state";

/// The inputs a result was computed from.
struct Computed {
    data: SmBendFromFlat,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Bend From Flat Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SmBendFromFlatCommand {
    editing: Option<FeatureId>,
    data: SmBendFromFlat,
    /// The lines of the sketch, as of the last update, and which of them the
    /// rows of an angle of its own show.
    lines: Vec<ElementId>,
    which: usize,
    computed: Option<Computed>,
    /// The part's bend radius, shown while the bend has none of its own.
    part_radius: f64,
    /// The K factor its bends get, and who decided it.
    decided: sm_options::Decided,
}

impl SmBendFromFlatCommand {
    /// A new Joggle: two bends on every line.
    pub fn joggle(doc: &crate::doc::Document) -> Self {
        let (thickness, radius) =
            (doc.sheet_parameters()).map_or((2.0, 4.0), |(_, p)| (p.thickness, p.bend_radius));
        SmBendFromFlatCommand {
            data: SmBendFromFlat::joggle(thickness, radius),
            ..SmBendFromFlatCommand::default()
        }
    }

    pub fn edit(id: FeatureId, data: &SmBendFromFlat) -> Self {
        SmBendFromFlatCommand {
            editing: Some(id),
            data: data.clone(),
            lines: Vec::new(),
            which: 0,
            computed: None,
            part_radius: 0.0,
            decided: sm_options::Decided::default(),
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
        self.outcome().failure()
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
            Outcome::Missing("err_sm_bend_no_sketch")
        } else {
            Outcome::noted(crate::sheet_metal::preview_noted(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmBendFromFlat(self.data.clone()),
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

impl Command for SmBendFromFlatCommand {
    fn id(&self) -> &'static str {
        match self.data.step {
            Some(_) => "sm_joggle",
            None => "sm_bend_from_flat",
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_bend_profile"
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

    fn refined(&self) -> bool {
        let usual = match self.data.step {
            Some(_) => SmBendLine::Start,
            None => SmBendLine::Middle,
        };
        self.data.line != usual || self.data.k_factor.is_some() || !self.data.angles.is_empty()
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
                key: ANGLE,
                value: FieldValue::Angle(self.data.angle),
            },
            Field {
                key: REVERSE,
                value: FieldValue::Bool(self.data.reverse),
            },
            Field {
                key: FLIP,
                value: FieldValue::Bool(self.data.flip_fixed),
            },
            Field {
                key: OWN_RADIUS,
                value: FieldValue::Bool(self.data.radius.is_some()),
            },
            Field {
                key: RADIUS,
                value: FieldValue::Length(self.data.radius.unwrap_or(self.part_radius)),
            },
        ];
        if let Some(height) = self.data.step {
            rows.insert(
                1,
                Field {
                    key: HEIGHT,
                    value: FieldValue::Length(height),
                },
            );
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        // One line has the angle above.
        if let (Some(line), true) = (self.lines.get(self.which), self.lines.len() > 1) {
            let own = self.data.angles.iter().any(|a| a.line == *line);
            let row = |key, value| Field { key, value };
            rows.push(row(
                WHICH,
                FieldValue::Integer {
                    value: self.which as i64 + 1,
                    min: 1,
                    max: self.lines.len() as i64,
                },
            ));
            rows.push(row(OWN_ANGLE, FieldValue::Bool(own)));
            if own {
                rows.push(row(
                    LINE_ANGLE,
                    FieldValue::Angle(self.data.angle_of(*line)),
                ));
            }
        }
        rows.push(Field {
            key: LINE,
            value: FieldValue::Choice {
                options: LINES,
                selected: match self.data.line {
                    SmBendLine::Middle => 0,
                    SmBendLine::Start => 1,
                    SmBendLine::End => 2,
                    SmBendLine::Outer => 3,
                },
            },
        });
        rows.extend(sm_options::k_rows(&self.data.k_factor, self.decided.k()));
        rows
    }

    /// The radius row is the part's until the bend has a radius of its own.
    fn field_enabled(&self, key: &str) -> bool {
        (key != RADIUS || self.data.radius.is_some())
            && sm_options::enabled(&None, &self.data.k_factor, key)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let decided = self.decided.text(key, lang);
        decided.unwrap_or_else(|| feature::note_text(key, NOTE, self.note(), lang))
    }

    fn sync(&mut self, cx: &mut Cx) {
        let sketch = self.data.sketch.and_then(|id| cx.doc.sketch(id));
        self.lines = sketch.map_or_else(Vec::new, |s| {
            s.profile_elements().iter().map(|e| e.id).collect()
        });
        self.which = self.which.min(self.lines.len().saturating_sub(1));
        if let Some((_, p)) = cx.doc.sheet_parameters() {
            self.part_radius = p.bend_radius;
            self.decided = sm_options::Decided::of(crate::sheet_metal::flat_bend_k(p, &self.data));
        }
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PROFILE, FieldValue::Slot { filled: None, .. }) => {
                self.data.sketch = None;
                self.data.angles.clear();
            }
            (HEIGHT, FieldValue::Length(v)) if self.data.step.is_some() => self.data.step = Some(v),
            (WHICH, FieldValue::Integer { value, .. }) => {
                self.which = usize::try_from(value - 1).unwrap_or(0);
            }
            (OWN_ANGLE | LINE_ANGLE, value) => {
                let Some(line) = self.lines.get(self.which).copied() else {
                    return;
                };
                let angle = match value {
                    FieldValue::Bool(true) => Some(self.data.angle_of(line)),
                    FieldValue::Angle(v) => Some(v),
                    _ => None,
                };
                self.data.angles.retain(|a| a.line != line);
                let own = angle.map(|angle| SmLineAngle { line, angle });
                self.data.angles.extend(own);
            }
            (ANGLE, FieldValue::Angle(v)) => self.data.angle = v,
            (REVERSE, FieldValue::Bool(b)) => self.data.reverse = b,
            (FLIP, FieldValue::Bool(b)) => self.data.flip_fixed = b,
            (OWN_RADIUS, FieldValue::Bool(b)) => {
                self.data.radius = b.then_some(self.data.radius.unwrap_or(self.part_radius))
            }
            (RADIUS, FieldValue::Length(v)) if self.data.radius.is_some() => {
                self.data.radius = Some(v)
            }
            (LINE, FieldValue::Choice { selected, .. }) => {
                self.data.line = match selected {
                    1 => SmBendLine::Start,
                    2 => SmBendLine::End,
                    3 => SmBendLine::Outer,
                    _ => SmBendLine::Middle,
                }
            }
            _ => sm_options::set_k(&mut self.data.k_factor, self.decided.k(), key, value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.sketch(*id).is_some() {
                self.data.angles.clear();
                self.data.sketch = if self.data.sketch == Some(*id) {
                    None
                } else {
                    Some(*id)
                };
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
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            match self.data.step {
                Some(_) => "Joggle",
                None => "Bend From Flat",
            },
            FeatureKind::SmBendFromFlat(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
