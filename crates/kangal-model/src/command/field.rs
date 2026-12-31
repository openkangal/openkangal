// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a dialog: values, units, list rows, live values.

use super::SelFilter;
pub use kangal_sketch::picking::Pick;

/// What the active command is currently waiting for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// A selection passing this filter.
    pub pick: Option<SelFilter>,
    /// A point indicated on the sketch plane.
    pub point: bool,
    /// The dialog (fields + OK / Cancel) is open.
    pub dialog: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldValue {
    Length(f64),
    /// An angle in radians (front ends show degrees).
    Angle(f64),
    Bool(bool),
    /// Read-only text: an i18n key (front ends translate it).
    Info(&'static str),
    /// Read-only whole number.
    Count(usize),
    /// An editable plain number without a unit (a count, a ratio).
    Number(f64),
    /// An editable whole number with its limits (sides, instances,
    /// graduations). Shown and accepted without a decimal part; the front
    /// ends keep it inside `min..=max`.
    Integer {
        value: i64,
        min: i64,
        max: i64,
    },
    /// A number moved by hand between two limits (the simulation of a
    /// mechanism): a length in mm or an angle in radians. Front ends report
    /// a new `value`; the command keeps it inside the limits.
    Slider {
        value: f64,
        min: f64,
        max: f64,
        unit: Unit,
    },
    /// A selection box: what it holds, and whether it is the box that the next
    /// pick in the view or tree fills. Front ends report a click on the box as
    /// `set_field` with `active: true` (and `filled: None` to empty it).
    Slot {
        filled: Option<Pick>,
        active: bool,
    },
    /// One of a list of options (i18n keys), like a Type list. Front
    /// ends report a choice as `set_field` with the new `selected`.
    Choice {
        options: &'static [&'static str],
        selected: usize,
    },
    /// A read-only measured number with its unit; `approx` marks a value that
    /// is not exact (integrated numerically): it is shown with a `~`.
    Reading {
        value: f64,
        unit: Unit,
        approx: bool,
    },
    /// A read-only point or direction (x, y, z; mm for a point).
    ReadingPoint {
        v: [f64; 3],
        approx: bool,
    },
    /// A selectable list (reports with rows to choose from): `rows` rows,
    /// read with `Session::list_rows(key)`. The front end reports a click on
    /// row `i` as `set_field` with `selected: Some(i)` (`rows` is ignored).
    List {
        rows: usize,
        selected: Option<usize>,
    },
    /// A table (values over temperature, a comparison): `rows` rows, read with
    /// `Session::sheet(key)`. A click on row `i` is reported as `set_field`
    /// with `selected: Some(i)`, text typed into a cell as
    /// `Session::set_field_text` with the key `key[row, column]`, and a whole
    /// table pasted with the plain key.
    Table {
        rows: usize,
        selected: Option<usize>,
    },
    /// A drawn chart, read with `Session::chart(key)`.
    Chart,
    /// A read-only text with no payload here: the front end reads it with
    /// `Session::field_text(key)` (a file name, an id; dynamic text cannot be an
    /// i18n key).
    Text,
    /// A button inside the dialog. A click is reported as `set_field` with
    /// any `Button` value (`Session::press`); `enabled` is the command's
    /// state.
    Button {
        enabled: bool,
    },
    /// A section heading between rows (Options): no value, `key` is the text.
    Heading,
    /// An editable text with no payload here (a name): the front end reads it
    /// with `Session::field_text(key)` and reports a change with
    /// `Session::set_field_text`; MCP `set_field` takes `text`.
    Edit,
    /// A colour: a swatch that opens the colour picker. `rgb` is the colour
    /// shown (the inherited one while `default`); `default`: no colour of its
    /// own, offered only where `can_default`; `mixed`: the selection differs.
    /// Front ends report `Colour` with `default: false` and the new `rgb`, or
    /// `default: true` to go back to the inherited colour; MCP `set_field`
    /// takes `"#RRGGBB"` or `"default"`.
    Colour {
        rgb: [u8; 3],
        default: bool,
        mixed: bool,
        can_default: bool,
    },
}

/// The unit of a [`FieldValue::Reading`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// mm
    Length,
    /// mm squared
    Area,
    /// mm cubed
    Volume,
    /// Radians in the field, degrees on screen.
    Angle,
    /// kg (Measure Inertia).
    Mass,
    /// kg/m³ (a material's density).
    Density,
    /// kg·mm² (a moment or product of inertia).
    Inertia,
    /// Any other quantity of the table of units (units/table.rs), in the
    /// unit it is held in: a force in N, a stress in MPa.
    Of(crate::units::Quantity),
}

pub use kangal_base::numbers::{number_text, FIELD_DECIMALS, READING_DECIMALS};

impl Unit {
    /// The unit as written after a number, with the space: " mm", " deg",
    /// " mm\u{b2}", in the units of a new installation.
    pub fn suffix(self) -> &'static str {
        crate::units::NumberFormat::default().suffix(self.quantity())
    }

    /// The quantity of the number formatter (units.rs).
    pub fn quantity(self) -> crate::units::Quantity {
        match self {
            Unit::Length => crate::units::Quantity::Length,
            Unit::Area => crate::units::Quantity::Area,
            Unit::Volume => crate::units::Quantity::Volume,
            Unit::Angle => crate::units::Quantity::Angle,
            Unit::Mass => crate::units::Quantity::Mass,
            Unit::Density => crate::units::Quantity::Density,
            Unit::Inertia => crate::units::Quantity::Inertia,
            Unit::Of(q) => q,
        }
    }
}

impl FieldValue {
    /// The text of a read-only measured value, the same in every front end:
    /// four decimals without trailing zeros (0.1 micrometre, 0.0001 degree),
    /// `~` in front of an approximate value. `None` for other rows.
    pub fn reading_text(&self) -> Option<String> {
        self.reading_text_with(READING_DECIMALS)
    }

    /// [`Self::reading_text`] with `decimals` decimals (Options), in mm and
    /// degrees.
    pub fn reading_text_with(&self, decimals: usize) -> Option<String> {
        self.reading_text_in(&crate::units::NumberFormat::metric(decimals))
    }

    /// [`Self::reading_text`] in the display units and decimals of `f`
    /// (the one number formatter, units.rs).
    pub fn reading_text_in(&self, f: &crate::units::NumberFormat) -> Option<String> {
        match *self {
            FieldValue::Reading {
                value,
                unit,
                approx,
            } => {
                let mark = if approx { "~" } else { "" };
                Some(format!("{mark}{}", f.text(unit.quantity(), value)))
            }
            FieldValue::ReadingPoint { v, approx } => {
                let mark = if approx { "~" } else { "" };
                Some(format!(
                    "{mark}({})",
                    f.list(crate::units::Quantity::Length, &v)
                ))
            }
            _ => None,
        }
    }
}

/// One row of a [`FieldValue::List`]: an i18n key, then the names of what
/// the row is about (`Session::list_row_text` writes it out).
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub key: &'static str,
    pub items: Vec<Pick>,
    /// The row's text when it is not about objects (a parameter of the
    /// Formula dialog): shown as it is, after the label when there is one.
    pub text: Option<String>,
}

impl ListRow {
    /// A row of plain text.
    pub fn plain(text: impl Into<String>) -> ListRow {
        ListRow {
            key: "",
            items: Vec::new(),
            text: Some(text.into()),
        }
    }
}

/// A dialog with too many rows for one list (Options): one page is shown at
/// a time, or what a search finds on all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogPages {
    /// The [`FieldValue::Edit`] row that searches.
    pub search: &'static str,
    /// The [`FieldValue::Choice`] row of the pages, drawn as a list beside
    /// the other rows.
    pub list: &'static str,
    /// The heading (a text key) each page stands under in the list.
    pub sections: &'static [&'static str],
}

/// How a dialog row stands to its default (`Command::row_note`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowNote {
    /// Its value is not the default: marked, with a button that resets it
    /// (`Session::press` with the row's key).
    pub changed: bool,
    /// An administrator set it; it cannot be changed.
    pub locked: bool,
}

/// One row of a command dialog. `key` is also the i18n key of its label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub value: FieldValue,
}

/// The key of the heading that starts a dialog's refinements: a front end
/// keeps the rows after it folded while `Session::more_open` says so. The rows
/// are always there, for agents and for what a command remembers; notes and
/// results stand before the heading, so that they are seen.
pub const MORE: &str = "f_more";

/// The row that starts the refinements ([`MORE`]).
pub fn more_heading() -> Field {
    Field {
        key: MORE,
        value: FieldValue::Heading,
    }
}

/// A dialog's rows, and the refinements after its More heading (none
/// without one).
pub fn split_more(fields: &[Field]) -> (&[Field], &[Field]) {
    match fields.iter().position(|f| f.key == MORE) {
        Some(at) => (&fields[..at], &fields[at + 1..]),
        None => (fields, &[]),
    }
}

/// The settings window of a running tool (Circle's modes, Profile's segment
/// type): the rows a command declares, drawn by every front end in one small
/// generic window and visible to agents. The first row is the type / mode row
/// (`Session::tool_settings` puts a family's mode row there); `more` holds
/// rarely used rows that front ends show in a closed "More" section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolSettings {
    pub rows: Vec<Field>,
    pub more: Vec<Field>,
}

impl ToolSettings {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.more.is_empty()
    }

    /// The row `key`, shown or in "More".
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.rows.iter().chain(&self.more).find(|f| f.key == key)
    }
}

/// A value a running command shows while it waits for a point, and lets the user
/// type instead of clicking (the Sketch Tools fields). `key` is also the
/// i18n key of its label. The value is what a click at the cursor would give
/// now; once `locked`, it is what the user typed, and the command keeps to it
/// while the cursor moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveField {
    pub key: &'static str,
    /// `Length` (also for coordinates) or `Angle` (radians).
    pub value: FieldValue,
    pub locked: bool,
}

#[cfg(test)]
mod number_format_tests {
    use super::*;

    #[test]
    fn readings_share_one_unit_spelling() {
        let r = |value, unit| {
            FieldValue::Reading {
                value,
                unit,
                approx: false,
            }
            .reading_text()
            .unwrap()
        };
        assert_eq!(r(10.0, Unit::Length), "10 mm");
        assert_eq!(r(std::f64::consts::FRAC_PI_2, Unit::Angle), "90 deg");
        assert_eq!(r(0.0, Unit::Angle), "0 deg");
        assert_eq!(r(1234.56784, Unit::Area), "1234.5678 mm\u{b2}");
        assert_eq!(r(8.0, Unit::Volume), "8 mm\u{b3}");
    }
}
