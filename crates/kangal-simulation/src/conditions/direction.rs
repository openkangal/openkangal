// SPDX-License-Identifier: AGPL-3.0-or-later
//! The direction a condition acts in.
//! Design note: docs/design/analysis-conditions.md.

use super::{Frame, Host};
use serde::{Deserialize, Serialize};
use std::fmt;

/// An element of the host used as direction or axis system, by an opaque
/// persistent id. The label only names it when it is lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Reference {
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }

    pub fn shown(&self) -> &str {
        if self.label.is_empty() {
            &self.id
        } else {
            &self.label
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// In the axis system of the condition, or of the model when it has none.
    /// Only the direction counts, not the length.
    Components([f64; 3]),
    /// Along an element of the model.
    Reference {
        reference: Reference,
        reversed: bool,
    },
    /// At each place square to the face: out of the material, or into it.
    Normal { inward: bool },
}

/// Why a direction cannot be worked out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectionError {
    /// All components are zero, or one is not a number.
    NoLength,
    /// The element is gone.
    Lost(String),
}

impl fmt::Display for DirectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DirectionError::NoLength => write!(f, "the direction has no length"),
            DirectionError::Lost(l) => write!(f, "the direction {l} is no longer in the model"),
        }
    }
}

impl Direction {
    /// A vector as direction and magnitude, for input by components: a force
    /// of (3, 0, 4) N is 5 N along (3, 0, 4).
    pub fn of_vector(v: [f64; 3]) -> (Direction, f64) {
        (Direction::Components(v), length(v))
    }

    /// The unit vector in the axes of the model. `frame` is the axis system of
    /// the condition ([`super::Condition::frame`]). Nothing for the normal, which
    /// changes from place to place.
    pub fn unit(&self, frame: &Frame, host: &dyn Host) -> Result<Option<[f64; 3]>, DirectionError> {
        let v = match self {
            Direction::Normal { .. } => return Ok(None),
            Direction::Reference {
                reference,
                reversed,
            } => {
                let v = host
                    .direction(reference)
                    .ok_or_else(|| DirectionError::Lost(reference.shown().into()))?;
                if *reversed {
                    v.map(|c| -c)
                } else {
                    v
                }
            }
            Direction::Components(c) => frame.vector(*c),
        };
        let l = length(v);
        if !l.is_finite() || l == 0.0 {
            return Err(DirectionError::NoLength);
        }
        Ok(Some(v.map(|c| c / l)))
    }

    /// "along X", "along (1, 1, 0)", "against Edge.4", "out of the face".
    pub fn describe(&self) -> String {
        match self {
            Direction::Normal { inward: true } => "into the face".into(),
            Direction::Normal { inward: false } => "out of the face".into(),
            Direction::Reference {
                reference,
                reversed,
            } => {
                format!(
                    "{} {}",
                    if *reversed { "against" } else { "along" },
                    reference.shown()
                )
            }
            Direction::Components(c) => {
                let used: Vec<usize> = (0..3).filter(|i| c[*i] != 0.0).collect();
                match used[..] {
                    [i] => format!(
                        "along {}{}",
                        if c[i] < 0.0 { "-" } else { "" },
                        ["X", "Y", "Z"][i]
                    ),
                    _ => format!("along ({})", c.map(super::number).join(", ")),
                }
            }
        }
    }
}

fn length(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}
