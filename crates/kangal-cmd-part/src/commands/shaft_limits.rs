// SPDX-License-Identifier: AGPL-3.0-or-later
//! The limits of a shaft or groove beside its angles, under More: a side
//! that turns up to the next face, or up to a plane or a face
//! (docs/design/revolve.md §8).

use crate::command::{Field, FieldValue, Pick};
use crate::doc::{Revolution, TurnStop};
use crate::sketch::Support;

/// The options of a side's type row.
pub const TURN_TYPES: &[&str] = &["tt_angle", "lt_up_to_next", "tt_up_to_face"];
const ANGLE: usize = 0;
const NEXT: usize = 1;
const FACE: usize = 2;

const TYPES: [&str; 2] = ["f_turn_type1", "f_turn_type2"];
const LIMITS: [&str; 2] = ["f_turn_limit1", "f_turn_limit2"];

/// How each of the two sides ends; a target is kept while its side has
/// another type.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShaftLimits {
    kinds: [usize; 2],
    targets: [Option<Support>; 2],
}

impl ShaftLimits {
    pub fn of(rev: &Revolution) -> ShaftLimits {
        let stops = [rev.first_stop, rev.second_stop];
        ShaftLimits {
            kinds: stops.map(|stop| match stop {
                None => ANGLE,
                Some(TurnStop::UpToNext) => NEXT,
                Some(TurnStop::UpToFace(_)) => FACE,
            }),
            targets: stops.map(|stop| stop.and_then(|s| s.target().copied())),
        }
    }

    /// Does side `i` turn by an angle?
    pub fn by_angle(&self, i: usize) -> bool {
        self.kinds[i] == ANGLE
    }

    /// Has side `i` a box for a plane or face?
    pub fn takes_face(&self, i: usize) -> bool {
        self.kinds[i] == FACE
    }

    /// Does the dialog need its More part?
    pub fn refined(&self) -> bool {
        self.kinds != [ANGLE; 2]
    }

    /// Is a limit still to be picked?
    pub fn is_missing(&self) -> bool {
        (0..2).any(|i| self.kinds[i] == FACE && self.targets[i].is_none())
    }

    pub fn write(&self, rev: &mut Revolution) {
        let stop = |i: usize| match self.kinds[i] {
            NEXT => Some(TurnStop::UpToNext),
            FACE => self.targets[i].map(TurnStop::UpToFace),
            _ => None,
        };
        rev.first_stop = stop(0);
        rev.second_stop = stop(1);
    }

    /// The rows; `active`: the side whose box takes the next pick.
    pub fn rows(&self, active: Option<usize>) -> Vec<Field> {
        let mut rows = Vec::new();
        for i in 0..2 {
            rows.push(Field {
                key: TYPES[i],
                value: FieldValue::Choice {
                    options: TURN_TYPES,
                    selected: self.kinds[i],
                },
            });
            if self.kinds[i] == FACE {
                rows.push(Field {
                    key: LIMITS[i],
                    value: FieldValue::Slot {
                        filled: self.targets[i].map(Support::pick),
                        active: active == Some(i),
                    },
                });
            }
        }
        rows
    }

    /// Takes a value of one of the rows; the side whose box waits for a
    /// pick now, if it is one of them.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> Option<usize> {
        let place = |keys: [&str; 2]| keys.iter().position(|k| *k == key);
        match value {
            FieldValue::Choice { selected, .. } if *selected < TURN_TYPES.len() => {
                let i = place(TYPES)?;
                self.kinds[i] = *selected;
                (*selected == FACE).then_some(i)
            }
            FieldValue::Slot { filled, active } => {
                let i = place(LIMITS)?;
                self.put(i, *filled);
                active.then_some(i)
            }
            _ => None,
        }
    }

    fn put(&mut self, i: usize, filled: Option<Pick>) {
        self.targets[i] = filled.and_then(Support::from_pick);
    }

    pub fn take(&mut self, i: usize, target: Support) {
        self.targets[i] = Some(target);
    }
}
