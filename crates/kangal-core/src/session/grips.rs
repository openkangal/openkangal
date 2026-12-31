// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grips: the arrows of the running command that set the numbers of its
//! dialog (docs/design/grips.md). The command says where they stand
//! (`Command::grips`); the front end draws them and reports the cursor
//! (`grip_start`, `grip_move`, `grip_end`); a script sets one with
//! `move_grip`. The journal has the row and its value and nothing of the
//! drag, so what was pulled replays like what was typed.

use super::Session;
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::grip::{Catch, Grip, Hold, Pointer, Rounding, Way};
use crate::i18n::tr;
use crate::kernel::brep::Solid;
use crate::kernel::surface::Surface;
use crate::naming::FaceName;
use crate::options::grips::{CATCHES, STEP};
use crate::params::ParamKind;
use crate::units::Quantity;
use glam::DVec3;

/// The sine under which a face stands square to an arrow.
const SQUARE: f64 = 1e-6;

/// A grip as front ends show it.
#[derive(Clone, Debug)]
pub struct ShownGrip {
    pub grip: Grip,
    /// The value of its row; of an arrow to click 1 where the row is on.
    pub value: f64,
    /// The value as it reads beside the arrow, with what it caught on.
    pub text: String,
    /// A formula gives the value: it is shown and not pulled.
    pub driven: bool,
    /// It is being dragged.
    pub held: bool,
}

/// Where a script moves a grip to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripTo {
    /// A value as stored (mm, radians).
    Value(f64),
    /// The place nearest to a point of space.
    Point(DVec3),
}

/// A drag in progress.
#[derive(Clone, Debug)]
pub(crate) struct Held {
    hold: Hold,
    /// The command it belongs to and the row as it was at the press.
    command: &'static str,
    row: FieldValue,
    rounding: Rounding,
    catches: Vec<Catch<String>>,
    now: f64,
    on: Option<usize>,
}

fn number(value: &FieldValue) -> Option<f64> {
    match *value {
        FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => Some(v),
        FieldValue::Integer { value, .. } => Some(value as f64),
        FieldValue::Bool(on) => Some(f64::from(u8::from(on))),
        _ => None,
    }
}

impl Session {
    /// The grips of the running command: of the rows its dialog shows and
    /// that take a value now.
    pub fn grips(&self) -> Vec<ShownGrip> {
        let (Some(cmd), Some(rows)) = (self.active_command(), self.dialog()) else {
            return Vec::new();
        };
        let mut all = cmd.grips(&self.cx);
        let held = self.grip.as_ref().filter(|h| h.command == cmd.id());
        // A value the shape cannot be made with takes no grip out of the hand.
        if let Some(h) = held {
            if !all.iter().any(|g| g.field == h.hold.grip.field) {
                all.push(h.hold.grip);
            }
        }
        all.retain(Grip::is_sound);
        let format = self.number_format();
        all.into_iter()
            .filter_map(|grip| {
                let row = rows.iter().find(|r| r.key == grip.field)?;
                let flips = matches!(row.value, FieldValue::Bool(_));
                if flips != matches!(grip.way, Way::Flip { .. }) || !self.field_enabled(grip.field)
                {
                    return None;
                }
                let value = number(&row.value)?;
                let held = held.filter(|h| h.hold.grip.field == grip.field);
                let mut text = match self.field_quantity(row) {
                    Some(q) => format.text(q, value),
                    None => tr(self.lang, grip.field).to_owned(),
                };
                if let Some(on) = held.and_then(|h| Some(&h.catches[h.on?].what)) {
                    text = format!("{text}  ({on})");
                }
                Some(ShownGrip {
                    value,
                    text,
                    driven: self.field_is_driven(grip.field),
                    held: held.is_some(),
                    grip,
                })
            })
            .collect()
    }

    /// The primary button went down on the grip of row `field`: true when
    /// it follows the cursor from now on.
    pub fn grip_start(&mut self, field: &str, at: &Pointer) -> bool {
        self.catch_up();
        self.grip = None;
        let Some(shown) = self.grips().into_iter().find(|g| g.grip.field == field) else {
            return false;
        };
        if shown.driven {
            self.error = Some("err_field_driven");
            return false;
        }
        let row = self
            .dialog()
            .and_then(|rows| rows.into_iter().find(|r| r.key == field));
        let (Some(row), Some(command)) = (row, self.active_command().map(|c| c.id())) else {
            return false;
        };
        let Some(hold) = Hold::start(shown.grip, shown.value, at) else {
            return false;
        };
        let quantity = self.field_quantity(&row).unwrap_or(Quantity::Real);
        let format = self.number_format();
        let fixed = self.options().length(&STEP);
        let step =
            (quantity == Quantity::Length && fixed > 0.0).then(|| fixed / format.factor(quantity));
        self.grip = Some(Held {
            catches: self.grip_catches(&shown.grip),
            hold,
            command,
            row: row.value,
            rounding: Rounding {
                format,
                quantity,
                step,
            },
            now: shown.value,
            on: None,
        });
        true
    }

    /// The cursor of a drag moved: the row takes the value under it. Nothing
    /// is recorded before [`Self::grip_end`].
    pub fn grip_move(&mut self, at: &Pointer) {
        let Some(mut held) = self.taken_grip() else {
            return;
        };
        let raw = held.hold.follow(at);
        let (value, on) = held.rounding.apply(&held.hold.grip, raw, at, &held.catches);
        held.on = on;
        let moved = value != held.now;
        held.now = value;
        let row = ParamKind::field_value(value, &held.row);
        let key = held.hold.grip.field;
        self.grip = Some(held);
        if let (true, Some(row)) = (moved, row) {
            self.catch_up();
            self.set_field_unlocked(key, row);
        }
    }

    /// The button was let go: the whole drag is one change of the row.
    pub fn grip_end(&mut self) {
        let Some(held) = self.taken_grip() else {
            return;
        };
        if held.now == held.hold.from {
            return;
        }
        if let Some(row) = ParamKind::field_value(held.now, &held.row) {
            self.set_field(held.hold.grip.field, row);
        }
    }

    /// Esc during a drag, or a number typed instead: the row has the value of
    /// the press again and the command goes on. False when nothing was held.
    pub fn grip_cancel(&mut self) -> bool {
        let Some(held) = self.taken_grip() else {
            return false;
        };
        if held.now != held.hold.from {
            self.catch_up();
            self.set_field_unlocked(held.hold.grip.field, held.row);
        }
        true
    }

    /// The drag, if the command it began in still runs.
    fn taken_grip(&mut self) -> Option<Held> {
        let held = self.grip.take()?;
        (self.active_id() == Some(held.command)).then_some(held)
    }

    /// A click on an arrow that turns something round.
    pub fn click_grip(&mut self, field: &str) {
        let on = self.dialog().and_then(|rows| {
            rows.iter()
                .find(|r| r.key == field)
                .and_then(|r| match r.value {
                    FieldValue::Bool(on) => Some(on),
                    _ => None,
                })
        });
        if let Some(on) = on {
            self.set_field(field, FieldValue::Bool(!on));
        }
    }

    /// Moves the grip of row `field` as a drag of it does; refused (a text
    /// key) where there is no such grip, a formula gives the value, or the
    /// value lies past the end of its range.
    pub fn move_grip(&mut self, field: &str, to: GripTo) -> Result<(), &'static str> {
        self.catch_up();
        let shown = self.grips().into_iter().find(|g| g.grip.field == field);
        let shown = shown.ok_or("err_grip_none")?;
        if shown.driven {
            return Err("err_field_driven");
        }
        let grip = shown.grip;
        if matches!(grip.way, Way::Flip { .. }) {
            self.click_grip(field);
            return Ok(());
        }
        let value = match to {
            GripTo::Value(v) => Some(v).filter(|v| v.is_finite()),
            GripTo::Point(p) => grip.value_at(p, shown.value),
        };
        let value = value.ok_or("err_grip_place")?;
        if value < grip.range.0 || value > grip.range.1 {
            return Err("err_grip_range");
        }
        let rows = self.dialog().unwrap_or_default();
        let row = rows.iter().find(|r| r.key == field);
        let row = row.and_then(|r| ParamKind::field_value(value, &r.value));
        self.set_field(field, row.ok_or("err_grip_none")?);
        Ok(())
    }

    /// What a drag of `grip` can catch on: of every solid shown the faces
    /// square to the line and the axes across it, then the vertices and the
    /// middles of edges. The body of the feature being redefined counts as it
    /// is before the feature, so that an arrow never catches on its own face.
    fn grip_catches(&self, grip: &Grip) -> Vec<Catch<String>> {
        let kinds = self.options().choice(&CATCHES);
        let Way::Line { at, dir } = grip.way else {
            return Vec::new();
        };
        if kinds == 0 {
            return Vec::new();
        }
        let build = &self.cx.build;
        let me = self.active_command().and_then(|c| c.editing());
        let own = me
            .and_then(|f| self.cx.doc.body_of(f))
            .map(|b| build.home(b));
        let mut out = Vec::new();
        let mut take = |solid: &Solid, faces: &[FaceName]| {
            self.catches_of(solid, faces, (at, dir), grip.per, kinds == 2, &mut out)
        };
        for s in self.visible().solids {
            if Some(s.feature) != own {
                take(&s.solid, &s.faces);
            }
        }
        if let Some(body) = me.and_then(|f| build.input(&self.cx.doc, Some(f))) {
            take(&body.solid, &body.faces);
        }
        // A face is named rather than a corner of it.
        out.sort_by_key(|(rank, _)| *rank);
        out.into_iter().map(|(_, c)| c).collect()
    }

    fn catches_of(
        &self,
        solid: &Solid,
        faces: &[FaceName],
        (at, dir): (DVec3, DVec3),
        per: f64,
        points: bool,
        out: &mut Vec<(u8, Catch<String>)>,
    ) {
        let mut take = |rank: u8, key: &str, by: Option<FeatureId>, p: DVec3| {
            let name = by.and_then(|f| self.cx.doc.feature(f)).map(|f| &f.name);
            let name = name.map_or("", |n| n.as_str());
            let what = tr(self.lang, key).replacen("{}", name, 1);
            let value = per * dir.dot(p - at);
            out.push((rank, Catch { value, what }));
        };
        for (i, face) in solid.faces.iter().enumerate() {
            let by = faces.get(i).map(|n| n.feature);
            match &face.surface {
                Surface::Plane(p) if p.normal().cross(dir).length() < SQUARE => {
                    take(0, "grip_on_face", by, p.origin)
                }
                Surface::Cylinder(c) if c.frame.z.dot(dir).abs() < SQUARE => {
                    take(1, "grip_on_axis", by, c.frame.origin)
                }
                Surface::Cone(c) if c.frame.z.dot(dir).abs() < SQUARE => {
                    take(1, "grip_on_axis", by, c.frame.origin)
                }
                _ => {}
            }
        }
        if points {
            for p in &solid.vertices {
                take(2, "grip_on_vertex", None, *p);
            }
            for e in solid.edges.iter().filter(|e| !e.seam && !e.is_closed()) {
                take(3, "grip_on_middle", None, e.eval(0.5 * (e.t0 + e.t1)));
            }
        }
    }
}
