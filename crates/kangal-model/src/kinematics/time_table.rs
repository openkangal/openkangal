// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command of a joint told by a table over time (docs/design/kinematics.md
//! "Laws"): rows of a time and a value, and how it goes between them.

use super::{Drive, JointId, Motion};
use kangal_motion::{beyond, table, Law};
use serde::{Deserialize, Serialize};

/// How a motion goes from one row of its table to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Between {
    /// It rests at every row.
    #[default]
    Rest,
    /// Through the rows, never beyond them.
    Steady,
    /// Without a jump of its speed or acceleration.
    Smooth,
}

impl Between {
    pub const ALL: [Between; 3] = [Between::Rest, Between::Steady, Between::Smooth];
    /// The i18n keys, in the order of [`Between::ALL`].
    pub const LABELS: &'static [&'static str] =
        &["kin_way_rest", "kin_way_steady", "kin_way_smooth"];

    pub fn index(self) -> usize {
        Between::ALL.iter().position(|b| *b == self).unwrap_or(0)
    }

    pub fn engine(self) -> kangal_motion::Between {
        match self {
            Between::Rest => kangal_motion::Between::Rest,
            Between::Steady => kangal_motion::Between::Steady,
            Between::Smooth => kangal_motion::Between::Smooth,
        }
    }
}

/// What a table goes over in place of the time: the command of another joint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub joint: JointId,
    /// What that command drives.
    pub motion: Motion,
}

/// A value over time, or over the value of another command, by its rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TimeTable {
    /// Seconds (or the value of the other command) and radians or mm, the
    /// first ones rising.
    pub points: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<Over>,
    #[serde(default)]
    pub between: Between,
    /// It begins anew after the last row.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

impl TimeTable {
    /// The table a new one starts from: a quarter turn or 100 mm in a second,
    /// within the limits of the command.
    pub fn first(motion: Motion, [lower, upper]: [f64; 2]) -> TimeTable {
        let far = match motion {
            Motion::Angle => std::f64::consts::FRAC_PI_2,
            Motion::Length => 100.0,
        };
        let within = |v: f64| v.max(lower).min(upper);
        TimeTable {
            points: vec![[0.0, within(0.0)], [1.0, within(far)]],
            ..TimeTable::default()
        }
    }

    /// The table a new one over the command `lead` of `joint` starts from:
    /// from 0 or its lower limit to its upper one.
    pub fn first_over(joint: JointId, lead: Drive, own: Drive) -> TimeTable {
        let mut out = TimeTable::first(own.motion, [own.lower, own.upper]);
        let from = if lead.lower < 0.0 && lead.upper > 0.0 {
            0.0
        } else {
            lead.lower
        };
        (out.points[0][0], out.points[1][0]) = (from, lead.upper);
        out.over = Some(Over {
            joint,
            motion: lead.motion,
        });
        out
    }

    /// The i18n key of what is wrong with it.
    pub fn check(&self) -> Result<(), &'static str> {
        let p = &self.points;
        if p.len() < 2 || p.iter().flatten().any(|v| !v.is_finite()) {
            return Err("err_kin_table_few");
        }
        if p.windows(2).any(|w| w[1][0] <= w[0][0]) {
            return Err("err_kin_table_order");
        }
        if self.again {
            let most = p.iter().map(|p| p[1].abs()).fold(0.0, f64::max);
            if (p[p.len() - 1][1] - p[0][1]).abs() > 1e-9 * most {
                return Err("err_kin_table_ends");
            }
            if self.between == Between::Smooth && p.len() < 4 {
                return Err("err_kin_table_smooth");
            }
        }
        Ok(())
    }

    pub fn law(&self) -> Result<Law, &'static str> {
        self.check()?;
        let made = table(&self.points, self.between.engine(), self.again);
        made.map_err(|_| "err_kin_table_few")
    }

    /// How far it goes beyond its rows; 0 for one that is no motion.
    pub fn beyond(&self) -> f64 {
        self.law().map_or(0.0, |law| beyond(&self.points, &law))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over a turn either way it starts at 0, and it says over what it goes.
    #[test]
    fn a_table_over_another_command_starts_in_its_range() {
        let lead = Drive::new(Motion::Angle);
        let own = Drive {
            motion: Motion::Length,
            lower: 0.0,
            upper: 40.0,
        };
        let table = TimeTable::first_over(7, lead, own);
        assert_eq!(table.points, [[0.0, 0.0], [std::f64::consts::TAU, 40.0]]);
        assert_eq!(
            table.over.map(|o| (o.joint, o.motion)),
            Some((7, Motion::Angle))
        );
        assert_eq!(table.check(), Ok(()));
        let text = serde_json::to_string(&TimeTable::first(Motion::Angle, [0.0, 1.0])).unwrap();
        assert!(!text.contains("over"), "{text}");
    }

    /// What the window refuses the engine refuses, and the other way round.
    #[test]
    fn a_table_is_checked_as_its_engine_does() {
        let tables = [
            (vec![[0.0, 0.0]], false, Err("err_kin_table_few")),
            (
                vec![[1.0, 0.0], [1.0, 2.0]],
                false,
                Err("err_kin_table_order"),
            ),
            (
                vec![[0.0, 0.0], [1.0, 2.0]],
                true,
                Err("err_kin_table_ends"),
            ),
            (vec![[0.0, 0.0], [1.0, 2.0]], false, Ok(())),
            (vec![[0.0, 1.0], [1.0, 2.0], [2.0, 1.0]], true, Ok(())),
        ];
        for (points, again, want) in tables {
            let of = |between| TimeTable {
                points: points.clone(),
                between,
                again,
                over: None,
            };
            assert_eq!(of(Between::Rest).check(), want);
            let engine = table(&points, kangal_motion::Between::Rest, again);
            assert_eq!(engine.is_ok(), want.is_ok());
        }
        let three = TimeTable {
            points: vec![[0.0, 1.0], [1.0, 2.0], [2.0, 1.0]],
            between: Between::Smooth,
            again: true,
            over: None,
        };
        assert_eq!(three.check(), Err("err_kin_table_smooth"));
    }
}
