// SPDX-License-Identifier: AGPL-3.0-or-later
//! The declaration of a setting (docs/design/options.md, "A row"): its key,
//! page, kind, default, range and when it takes effect. The Options window,
//! its search, the reset, the settings file and the agents' access are all
//! made from it. Any crate declares rows of its own and registers them with
//! its module (`Registrar::settings`).

use super::Options;
use crate::acting;
use crate::command::FieldValue;
use serde_json::{json, Map, Value};

/// How "the program picks the colour" is stored.
const OWN: &str = "own";

/// A page of the Options window.
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    /// The text key of its name.
    pub key: &'static str,
    /// The heading it stands under in the list of pages (a text key).
    pub section: &'static str,
    pub order: u32,
}

/// What a setting holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowKind {
    /// On or off.
    Flag(bool),
    /// On or off, shown as a choice of two named states: off, on.
    Pair {
        labels: &'static [&'static str; 2],
        default: bool,
    },
    Whole {
        default: i64,
        min: i64,
        max: i64,
    },
    /// Millimetres, shown in the display unit.
    Length {
        default: f64,
        min: f64,
        max: f64,
    },
    /// Stored in degrees, shown in the display unit.
    Angle {
        default: f64,
        min: f64,
        max: f64,
    },
    /// A number without a unit.
    Number {
        default: f64,
        min: f64,
        max: f64,
    },
    /// One of `names` (as stored), shown with `labels` (text keys).
    Choice {
        names: &'static [&'static str],
        labels: &'static [&'static str],
        default: usize,
    },
    Colour([u8; 3]),
    /// A colour, or none: the program picks one (stored as `"own"`); the
    /// colour given is shown for none.
    OwnColour([u8; 3]),
    /// A text; empty means "not set".
    Text,
}

/// A value of a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum RowValue {
    Flag(bool),
    Whole(i64),
    Number(f64),
    Choice(usize),
    Colour([u8; 3]),
    /// The program picks the colour.
    NoColour,
    Text(String),
}

/// When a changed value is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effect {
    #[default]
    Now,
    /// Documents opened or made from now on.
    NewDocuments,
    /// The next start of the program.
    Restart,
}

impl Effect {
    /// The text key of the note in the row's help; `None` for at once.
    pub fn key(self) -> Option<&'static str> {
        match self {
            Effect::Now => None,
            Effect::NewDocuments => Some("opt_effect_documents"),
            Effect::Restart => Some("opt_effect_restart"),
        }
    }
}

/// Who may give a setting a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Setter {
    #[default]
    Anybody,
    /// The person at the window: where the program connects is theirs to say,
    /// not an agent's and not that of a macro.
    Person,
    /// A folder the program reads by itself. Beside a person at a window it is
    /// theirs too, for the window reads it wherever it lies; an agent that is
    /// alone reaches only what its own storage lets it.
    PersonAtWindow,
}

type Read = fn(&Options) -> RowValue;
type Write = fn(&mut Options, &RowValue);

/// A setting. Made by the `const` builders, held in a `static`.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// The text key of its label, and its name in the window; its help is
    /// the text `<key>_help`.
    pub key: &'static str,
    /// Its name in the preferences.
    pub stored: &'static str,
    pub page: &'static Page,
    /// The heading it stands under on its page (a text key).
    pub group: &'static str,
    pub kind: RowKind,
    /// Folded away on its page until the user asks for every row; the
    /// search finds it always, and a changed one is always shown.
    pub advanced: bool,
    pub effect: Effect,
    /// Shown only while this holds (a colour that is used).
    pub shown: fn(&Options) -> bool,
    /// Reads and writes other settings instead of one of its own (a unit
    /// system sets every unit).
    pub over: Option<(Read, Write)>,
    pub setter: Setter,
}

impl Row {
    pub const fn new(
        key: &'static str,
        stored: &'static str,
        page: &'static Page,
        group: &'static str,
        kind: RowKind,
    ) -> Row {
        Row {
            key,
            stored,
            page,
            group,
            kind,
            advanced: false,
            effect: Effect::Now,
            shown: |_| true,
            over: None,
            setter: Setter::Anybody,
        }
    }

    pub const fn set_by(self, setter: Setter) -> Row {
        Row { setter, ..self }
    }

    /// Is it closed to whoever acts now?
    pub fn is_closed(&self) -> bool {
        match self.setter {
            Setter::Anybody => false,
            Setter::Person => acting::is_other(),
            Setter::PersonAtWindow => acting::is_other_beside_person(),
        }
    }

    pub const fn advanced(self) -> Row {
        Row {
            advanced: true,
            ..self
        }
    }

    pub const fn effect(self, effect: Effect) -> Row {
        Row { effect, ..self }
    }

    pub const fn shown(self, shown: fn(&Options) -> bool) -> Row {
        Row { shown, ..self }
    }

    pub const fn over(self, read: Read, write: Write) -> Row {
        Row {
            over: Some((read, write)),
            ..self
        }
    }

    /// The value of a new installation.
    pub fn default_value(&self) -> RowValue {
        match self.kind {
            RowKind::Flag(v) | RowKind::Pair { default: v, .. } => RowValue::Flag(v),
            RowKind::Whole { default, .. } => RowValue::Whole(default),
            RowKind::Length { default, .. }
            | RowKind::Angle { default, .. }
            | RowKind::Number { default, .. } => RowValue::Number(default),
            RowKind::Choice { default, .. } => RowValue::Choice(default),
            RowKind::Colour(rgb) => RowValue::Colour(rgb),
            RowKind::OwnColour(_) => RowValue::NoColour,
            RowKind::Text => RowValue::Text(String::new()),
        }
    }

    /// The value in `stored`, a number moved into the range; `None` for one
    /// that is no value of this row.
    pub fn read(&self, stored: &Value) -> Option<RowValue> {
        Some(match self.kind {
            RowKind::Flag(_) | RowKind::Pair { .. } => RowValue::Flag(stored.as_bool()?),
            RowKind::Whole { min, max, .. } => {
                RowValue::Whole((stored.as_f64()?.round() as i64).clamp(min, max))
            }
            RowKind::Length { min, max, .. }
            | RowKind::Angle { min, max, .. }
            | RowKind::Number { min, max, .. } => {
                let v = stored.as_f64().filter(|v| (min..=max).contains(v))?;
                RowValue::Number(v)
            }
            RowKind::Choice { names, .. } => {
                let name = stored.as_str()?;
                RowValue::Choice(names.iter().position(|n| *n == name)?)
            }
            RowKind::OwnColour(_) if stored.as_str() == Some(OWN) => RowValue::NoColour,
            RowKind::Colour(_) | RowKind::OwnColour(_) => {
                RowValue::Colour(super::parse_hex(stored.as_str()?)?)
            }
            RowKind::Text => RowValue::Text(stored.as_str()?.to_owned()),
        })
    }

    /// `value` as it is stored; `None` when it is of another kind or out of
    /// range.
    pub fn write(&self, value: &RowValue) -> Option<Value> {
        let v = match (self.kind, value) {
            (RowKind::Flag(_) | RowKind::Pair { .. }, RowValue::Flag(v)) => json!(v),
            (RowKind::Whole { min, max, .. }, RowValue::Whole(v)) => {
                (min..=max).contains(v).then(|| json!(v))?
            }
            (
                RowKind::Length { min, max, .. }
                | RowKind::Angle { min, max, .. }
                | RowKind::Number { min, max, .. },
                RowValue::Number(v),
            ) => (min..=max).contains(v).then(|| json!(v))?,
            (RowKind::Choice { names, .. }, RowValue::Choice(i)) => json!(names.get(*i)?),
            (RowKind::Colour(_) | RowKind::OwnColour(_), RowValue::Colour(rgb)) => {
                json!(super::hex(*rgb))
            }
            (RowKind::OwnColour(_), RowValue::NoColour) => json!(OWN),
            (RowKind::Text, RowValue::Text(t)) => json!(t),
            _ => return None,
        };
        Some(v)
    }

    /// The row in the window, holding `value`.
    pub fn field(&self, value: &RowValue) -> FieldValue {
        match (self.kind, value) {
            (RowKind::Pair { labels, .. }, RowValue::Flag(v)) => FieldValue::Choice {
                options: labels,
                selected: usize::from(*v),
            },
            (RowKind::Choice { labels, .. }, RowValue::Choice(i)) => FieldValue::Choice {
                options: labels,
                selected: *i,
            },
            (RowKind::Whole { min, max, .. }, RowValue::Whole(value)) => FieldValue::Integer {
                value: *value,
                min,
                max,
            },
            (_, RowValue::Flag(v)) => FieldValue::Bool(*v),
            (RowKind::Angle { .. }, RowValue::Number(v)) => FieldValue::Angle(v.to_radians()),
            (RowKind::Number { .. }, RowValue::Number(v)) => FieldValue::Number(*v),
            (_, RowValue::Number(v)) => FieldValue::Length(*v),
            (kind, RowValue::Colour(rgb)) => FieldValue::Colour {
                rgb: *rgb,
                default: false,
                mixed: false,
                can_default: matches!(kind, RowKind::OwnColour(_)),
            },
            (RowKind::OwnColour(rgb), RowValue::NoColour) => FieldValue::Colour {
                rgb,
                default: true,
                mixed: false,
                can_default: true,
            },
            _ => FieldValue::Edit,
        }
    }

    /// What the window reports for this row, a whole number moved into the
    /// range; `None` for a report of another kind.
    pub fn from_field(&self, field: &FieldValue) -> Option<RowValue> {
        Some(match (self.kind, *field) {
            (RowKind::Flag(_), FieldValue::Bool(v)) => RowValue::Flag(v),
            (RowKind::Pair { .. }, FieldValue::Choice { selected, .. }) => {
                RowValue::Flag(selected == 1)
            }
            (RowKind::Choice { names, .. }, FieldValue::Choice { selected, .. }) => {
                RowValue::Choice((selected < names.len()).then_some(selected)?)
            }
            (RowKind::Whole { min, max, .. }, FieldValue::Integer { value, .. }) => {
                RowValue::Whole(value.clamp(min, max))
            }
            (RowKind::Length { .. }, FieldValue::Length(v)) => RowValue::Number(v),
            (RowKind::Angle { .. }, FieldValue::Angle(v)) => {
                // A whole number of degrees stays one.
                RowValue::Number((v.to_degrees() * 1e9).round() / 1e9)
            }
            (RowKind::Number { .. }, FieldValue::Number(v)) => RowValue::Number(v),
            (RowKind::OwnColour(_), FieldValue::Colour { default: true, .. }) => RowValue::NoColour,
            (RowKind::Colour(_) | RowKind::OwnColour(_), FieldValue::Colour { rgb, .. }) => {
                RowValue::Colour(rgb)
            }
            _ => return None,
        })
    }

    pub(super) fn in_map(&self, map: &Map<String, Value>) -> RowValue {
        map.get(self.stored)
            .and_then(|v| self.read(v))
            .unwrap_or_else(|| self.default_value())
    }
}
