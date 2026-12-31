// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the Cage Skin dialog: the start while nothing was shaped, then
//! what is picked and what is done to it, then how the skin is made.

use super::edits::{Act, What};
use super::{CageCommand, Laid, Slot};
use crate::cage_skin::{ENDLESS, MOST_ROUNDS};
use crate::command::{Field, FieldValue, Unit};

pub(super) const PICKED: &str = "f_cage_picked";
pub(super) const APPLY: &str = "f_cage_apply";
pub(super) const BACK: &str = "f_cage_back";
pub(super) const ALL: &str = "f_cage_all";
pub(super) const NONE: &str = "f_cage_none";
pub(super) const ANEW: &str = "f_cage_anew";
pub(super) const LAY: &str = "f_cage_lay";
const OUTLINE: &str = "f_cage_outline";
const SHAPE: &str = "f_cage_shape";
const MIRROR: &str = "f_cage_mirror";
const SHARP_MIDDLE: &str = "f_cage_sharp_middle";
const WHAT: &str = "f_cage_what";
const ACT: &str = "f_cage_act";
const BY: [&str; 3] = ["f_cage_by_x", "f_cage_by_y", "f_cage_by_z"];
const REACH: &str = "f_cage_reach";
const DISTANCE: &str = "f_cage_distance";
const SHARE: &str = "f_cage_share";
const SHARP: &str = "f_cage_sharp";
const AT_SKIN: &str = "f_cage_at_skin";
const THROUGH: &str = "f_cage_through";
const ROUNDS: &str = "f_cage_rounds";
const SHOW_ODD: &str = "f_cage_show_odd";

pub(super) fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

pub(super) fn whole(key: &'static str, n: usize, min: usize, max: usize) -> Field {
    let [value, min, max] = [n, min, max].map(|x| x as i64);
    row(key, FieldValue::Integer { value, min, max })
}

fn button(key: &'static str, enabled: bool) -> Field {
    row(key, FieldValue::Button { enabled })
}

fn slot(c: &CageCommand, key: &'static str, slot: Slot) -> Field {
    let value = FieldValue::Slot {
        filled: c.picks[slot as usize],
        active: c.slot == slot,
    };
    row(key, value)
}

pub(super) fn rows(c: &CageCommand) -> Vec<Field> {
    let mut rows = Vec::new();
    if c.is_shaped {
        rows.push(button(ANEW, true));
    } else {
        rows.extend(c.start.rows());
        if c.start.is_outline() {
            rows.push(slot(c, OUTLINE, Slot::Outline));
        }
        if c.start.is_shape() {
            rows.push(slot(c, SHAPE, Slot::Shape));
            rows.push(button(LAY, c.shape.is_some()));
            rows.extend(c.laid.iter().flat_map(told));
        }
    }
    let selected = What::ALL.iter().position(|w| *w == c.what).unwrap_or(0);
    let options = What::LABELS;
    rows.push(row(WHAT, FieldValue::Choice { options, selected }));
    rows.push(row(PICKED, FieldValue::Edit));
    rows.push(button(ALL, true));
    rows.push(button(NONE, c.taken.iter().next().is_some()));
    let selected = Act::ALL.iter().position(|a| *a == c.act).unwrap_or(0);
    let options = Act::LABELS;
    rows.push(row(ACT, FieldValue::Choice { options, selected }));
    let v = &c.values;
    match c.act {
        Act::Move => {
            let by = BY.into_iter().zip(v.by);
            rows.extend(by.map(|(key, x)| row(key, FieldValue::Length(x))));
        }
        Act::PushOut => rows.push(row(DISTANCE, FieldValue::Length(v.distance))),
        Act::Cut => rows.push(slider(SHARE, v.share, 0.05, 0.95)),
        Act::Sharpen => rows.push(slider(SHARP, v.sharp, 0.0, ENDLESS)),
        _ => {}
    }
    let fits = c.act.to().contains(&c.what) && c.taken.iter().next().is_some();
    rows.push(button(APPLY, fits));
    rows.push(button(BACK, !c.back.is_empty()));
    rows.push(row(REACH, FieldValue::Length(v.reach)));
    rows.push(row(THROUGH, FieldValue::Bool(c.data.through)));
    if !c.data.through {
        rows.push(row(AT_SKIN, FieldValue::Bool(c.at_skin)));
    }
    rows.push(slot(c, MIRROR, Slot::Mirror));
    if c.data.mirror.is_some() {
        rows.push(row(SHARP_MIDDLE, FieldValue::Bool(c.data.sharp_middle)));
    }
    rows.push(whole(ROUNDS, c.data.rounds, 0, MOST_ROUNDS));
    if !c.odd.is_empty() {
        rows.push(row("f_cage_odd", FieldValue::Count(c.odd.len())));
        rows.push(row(SHOW_ODD, FieldValue::Bool(c.shows_odd)));
        let angle = FieldValue::Reading {
            value: c.angle,
            unit: Unit::Angle,
            approx: true,
        };
        rows.push(row("f_cage_angle", angle));
    }
    rows
}

/// How well the cage laid round a shape fits it.
fn told(laid: &Laid) -> [Field; 5] {
    let length = |value| FieldValue::Reading {
        value,
        unit: Unit::Length,
        approx: true,
    };
    [
        row("f_cage_laid_faces", FieldValue::Count(laid.faces)),
        row("f_cage_laid_size", length(laid.size)),
        row("f_cage_laid_mean", length(laid.off.rms)),
        row("f_cage_laid_worst", length(laid.off.worst)),
        row("f_cage_laid_wall", length(laid.wall)),
    ]
}

fn slider(key: &'static str, value: f64, min: f64, max: f64) -> Field {
    let unit = Unit::Of(crate::units::Quantity::Real);
    let value = FieldValue::Slider {
        value,
        min,
        max,
        unit,
    };
    row(key, value)
}

/// Takes the value of a row; whether it says how the cage begins.
pub(super) fn set(c: &mut CageCommand, key: &str, value: FieldValue) -> bool {
    if !c.is_shaped && c.start.set(key, &value) {
        if key == super::start::FROM {
            c.slot = if c.start.is_outline() {
                Slot::Outline
            } else if c.start.is_shape() {
                Slot::Shape
            } else {
                Slot::Mirror
            };
        }
        return true;
    }
    match (key, value) {
        (SHAPE, FieldValue::Slot { filled, active }) => {
            if active {
                c.slot = Slot::Shape;
            }
            if filled.is_none() && c.shape.take().is_some() {
                return true;
            }
        }
        (OUTLINE | MIRROR, FieldValue::Slot { filled, active }) => {
            let slot = if key == MIRROR {
                Slot::Mirror
            } else {
                Slot::Outline
            };
            if active {
                c.slot = slot;
            }
            if filled.is_none() && c.held(slot).is_some() {
                if slot == Slot::Mirror {
                    c.keep();
                }
                *c.held(slot) = None;
                return slot == Slot::Outline;
            }
        }
        (WHAT, FieldValue::Choice { selected, .. }) => {
            c.taken_of(What::ALL.get(selected).copied().unwrap_or(c.what));
        }
        (ACT, FieldValue::Choice { selected, .. }) => {
            c.act = Act::ALL.get(selected).copied().unwrap_or(c.act);
            if !c.act.to().contains(&c.what) {
                c.taken_of(c.act.to()[0]);
            }
        }
        (key, FieldValue::Length(x)) if BY.contains(&key) => {
            let k = BY.iter().position(|b| *b == key).unwrap_or(0);
            c.values.by[k] = x;
        }
        (REACH, FieldValue::Length(x)) => c.values.reach = x.max(0.0),
        (DISTANCE, FieldValue::Length(x)) => c.values.distance = x,
        (SHARE, FieldValue::Slider { value, .. }) => c.values.share = value.clamp(0.05, 0.95),
        (SHARP, FieldValue::Slider { value, .. }) => c.values.sharp = value.clamp(0.0, ENDLESS),
        (AT_SKIN, FieldValue::Bool(b)) => c.at_skin = b,
        (THROUGH, FieldValue::Bool(b)) => c.data.through = b,
        (SHARP_MIDDLE, FieldValue::Bool(b)) => c.data.sharp_middle = b,
        (SHOW_ODD, FieldValue::Bool(b)) => c.shows_odd = b,
        (ROUNDS, FieldValue::Integer { value, .. }) => {
            c.data.rounds = value.clamp(0, MOST_ROUNDS as i64) as usize;
        }
        _ => {}
    }
    false
}

impl CageCommand {
    /// Handles at things of another kind; what was picked is no number of
    /// theirs.
    fn taken_of(&mut self, what: What) {
        if what != self.what {
            self.what = what;
            self.taken.clear();
        }
    }
}
