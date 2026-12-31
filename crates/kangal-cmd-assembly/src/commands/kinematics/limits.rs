// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialog rows of what drives a joint and how far it goes
//! (docs/design/kinematics.md "Limits"): the command with its limits, and a
//! limit for each motion the command does not drive.

use crate::command::{Field, FieldValue};
use crate::kinematics::{Drive, Joint, JointKind, Motion};

/// The choices of a joint's command.
const DRIVE_NONE: &str = "kin_drive_none";
const DRIVE_ANGLE: &str = "kin_drive_angle";
const DRIVE_LENGTH: &str = "kin_drive_length";

/// The command and the limits of a joint, as a dialog edits them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Limits {
    pub command: Option<Drive>,
    pub stops: Vec<Drive>,
}

/// The rows of a motion's limit: whether it has one, the least and the most.
fn stop_keys(motion: Motion) -> [&'static str; 3] {
    match motion {
        Motion::Angle => ["f_kin_stop_angle", "f_kin_angle_lower", "f_kin_angle_upper"],
        Motion::Length => [
            "f_kin_stop_length",
            "f_kin_length_lower",
            "f_kin_length_upper",
        ],
    }
}

/// What the command row of a joint of `kind` offers.
fn drives(kind: &JointKind) -> &'static [&'static str] {
    match kind.motions() {
        [Motion::Angle, Motion::Length] => &[DRIVE_NONE, DRIVE_ANGLE, DRIVE_LENGTH],
        [Motion::Angle] => &[DRIVE_NONE, DRIVE_ANGLE],
        [Motion::Length] => &[DRIVE_NONE, DRIVE_LENGTH],
        _ => &[DRIVE_NONE],
    }
}

/// `v` of `motion` as an editable row.
fn motion_value(motion: Motion, v: f64) -> FieldValue {
    match motion {
        Motion::Angle => FieldValue::Angle(v),
        Motion::Length => FieldValue::Length(v),
    }
}

impl Limits {
    pub fn of(j: &Joint) -> Limits {
        Limits {
            command: j.command,
            stops: j.stops.clone(),
        }
    }

    pub fn write(&self, j: &mut Joint) {
        j.command = self.command;
        j.stops = self.stops.clone();
    }

    /// The motions of `kind` the command does not drive.
    fn undriven(&self, kind: &JointKind) -> impl Iterator<Item = Motion> {
        let driven = self.command.map(|d| d.motion);
        let motions = kind.motions();
        motions.iter().copied().filter(move |m| Some(*m) != driven)
    }

    /// The rows for a joint of `kind`; none for one without a motion of its
    /// own to drive.
    pub fn fields(&self, kind: &JointKind) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        if kind.motions().is_empty() {
            return Vec::new();
        }
        let row = self
            .command
            .and_then(|d| kind.motions().iter().position(|m| *m == d.motion));
        let mut out = vec![field(
            "f_kin_drive",
            FieldValue::Choice {
                options: drives(kind),
                selected: row.map_or(0, |i| i + 1),
            },
        )];
        if let Some(d) = self.command {
            out.push(field("f_kin_lower", motion_value(d.motion, d.lower)));
            out.push(field("f_kin_upper", motion_value(d.motion, d.upper)));
        }
        for motion in self.undriven(kind) {
            let [on, lower, upper] = stop_keys(motion);
            let stop = self.stops.iter().find(|s| s.motion == motion);
            out.push(field(on, FieldValue::Bool(stop.is_some())));
            if let Some(s) = stop {
                out.push(field(lower, motion_value(motion, s.lower)));
                out.push(field(upper, motion_value(motion, s.upper)));
            }
        }
        out
    }

    /// One of [`Limits::fields`] changed.
    pub fn set(&mut self, kind: &JointKind, key: &str, value: &FieldValue) {
        if let ("f_kin_drive", FieldValue::Choice { selected, .. }) = (key, value) {
            let motion = selected.checked_sub(1).and_then(|i| kind.motions().get(i));
            // The limits stay while the motion does.
            self.command = motion.map(|m| {
                let same = self.command.filter(|d| d.motion == *m);
                let stop = self.stops.iter().find(|s| s.motion == *m).copied();
                same.or(stop).unwrap_or_else(|| Drive::new(*m))
            });
            self.stops.retain(|s| Some(&s.motion) != motion);
            return;
        }
        for motion in [Motion::Angle, Motion::Length] {
            let [on, lower, upper] = stop_keys(motion);
            if let (true, FieldValue::Bool(wanted)) = (key == on, value) {
                self.stops.retain(|s| s.motion != motion);
                if *wanted {
                    self.stops.push(Drive::new(motion));
                }
            }
            let stop = self.stops.iter_mut().find(|s| s.motion == motion);
            set_limit(stop, [lower, upper], key, value);
        }
        set_limit(
            self.command.as_mut(),
            ["f_kin_lower", "f_kin_upper"],
            key,
            value,
        );
    }

    pub fn check(&self) -> Result<(), &'static str> {
        let mut all = self.command.iter().chain(&self.stops);
        if all.all(|d| d.lower < d.upper) {
            Ok(())
        } else {
            Err("err_kin_limits")
        }
    }
}

fn set_limit(drive: Option<&mut Drive>, keys: [&str; 2], key: &str, value: &FieldValue) {
    let (Some(d), FieldValue::Angle(v) | FieldValue::Length(v)) = (drive, value) else {
        return;
    };
    if key == keys[0] {
        d.lower = *v;
    } else if key == keys[1] {
        d.upper = *v;
    }
}
