// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the view as declared rows (docs/design/
//! view-display.md, "Settings"): one table the dialogs of the view, a
//! settings window and an agent read. A row knows its page, its group, its
//! limits and how to read and write its value.

use super::{Accuracy, Faces, Lights, Moving, RenderStyle, StripeLamps, ViewSettings};
use crate::command::FieldValue;

/// The value of a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    /// A number in the row's unit: mm, degrees, percent, points.
    Number(f64),
    /// The option chosen.
    Choice(usize),
    /// `None`: the colour the program picks.
    Colour(Option<[u8; 3]>),
}

/// What a row holds and its limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Whole {
        min: i64,
        max: i64,
    },
    /// mm.
    Length {
        min: f64,
        max: f64,
    },
    /// Degrees.
    Angle {
        min: f64,
        max: f64,
    },
    Number {
        min: f64,
        max: f64,
    },
    /// i18n keys.
    Choice(&'static [&'static str]),
    /// `own`: the colour can be left to the program.
    Colour {
        own: bool,
    },
}

/// When a change is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    AtOnce,
    /// With the next view change that uses it.
    NextUse,
}

/// One setting.
#[derive(Clone, Copy)]
pub struct Row {
    /// Also the i18n key of its label.
    pub key: &'static str,
    /// The page of the settings window it belongs to: `view_style`,
    /// `view_camera`, `view_appearance`, `view_lighting`, `view_accuracy`.
    pub page: &'static str,
    /// The heading it stands under.
    pub group: &'static str,
    pub kind: Kind,
    pub when: When,
    pub get: fn(&ViewSettings) -> Value,
    write: fn(&mut ViewSettings, Value),
}

impl Row {
    /// Writes `value`, brought within the row's limits; a value of another
    /// kind changes nothing.
    pub fn set(&self, s: &mut ViewSettings, value: Value) {
        let within = |v: f64, min: f64, max: f64| {
            if v.is_finite() {
                Some(v.clamp(min, max))
            } else {
                None
            }
        };
        let value = match (self.kind, value) {
            (Kind::Bool, Value::Bool(_)) => value,
            (Kind::Whole { min, max }, Value::Number(v)) => {
                match within(v.round(), min as f64, max as f64) {
                    Some(v) => Value::Number(v),
                    None => return,
                }
            }
            (
                Kind::Length { min, max } | Kind::Angle { min, max } | Kind::Number { min, max },
                Value::Number(v),
            ) => match within(v, min, max) {
                Some(v) => Value::Number(v),
                None => return,
            },
            (Kind::Choice(options), Value::Choice(i)) if i < options.len() => value,
            (Kind::Colour { .. }, Value::Colour(Some(_))) => value,
            (Kind::Colour { own: true }, Value::Colour(None)) => value,
            _ => return,
        };
        (self.write)(s, value);
    }

    /// The row's value without any setting.
    pub fn default(&self) -> Value {
        (self.get)(&ViewSettings::default())
    }

    /// The row as a dialog shows it.
    pub fn field(&self, s: &ViewSettings) -> FieldValue {
        match (self.kind, (self.get)(s)) {
            (Kind::Whole { min, max }, Value::Number(v)) => FieldValue::Integer {
                value: v as i64,
                min,
                max,
            },
            (Kind::Length { .. }, Value::Number(v)) => FieldValue::Length(v),
            (Kind::Angle { .. }, Value::Number(v)) => FieldValue::Angle(v.to_radians()),
            (_, Value::Number(v)) => FieldValue::Number(v),
            (_, Value::Bool(on)) => FieldValue::Bool(on),
            (Kind::Choice(options), Value::Choice(selected)) => {
                FieldValue::Choice { options, selected }
            }
            (_, Value::Choice(selected)) => FieldValue::Choice {
                options: &[],
                selected,
            },
            (kind, Value::Colour(c)) => FieldValue::Colour {
                rgb: c.unwrap_or(HIDDEN_TONE),
                default: c.is_none(),
                mixed: false,
                can_default: matches!(kind, Kind::Colour { own: true }),
            },
        }
    }

    /// Takes what a dialog reports for the row.
    pub fn take(&self, s: &mut ViewSettings, value: FieldValue) {
        let value = match value {
            FieldValue::Bool(on) => Value::Bool(on),
            FieldValue::Integer { value, .. } => Value::Number(value as f64),
            FieldValue::Length(v) | FieldValue::Number(v) => Value::Number(v),
            FieldValue::Angle(v) => Value::Number(v.to_degrees()),
            FieldValue::Choice { selected, .. } => Value::Choice(selected),
            FieldValue::Colour { default: true, .. } => Value::Colour(None),
            FieldValue::Colour { rgb, .. } => Value::Colour(Some(rgb)),
            _ => return,
        };
        self.set(s, value);
    }
}

/// The tone edges behind faces have without a colour of their own.
pub(super) const HIDDEN_TONE: [u8; 3] = [140, 147, 162];

const FACES: &[&str] = &["v_faces_shaded", "v_faces_hiding", "v_faces_none"];
const LIGHTS: &[&str] = &[
    "v_lights_none",
    "v_lights_one",
    "v_lights_two",
    "v_lights_sky",
];
const ACCURACY: &[&str] = &[
    "v_acc_standard",
    "v_acc_automatic",
    "v_acc_fine",
    "v_acc_finest",
    "v_acc_by_size",
    "v_acc_fixed",
];
const STRIPE_LAMPS: &[&str] = &["v_lamps_viewer", "v_lamps_space"];
const MOVING: &[&str] = &["v_moving_all", "v_moving_faces", "v_moving_no_small"];

const ALL_FACES: [Faces; 3] = [Faces::Shaded, Faces::Hiding, Faces::None];
const ALL_LIGHTS: [Lights; 4] = [Lights::None, Lights::One, Lights::Two, Lights::Sky];
const ALL_ACCURACY: [Accuracy; 6] = [
    Accuracy::Standard,
    Accuracy::Automatic,
    Accuracy::Fine,
    Accuracy::Finest,
    Accuracy::BySize,
    Accuracy::Fixed,
];
const ALL_STRIPE_LAMPS: [StripeLamps; 2] = [StripeLamps::Viewer, StripeLamps::Space];
const ALL_MOVING: [Moving; 3] = [Moving::Everything, Moving::FacesOnly, Moving::NoSmall];

fn place<T: PartialEq>(all: &[T], v: &T) -> usize {
    all.iter().position(|x| x == v).unwrap_or(0)
}

macro_rules! flag {
    ($key:literal, $page:literal, $group:literal, $($field:ident).+) => {
        Row {
            key: $key,
            page: $page,
            group: $group,
            kind: Kind::Bool,
            when: When::AtOnce,
            get: |s| Value::Bool(s.$($field).+),
            write: |s, v| {
                if let Value::Bool(on) = v {
                    s.$($field).+ = on;
                }
            },
        }
    };
}

macro_rules! number {
    ($key:literal, $page:literal, $group:literal, $kind:expr, $when:expr, $($field:ident).+ as $t:ty) => {
        Row {
            key: $key,
            page: $page,
            group: $group,
            kind: $kind,
            when: $when,
            get: |s| Value::Number(s.$($field).+ as f64),
            write: |s, v| {
                if let Value::Number(n) = v {
                    s.$($field).+ = n as $t;
                }
            },
        }
    };
}

macro_rules! choice {
    ($key:literal, $page:literal, $group:literal, $names:expr, $all:expr, $($field:ident).+) => {
        Row {
            key: $key,
            page: $page,
            group: $group,
            kind: Kind::Choice($names),
            when: When::AtOnce,
            get: |s| Value::Choice(place(&$all, &s.$($field).+)),
            write: |s, v| {
                if let Value::Choice(i) = v {
                    s.$($field).+ = $all[i];
                }
            },
        }
    };
}

macro_rules! colour {
    ($key:literal, $page:literal, $group:literal, $field:ident) => {
        Row {
            key: $key,
            page: $page,
            group: $group,
            kind: Kind::Colour { own: false },
            when: When::AtOnce,
            get: |s| Value::Colour(Some(s.$field)),
            write: |s, v| {
                if let Value::Colour(Some(c)) = v {
                    s.$field = c;
                }
            },
        }
    };
}

const PERCENT: Kind = Kind::Whole { min: 0, max: 100 };

/// Every setting, in the order the dialogs and a settings window show them.
pub const ROWS: &[Row] = &[
    // The custom style.
    choice!(
        "v_faces",
        "view_style",
        "vg_faces",
        FACES,
        ALL_FACES,
        custom.faces
    ),
    flag!("v_material", "view_style", "vg_faces", custom.material),
    number!(
        "v_transparency",
        "view_style",
        "vg_faces",
        Kind::Whole { min: 0, max: 95 },
        When::AtOnce,
        custom.transparency as u8
    ),
    flag!("v_edges", "view_style", "vg_edges", custom.edges),
    flag!(
        "v_smooth_edges",
        "view_style",
        "vg_edges",
        custom.smooth_edges
    ),
    flag!(
        "v_hidden_edges",
        "view_style",
        "vg_edges",
        custom.hidden_edges
    ),
    flag!("v_points", "view_style", "vg_edges", custom.points),
    number!(
        "v_isos",
        "view_style",
        "vg_edges",
        Kind::Whole {
            min: 0,
            max: RenderStyle::MAX_ISOS as i64
        },
        When::AtOnce,
        custom.isos as u8
    ),
    // The camera.
    number!(
        "v_view_angle",
        "view_camera",
        "vg_projection",
        Kind::Angle {
            min: 5.0,
            max: 120.0
        },
        When::AtOnce,
        view_angle as f64
    ),
    flag!("v_animate", "view_camera", "vg_moving", animate),
    number!(
        "v_turn_step",
        "view_camera",
        "vg_moving",
        Kind::Angle {
            min: 0.5,
            max: 180.0
        },
        When::NextUse,
        turn_step as f64
    ),
    number!(
        "v_magnifier_zoom",
        "view_camera",
        "vg_magnifier",
        Kind::Number {
            min: 1.5,
            max: 20.0
        },
        When::AtOnce,
        magnifier_zoom as f64
    ),
    // The appearance.
    colour!("v_selected", "view_appearance", "vg_colours", selected),
    colour!(
        "v_preselected",
        "view_appearance",
        "vg_colours",
        preselected
    ),
    Row {
        key: "v_hidden",
        page: "view_appearance",
        group: "vg_colours",
        kind: Kind::Colour { own: true },
        when: When::AtOnce,
        get: |s| Value::Colour(s.hidden),
        write: |s, v| {
            if let Value::Colour(c) = v {
                s.hidden = c;
            }
        },
    },
    number!(
        "v_edge_width",
        "view_appearance",
        "vg_lines",
        Kind::Whole { min: 1, max: 6 },
        When::AtOnce,
        edge_width as u8
    ),
    number!(
        "v_point_size",
        "view_appearance",
        "vg_lines",
        Kind::Whole { min: 2, max: 16 },
        When::AtOnce,
        point_size as u8
    ),
    flag!(
        "v_smooth_lines",
        "view_appearance",
        "vg_lines",
        smooth_lines
    ),
    // The light.
    choice!(
        "v_lights",
        "view_lighting",
        "vg_light",
        LIGHTS,
        ALL_LIGHTS,
        lights
    ),
    number!(
        "v_light_side",
        "view_lighting",
        "vg_light",
        Kind::Angle {
            min: -180.0,
            max: 180.0
        },
        When::AtOnce,
        light_side as f64
    ),
    number!(
        "v_light_height",
        "view_lighting",
        "vg_light",
        Kind::Angle {
            min: -90.0,
            max: 90.0
        },
        When::AtOnce,
        light_height as f64
    ),
    number!(
        "v_light_strength",
        "view_lighting",
        "vg_light",
        PERCENT,
        When::AtOnce,
        light_strength as u8
    ),
    number!(
        "v_ambient",
        "view_lighting",
        "vg_light",
        PERCENT,
        When::AtOnce,
        ambient as u8
    ),
    number!(
        "v_shine",
        "view_lighting",
        "vg_light",
        PERCENT,
        When::AtOnce,
        shine as u8
    ),
    flag!("v_depth", "view_lighting", "vg_space", depth),
    number!(
        "v_depth_strength",
        "view_lighting",
        "vg_space",
        PERCENT,
        When::AtOnce,
        depth_strength as u8
    ),
    flag!("v_ground", "view_lighting", "vg_space", ground),
    // The stripes of Zebra; their number and direction are options of their own.
    number!(
        "v_stripe_dark",
        "view_lighting",
        "vg_stripes",
        Kind::Whole { min: 10, max: 90 },
        When::AtOnce,
        stripe_dark as u8
    ),
    choice!(
        "v_stripe_lamps",
        "view_lighting",
        "vg_stripes",
        STRIPE_LAMPS,
        ALL_STRIPE_LAMPS,
        stripe_lamps
    ),
    // Accuracy and speed.
    choice!(
        "v_accuracy",
        "view_accuracy",
        "vg_accuracy",
        ACCURACY,
        ALL_ACCURACY,
        accuracy
    ),
    number!(
        "v_facets",
        "view_accuracy",
        "vg_accuracy",
        Kind::Whole { min: 12, max: 720 },
        When::AtOnce,
        facets as u32
    ),
    number!(
        "v_sag",
        "view_accuracy",
        "vg_accuracy",
        Kind::Length {
            min: 0.001,
            max: 10.0
        },
        When::AtOnce,
        sag as f64
    ),
    choice!(
        "v_moving",
        "view_accuracy",
        "vg_speed",
        MOVING,
        ALL_MOVING,
        moving
    ),
    flag!("v_frame_time", "view_accuracy", "vg_speed", frame_time),
];

/// The row `key`.
pub fn row(key: &str) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.key == key)
}

/// The page of settings the dialog command `id` shows.
pub fn dialog_page(id: &str) -> Option<&'static str> {
    Some(match id {
        "view_custom_style" => "view_style",
        "view_camera" => "view_camera",
        "view_appearance" => "view_appearance",
        "view_lighting" => "view_lighting",
        "view_accuracy" => "view_accuracy",
        _ => return None,
    })
}
