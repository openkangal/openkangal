// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the view among the options of the user (docs/design/
//! options.md): the rows of the Options window made from the one table of
//! [`super::ROWS`], and the values read from and written to the options.
//! The options are where they are kept; `Cx::view` is what the view shows
//! now, with what an open dialog tries out.

use super::{Accuracy, Kind, Lights, Row as ViewRow, Value, ViewSettings, HIDDEN_TONE, ROWS};
use crate::options::{table, Options, Page, Row, RowKind, RowValue};
use std::sync::OnceLock;

const fn page(key: &'static str, order: u32) -> Page {
    Page {
        key,
        section: "op_program",
        order,
    }
}

static STYLE: Page = page("o_view_style", 32);
static CAMERA: Page = page("o_view_camera", 33);
static LIGHTING: Page = page("o_view_lighting", 34);
static ACCURACY: Page = page("o_view_accuracy", 35);

/// The rows most people look for; the others are folded away.
const BASIC: &[&str] = &[
    "v_animate",
    "v_selected",
    "v_preselected",
    "v_edge_width",
    "v_lights",
    "v_depth",
    "v_ground",
    "v_accuracy",
    "v_facets",
    "v_sag",
];

/// The rows of the view for the Options window, in the order of the table.
pub fn settings() -> &'static [Row] {
    static MADE: OnceLock<Vec<Row>> = OnceLock::new();
    MADE.get_or_init(|| ROWS.iter().map(option_of).collect())
}

fn option_of(r: &'static ViewRow) -> Row {
    let plain = r.key.trim_start_matches("v_");
    let stored = match plain.starts_with("view_") {
        true => plain.to_owned(),
        false => format!("view_{plain}"),
    };
    let page = match r.page {
        "view_style" => &STYLE,
        "view_camera" => &CAMERA,
        "view_lighting" => &LIGHTING,
        "view_accuracy" => &ACCURACY,
        _ => &table::APPEARANCE,
    };
    let kind = match (r.kind, r.default()) {
        (Kind::Bool, Value::Bool(on)) => RowKind::Flag(on),
        (Kind::Whole { min, max }, Value::Number(v)) => RowKind::Whole {
            default: v as i64,
            min,
            max,
        },
        (Kind::Length { min, max }, Value::Number(default)) => {
            RowKind::Length { default, min, max }
        }
        (Kind::Angle { min, max }, Value::Number(default)) => RowKind::Angle { default, min, max },
        (Kind::Number { min, max }, Value::Number(default)) => {
            RowKind::Number { default, min, max }
        }
        (Kind::Choice(labels), Value::Choice(default)) => RowKind::Choice {
            names: names_of(labels),
            labels,
            default,
        },
        (Kind::Colour { .. }, Value::Colour(Some(rgb))) => RowKind::Colour(rgb),
        (Kind::Colour { .. }, _) => RowKind::OwnColour(HIDDEN_TONE),
        (_, v) => unreachable!("{} has the default {v:?}", r.key),
    };
    // Made once for the whole run, so that rows are plain data everywhere.
    let stored: &'static str = Box::leak(stored.into_boxed_str());
    let row = Row::new(r.key, stored, page, r.group, kind).shown(shown_of(r.key));
    match BASIC.contains(&r.key) || r.page == "view_style" {
        true => row,
        false => row.advanced(),
    }
}

/// `v_acc_by_size` is stored as `by_size`.
fn names_of(labels: &'static [&'static str]) -> &'static [&'static str] {
    let names: Vec<&'static str> = labels
        .iter()
        .map(|l| l.splitn(3, '_').nth(2).unwrap_or(l))
        .collect();
    Box::leak(names.into_boxed_slice())
}

/// A value that has no say as the others stand is not shown.
fn shown_of(key: &str) -> fn(&Options) -> bool {
    match key {
        "v_light_side" | "v_light_height" | "v_light_strength" | "v_shine" => {
            |o| ViewSettings::of(o).lights != Lights::None
        }
        "v_depth_strength" => |o| ViewSettings::of(o).depth,
        "v_facets" => |o| ViewSettings::of(o).accuracy == Accuracy::BySize,
        "v_sag" => |o| ViewSettings::of(o).accuracy == Accuracy::Fixed,
        _ => |_| true,
    }
}

impl ViewSettings {
    /// The settings the options hold.
    pub fn of(o: &Options) -> ViewSettings {
        let mut s = ViewSettings::default();
        for (view, row) in ROWS.iter().zip(settings()) {
            let value = match o.value(row) {
                RowValue::Flag(on) => Value::Bool(on),
                RowValue::Whole(v) => Value::Number(v as f64),
                RowValue::Number(v) => Value::Number(v),
                RowValue::Choice(i) => Value::Choice(i),
                RowValue::Colour(rgb) => Value::Colour(Some(rgb)),
                RowValue::NoColour => Value::Colour(None),
                RowValue::Text(_) => continue,
            };
            view.set(&mut s, value);
        }
        s
    }

    /// Writes them to the options; what the administrator locked stays.
    pub fn keep_in(&self, o: &mut Options) {
        for (view, row) in ROWS.iter().zip(settings()) {
            let value = match ((view.get)(self), row.kind) {
                (Value::Bool(on), _) => RowValue::Flag(on),
                (Value::Number(v), RowKind::Whole { .. }) => RowValue::Whole(v as i64),
                (Value::Number(v), _) => RowValue::Number(v),
                (Value::Choice(i), _) => RowValue::Choice(i),
                (Value::Colour(Some(rgb)), _) => RowValue::Colour(rgb),
                (Value::Colour(None), _) => RowValue::NoColour,
            };
            if o.value(row) != value {
                let _ = o.set(row, &value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_view_survive_the_options() {
        let mut v = ViewSettings::default();
        assert_eq!(ViewSettings::of(&Options::default()), v);
        v.hidden = Some([1, 2, 3]);
        v.lights = Lights::Sky;
        v.accuracy = Accuracy::Fixed;
        v.turn_step = 22.5;
        v.magnifier_zoom = 8.0;
        v.custom.isos = 3;
        v.stripe_dark = 20;
        v.stripe_lamps = super::super::StripeLamps::Space;
        let mut o = Options::default();
        v.keep_in(&mut o);
        let back = Options::from_json(&o.to_json());
        assert_eq!(ViewSettings::of(&back), v);
        // Back to the program's own colour.
        v.hidden = None;
        v.keep_in(&mut o);
        assert_eq!(ViewSettings::of(&o).hidden, None);
    }

    #[test]
    fn every_name_is_used_once() {
        let mut names: Vec<_> = settings().iter().map(|r| r.stored).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ROWS.len());
    }
}
