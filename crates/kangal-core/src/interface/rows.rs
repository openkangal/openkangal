// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the interface, one row each: where it is shown, what kind
//! of value it has, its default and its range
//! (docs/design/interface-customize.md, "Settings"). Front ends draw a page
//! from this table and hold no list of their own.
//!
//! Every default is the window as it is without any choice of the user.

use serde_json::{json, Value};

/// A page of the Customize window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The command list.
    Commands,
    Toolbars,
    Tabs,
    Look,
    Tree,
    Documents,
    Mouse,
    /// The keyboard shortcuts (`shortcuts.rs`).
    Keyboard,
    Macros,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Commands,
        Page::Toolbars,
        Page::Tabs,
        Page::Look,
        Page::Tree,
        Page::Documents,
        Page::Mouse,
        Page::Keyboard,
        Page::Macros,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Page::Commands => "commands",
            Page::Toolbars => "toolbars",
            Page::Tabs => "tabs",
            Page::Look => "look",
            Page::Tree => "tree",
            Page::Documents => "documents",
            Page::Mouse => "mouse",
            Page::Keyboard => "keyboard",
            Page::Macros => "macros",
        }
    }

    /// The i18n key of its name.
    pub fn label(self) -> &'static str {
        match self {
            Page::Commands => "ifp_commands",
            Page::Toolbars => "ifp_toolbars",
            Page::Tabs => "ifp_tabs",
            Page::Look => "ifp_look",
            Page::Tree => "ifp_tree",
            Page::Documents => "ifp_documents",
            Page::Mouse => "ifp_mouse",
            Page::Keyboard => "ifp_keyboard",
            Page::Macros => "ifp_macros",
        }
    }

    pub fn from_key(key: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool(bool),
    /// The words it can take (the first is the default) with the i18n keys
    /// of their names.
    Choice(&'static [(&'static str, &'static str)]),
    Number {
        default: f64,
        min: f64,
        max: f64,
        step: f64,
        /// Written after the value ("%", "pt").
        unit: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowValue {
    Bool(bool),
    Choice(&'static str),
    Number(f64),
}

impl RowValue {
    pub fn to_value(self) -> Value {
        match self {
            RowValue::Bool(v) => json!(v),
            RowValue::Choice(v) => json!(v),
            RowValue::Number(v) => json!(v),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// Its name in the stored form and in MCP.
    pub key: &'static str,
    pub page: Page,
    /// i18n key of the heading it stands under.
    pub group: &'static str,
    /// i18n key of its name.
    pub label: &'static str,
    pub kind: Kind,
}

impl Row {
    pub fn default(&self) -> RowValue {
        match self.kind {
            Kind::Bool(v) => RowValue::Bool(v),
            Kind::Choice(words) => RowValue::Choice(words[0].0),
            Kind::Number { default, .. } => RowValue::Number(default),
        }
    }

    /// `value` as this row takes it: a number within the range, a word of
    /// the list; `None` when it is of another kind.
    pub fn read(&self, value: &Value) -> Option<RowValue> {
        match self.kind {
            Kind::Bool(_) => value.as_bool().map(RowValue::Bool),
            Kind::Choice(words) => {
                let text = value.as_str()?;
                let word = words.iter().find(|w| w.0 == text)?;
                Some(RowValue::Choice(word.0))
            }
            Kind::Number { min, max, .. } => {
                let v = value.as_f64().filter(|v| v.is_finite())?;
                Some(RowValue::Number(v.clamp(min, max)))
            }
        }
    }
}

/// The row `key`.
pub fn row(key: &str) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.key == key)
}

/// The rows of `page`, in order.
pub fn rows_of(page: Page) -> impl Iterator<Item = &'static Row> {
    ROWS.iter().filter(move |r| r.page == page)
}

const fn row_of(
    key: &'static str,
    page: Page,
    group: &'static str,
    label: &'static str,
    kind: Kind,
) -> Row {
    Row {
        key,
        page,
        group,
        label,
        kind,
    }
}

const fn number(default: f64, min: f64, max: f64, step: f64, unit: &'static str) -> Kind {
    Kind::Number {
        default,
        min,
        max,
        step,
        unit,
    }
}

const THEMES: &[(&str, &str)] = &[
    (super::theme::AS_BACKGROUND, "if_theme_background"),
    ("dark", "if_theme_dark"),
    ("light", "if_theme_light"),
    ("high_contrast", "if_theme_contrast"),
];
const DENSITIES: &[(&str, &str)] = &[
    ("normal", "if_density_normal"),
    ("compact", "if_density_compact"),
    ("relaxed", "if_density_relaxed"),
];
const TOOLTIPS: &[(&str, &str)] = &[
    ("full", "if_tooltips_full"),
    ("short", "if_tooltips_short"),
    ("none", "if_tooltips_none"),
];
const TREE_PLACES: &[(&str, &str)] = &[
    ("view", "if_tree_place_view"),
    ("left", "if_tree_place_left"),
    ("right", "if_tree_place_right"),
    ("window", "if_tree_place_window"),
];
const TREE_LINES: &[(&str, &str)] = &[
    ("none", "if_tree_lines_none"),
    ("branches", "if_tree_lines_branches"),
];
const TREE_ORDERS: &[(&str, &str)] = &[
    ("history", "if_tree_order_history"),
    ("name", "if_tree_order_name"),
    ("kind", "if_tree_order_kind"),
];
const TREE_DEPTHS: &[(&str, &str)] = &[
    ("all", "if_tree_depth_all"),
    ("1", "if_tree_depth_1"),
    ("2", "if_tree_depth_2"),
    ("3", "if_tree_depth_3"),
];
const TREE_NAMES: &[(&str, &str)] = &[
    ("both", "if_tree_names_both"),
    ("part_number", "if_tree_names_part_number"),
    ("instance", "if_tree_names_instance"),
];
const ARRANGEMENTS: &[(&str, &str)] = &[
    ("single", "if_arrange_single"),
    ("horizontal", "if_arrange_horizontal"),
    ("vertical", "if_arrange_vertical"),
    ("cascade", "if_arrange_cascade"),
];
const SCHEMES: &[(&str, &str)] = &[
    ("middle_pan", "if_nav_middle_pan"),
    ("middle_rotate", "if_nav_middle_rotate"),
    ("right_rotate", "if_nav_right_rotate"),
];
const ZOOM_CENTRES: &[(&str, &str)] =
    &[("pointer", "if_zoom_pointer"), ("centre", "if_zoom_centre")];
const TOUCH_DRAGS: &[(&str, &str)] = &[
    ("select", "if_touch_select"),
    ("rotate", "if_touch_rotate"),
    ("pan", "if_touch_pan"),
];

pub const ROWS: &[Row] = &[
    row_of(
        "theme",
        Page::Look,
        "if_g_window",
        "if_theme",
        Kind::Choice(THEMES),
    ),
    row_of(
        "scale",
        Page::Look,
        "if_g_window",
        "if_scale",
        number(100.0, 70.0, 200.0, 5.0, "%"),
    ),
    row_of(
        "density",
        Page::Look,
        "if_g_window",
        "if_density",
        Kind::Choice(DENSITIES),
    ),
    row_of(
        "icon_size",
        Page::Look,
        "if_g_ribbon",
        "if_icon_size",
        number(100.0, 70.0, 200.0, 5.0, "%"),
    ),
    row_of(
        "captions",
        Page::Look,
        "if_g_ribbon",
        "if_captions",
        Kind::Bool(false),
    ),
    row_of(
        "tooltips",
        Page::Look,
        "if_g_ribbon",
        "if_tooltips",
        Kind::Choice(TOOLTIPS),
    ),
    row_of(
        "tree_place",
        Page::Tree,
        "if_g_look",
        "if_tree_place",
        Kind::Choice(TREE_PLACES),
    ),
    row_of(
        "tree_width",
        Page::Tree,
        "if_g_look",
        "if_tree_width",
        number(320.0, 160.0, 900.0, 10.0, "pt"),
    ),
    row_of(
        "tree_text",
        Page::Tree,
        "if_g_look",
        "if_tree_text",
        number(14.0, 9.0, 28.0, 1.0, "pt"),
    ),
    row_of(
        "tree_lines",
        Page::Tree,
        "if_g_look",
        "if_tree_lines",
        Kind::Choice(TREE_LINES),
    ),
    row_of(
        "tree_order",
        Page::Tree,
        "if_g_branches",
        "if_tree_order",
        Kind::Choice(TREE_ORDERS),
    ),
    row_of(
        "tree_depth",
        Page::Tree,
        "if_g_branches",
        "if_tree_depth",
        Kind::Choice(TREE_DEPTHS),
    ),
    row_of(
        "tree_follow",
        Page::Tree,
        "if_g_branches",
        "if_tree_follow",
        Kind::Bool(false),
    ),
    row_of(
        "tree_names",
        Page::Tree,
        "if_g_components",
        "if_tree_names",
        Kind::Choice(TREE_NAMES),
    ),
    row_of(
        "tree_fold",
        Page::Tree,
        "if_g_components",
        "if_tree_fold",
        Kind::Bool(true),
    ),
    row_of(
        "tree_groups",
        Page::Tree,
        "if_g_components",
        "if_tree_groups",
        Kind::Bool(true),
    ),
    row_of(
        "tree_fold_from",
        Page::Tree,
        "if_g_components",
        "if_tree_fold_from",
        number(4.0, 2.0, 100.0, 1.0, ""),
    ),
    row_of(
        "tree_planes",
        Page::Tree,
        "if_g_lists",
        "if_tree_planes",
        Kind::Bool(true),
    ),
    row_of(
        "tree_axis_parts",
        Page::Tree,
        "if_g_lists",
        "if_tree_axis_parts",
        Kind::Bool(true),
    ),
    row_of(
        "tree_parameters",
        Page::Tree,
        "if_g_lists",
        "if_tree_parameters",
        Kind::Bool(true),
    ),
    row_of(
        "tree_relations",
        Page::Tree,
        "if_g_lists",
        "if_tree_relations",
        Kind::Bool(true),
    ),
    row_of(
        "tree_sketch_geometry",
        Page::Tree,
        "if_g_lists",
        "if_tree_sketch_geometry",
        Kind::Bool(true),
    ),
    row_of(
        "tree_sketch_constraints",
        Page::Tree,
        "if_g_lists",
        "if_tree_sketch_constraints",
        Kind::Bool(true),
    ),
    row_of(
        "tree_materials",
        Page::Tree,
        "if_g_lists",
        "if_tree_materials",
        Kind::Bool(true),
    ),
    row_of(
        "tree_constraints",
        Page::Tree,
        "if_g_lists",
        "if_tree_constraints",
        Kind::Bool(true),
    ),
    row_of(
        "arrange",
        Page::Documents,
        "if_g_windows",
        "if_arrange",
        Kind::Choice(ARRANGEMENTS),
    ),
    row_of(
        "start_page",
        Page::Documents,
        "if_g_start",
        "if_start_page",
        Kind::Bool(true),
    ),
    row_of(
        "recent_files",
        Page::Documents,
        "if_g_start",
        "if_recent_files",
        number(8.0, 0.0, 20.0, 1.0, ""),
    ),
    row_of(
        "recent_pictures",
        Page::Documents,
        "if_g_start",
        "if_recent_pictures",
        Kind::Bool(true),
    ),
    row_of(
        "status_units",
        Page::Documents,
        "if_g_status",
        "if_status_units",
        Kind::Bool(false),
    ),
    row_of(
        "status_filter",
        Page::Documents,
        "if_g_status",
        "if_status_filter",
        Kind::Bool(false),
    ),
    row_of(
        "status_coordinates",
        Page::Documents,
        "if_g_status",
        "if_status_coordinates",
        Kind::Bool(false),
    ),
    row_of(
        "navigation",
        Page::Mouse,
        "if_g_buttons",
        "if_navigation",
        Kind::Choice(SCHEMES),
    ),
    row_of(
        "wheel_step",
        Page::Mouse,
        "if_g_wheel",
        "if_wheel_step",
        number(100.0, 20.0, 400.0, 10.0, "%"),
    ),
    row_of(
        "wheel_centre",
        Page::Mouse,
        "if_g_wheel",
        "if_wheel_centre",
        Kind::Choice(ZOOM_CENTRES),
    ),
    row_of(
        "touch_drag",
        Page::Mouse,
        "if_g_touch",
        "if_touch_drag",
        Kind::Choice(TOUCH_DRAGS),
    ),
];
