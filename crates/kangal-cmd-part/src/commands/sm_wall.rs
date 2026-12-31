// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall (Generative Sheetmetal Design): the Wall Definition dialog
//! (docs/design/sheetmetal-core.md). A plate of the part's thickness from a
//! closed sketch profile, or the walls and bends of an open line
//! (docs/design/sheetmetal-walls.md): the Profile box takes the sketch, Sketch position
//! puts the sketch on one face of the plate (Extreme) or in the middle of
//! its thickness, Invert Material Side sends the thickness the other way. The
//! good side of the sheet stands under More.
//!
//! The dialog opens with the box empty and waits: an empty box is never an
//! error, OK says what is missing. A click on the box makes it active, a
//! click on the active box empties it.

use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SmGoodSide, SmSketchPosition, SmWall, SmWallLine};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const PROFILE: &str = "f_sm_wall_profile";
const POSITION: &str = "f_sm_wall_position";
const INVERT: &str = "f_sm_wall_invert";
const GOOD: &str = "f_sm_wall_good";
const GOODS: &[&str] = &["sm_good_none", "sm_good_bottom", "sm_good_top"];
const LENGTH: &str = "f_sm_wall_length";
const BACK: &str = "f_sm_wall_back";
const STAYS: &str = "f_sm_wall_stays";
const OWN_RADIUS: &str = "f_sm_wall_own_radius";
const RADIUS: &str = "f_sm_wall_radius";
const NOTE: &str = "f_sm_wall_state";

const POSITIONS: &[&str] = &["sm_position_extreme", "sm_position_middle"];

/// The inputs a result was computed from.
struct Computed {
    data: SmWall,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Wall Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SmWallCommand {
    editing: Option<FeatureId>,
    data: SmWall,
    computed: Option<Computed>,
    /// The part's bend radius, shown while the wall has none of its own.
    part_radius: f64,
    /// The wall makes bends itself: its sketch is an open line, or it joins a
    /// sheet there is.
    bends: bool,
    /// The pieces of the open line.
    pieces: usize,
}

impl SmWallCommand {
    pub fn edit(id: FeatureId, data: &SmWall) -> Self {
        SmWallCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmWallCommand::default()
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
            Outcome::Missing("err_sm_wall_no_sketch")
        } else {
            Outcome::noted(crate::sheet_metal::preview_noted(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmWall(self.data.clone()),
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

impl Command for SmWallCommand {
    fn id(&self) -> &'static str {
        "sm_wall"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_wall_profile"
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
        self.data.good != SmGoodSide::None || self.data.line.is_some_and(|l| l.stays > 1)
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
                key: POSITION,
                value: FieldValue::Choice {
                    options: POSITIONS,
                    selected: match self.data.position {
                        SmSketchPosition::Extreme => 0,
                        SmSketchPosition::Middle => 1,
                    },
                },
            },
            Field {
                key: INVERT,
                value: FieldValue::Bool(self.data.invert),
            },
        ];
        let row = |key, value| Field { key, value };
        if let Some(line) = self.data.line {
            rows.push(row(LENGTH, FieldValue::Length(line.length)));
            rows.push(row(BACK, FieldValue::Length(line.back)));
        }
        if self.bends {
            let own = self.data.radius.is_some();
            let radius = self.data.radius.unwrap_or(self.part_radius);
            rows.push(row(OWN_RADIUS, FieldValue::Bool(own)));
            rows.push(row(RADIUS, FieldValue::Length(radius)));
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        if let Some(line) = self.data.line {
            rows.push(row(
                STAYS,
                FieldValue::Integer {
                    value: i64::from(line.stays),
                    min: 1,
                    max: self.pieces.max(1) as i64,
                },
            ));
        }
        rows.push(Field {
            key: GOOD,
            value: FieldValue::Choice {
                options: GOODS,
                selected: match self.data.good {
                    SmGoodSide::None => 0,
                    SmGoodSide::Bottom => 1,
                    SmGoodSide::Top => 2,
                },
            },
        });
        rows
    }

    fn field_enabled(&self, key: &str) -> bool {
        // A middle sketch has the thickness on both sides.
        (key != INVERT || self.data.position == SmSketchPosition::Extreme)
            && (key != RADIUS || self.data.radius.is_some())
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some((_, p)) = cx.doc.sheet_parameters() {
            self.part_radius = p.bend_radius;
        }
        let sketch = self.data.sketch;
        let open = sketch.is_some_and(|s| crate::sheet_metal::is_open_line(&cx.doc, s));
        // The lengths come and go with the open line.
        match (open, self.data.line) {
            (true, None) => self.data.line = Some(SmWallLine::default()),
            (false, Some(_)) if sketch.is_some() => self.data.line = None,
            _ => {}
        }
        self.pieces = sketch
            .and_then(|s| cx.doc.sketch(s))
            .map_or(0, |s| s.profile_elements().len());
        let first = !crate::sheet_metal::follows_a_wall(&cx.doc, self.editing);
        self.bends = open || !first;
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PROFILE, FieldValue::Slot { filled: None, .. }) => self.data.sketch = None,
            (POSITION, FieldValue::Choice { selected, .. }) => {
                self.data.position = if selected == 1 {
                    SmSketchPosition::Middle
                } else {
                    SmSketchPosition::Extreme
                }
            }
            (INVERT, FieldValue::Bool(b)) => self.data.invert = b,
            (OWN_RADIUS, FieldValue::Bool(b)) => {
                self.data.radius = b.then_some(self.data.radius.unwrap_or(self.part_radius))
            }
            (RADIUS, FieldValue::Length(v)) if self.data.radius.is_some() => {
                self.data.radius = Some(v)
            }
            (LENGTH, FieldValue::Length(v)) => {
                if let Some(line) = &mut self.data.line {
                    line.length = v;
                }
            }
            (BACK, FieldValue::Length(v)) => {
                if let Some(line) = &mut self.data.line {
                    line.back = v;
                }
            }
            (STAYS, FieldValue::Integer { value, .. }) => {
                if let Some(line) = &mut self.data.line {
                    line.stays = u32::try_from(value).unwrap_or(1).max(1);
                }
            }
            (GOOD, FieldValue::Choice { selected, .. }) => {
                self.data.good = match selected {
                    1 => SmGoodSide::Bottom,
                    2 => SmGoodSide::Top,
                    _ => SmGoodSide::None,
                }
            }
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
            "Wall",
            FeatureKind::SmWall(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
