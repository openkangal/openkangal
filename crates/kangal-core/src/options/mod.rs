// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Options: the user's global preferences and the defaults for new
//! sessions and sketches. Per user, never stored in a part file and never part
//! of what a part rebuilds to (docs/design/options.md).
//!
//! The front end keeps the JSON text of [`Options::to_json`] in the
//! preferences store (a file on the desktop, local storage on the web) and
//! hands it back at start (`Session::set_options`). Reading is forgiving: a
//! missing or invalid value is the default, a number is clamped into its
//! range and a field this version does not know is kept and written back.

mod admin;
mod choices;
pub mod computing;
pub mod grips;
mod layers;
pub mod row;
pub mod sketcher;
pub mod table;

pub use admin::Admin;
pub use choices::{
    hex, parse_hex, Background, LogLevel, OriginDisplay, DEFAULT_SINGLE_BACKGROUND,
    SWAPPED_SPACE_COLORS,
};
pub use layers::Refused;
pub use row::{Effect, Page, Row, RowKind, RowValue, Setter};

use crate::command::ViewMode;
use crate::i18n::Lang;
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// The version written to the preferences. A version this program does not
/// know is read the same way, field by field.
///
/// 2: only what differs from the defaults is written, so that a default (the
/// administrator's, a later version's) reaches who never chose.
pub const OPTIONS_VERSION: u64 = 1;

/// The key of the options in the preferences store.
pub const OPTIONS_KEY: &str = "options";

/// The stored names of the view modes, in the order of the choice.
pub(crate) const VIEW_MODE_NAMES: &[&str] = &[
    "shading",
    "shading_edges",
    "hidden_edges",
    "wireframe",
    "shading_material",
];

const VIEW_MODES: [(&str, ViewMode); 5] = [
    ("shading", ViewMode::Shading),
    ("shading_edges", ViewMode::ShadingWithEdges),
    ("hidden_edges", ViewMode::HiddenEdges),
    ("wireframe", ViewMode::Wireframe),
    ("shading_material", ViewMode::ShadingWithMaterial),
];

/// The values of the Options window. `Options::default()` is what a new
/// installation has.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    // General
    pub language: Lang,
    /// Decimals of the editable values in dialogs and settings windows.
    pub field_decimals: usize,
    /// Decimals of measured values (Measure and other read-only rows).
    pub reading_decimals: usize,
    /// The unit lengths are shown and typed in; stored values stay mm.
    pub length_unit: crate::units::LengthUnit,
    /// The unit angles are shown and typed in; stored values stay radians.
    pub angle_unit: crate::units::AngleUnit,
    /// The preview of a command dialog follows every change of its rows;
    /// off: it is shown when Preview is pressed (session_preview.rs).
    pub live_preview: bool,
    // Display
    /// The view mode a new session starts in.
    pub view_mode: ViewMode,
    /// Perspective projection in a new session (else parallel).
    pub perspective: bool,
    pub background: Background,
    /// The colour of a Single background.
    pub background_color: [u8; 3],
    /// Zebra analysis: how many light bars the stripes repeat over the
    /// reflected view (View > Zebra).
    pub zebra_stripes: i64,
    /// Zebra analysis: the direction of the stripes in the view, degrees
    /// from the horizontal.
    pub zebra_angle: i64,
    /// Curvature comb: the length of the teeth, percent of the standard
    /// (the comb of a curve of radius R has teeth of about R / 4 at 100).
    pub comb_scale: i64,
    /// The origin as an axis system, as plane squares, or both.
    pub origin_display: OriginDisplay,
    // Sketcher
    /// The grid's primary spacing for a new session, mm.
    pub grid_primary: f64,
    /// The grid's graduations for a new session.
    pub grid_graduations: u32,
    /// Snap to the grid in a new session.
    pub snap_to_point: bool,
    /// Snap to the edges and corners of the solid in a new session
    /// (sketch-projection.md).
    pub snap_3d: bool,
    /// Draw the constraint symbols and dimensions in a sketch.
    pub show_constraints: bool,
    // Navigation
    /// The mouse wheel and the zoom drag move the other way.
    pub zoom_invert: bool,
    /// Rotation speed of the view, percent of the standard speed.
    pub rotation_percent: i64,
    // Files
    /// Keep recovery data of unsaved work (docs/design/recovery.md).
    pub recovery: bool,
    /// Keep the previous file as `.bak` when saving over it (desktop).
    pub backup: bool,
    /// The application protocol of the STEP files Save As writes: AP242
    /// when set, else AP214 (the usual default in large CAD programs).
    pub step_ap242: bool,
    /// How much goes to the log (diagnostics.md).
    pub log_level: LogLevel,
    // Part infrastructure
    /// Manual update (Update: Manual): a change marks the features
    /// to update and nothing is rebuilt until Update (features.md §14).
    pub manual_update: bool,
    /// The theme of the window as the interface holds it, which stores it
    /// (`interface::theme`): a copy for the Options window.
    pub theme: &'static str,
    /// The units the document shown keeps: they go before the user's own
    /// (docs/design/document-units.md). Not a setting and never stored; the
    /// session sets it (`session/document_units.rs`).
    pub document_units: Option<crate::units::UnitSystem>,
    /// The administrator's layer the values stand on (admin.rs).
    admin: Arc<Admin>,
    /// What the user had chosen for rows that are locked now: kept, and
    /// written back.
    shadowed: Map<String, Value>,
    /// The values of the declared rows that have no field above, by their
    /// stored names, and fields this version does not know (layers.rs).
    extra: Map<String, Value>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            language: Lang::En,
            field_decimals: crate::command::FIELD_DECIMALS,
            reading_decimals: crate::command::READING_DECIMALS,
            length_unit: crate::units::LengthUnit::Mm,
            angle_unit: crate::units::AngleUnit::Deg,
            live_preview: true,
            view_mode: ViewMode::default(),
            perspective: false,
            background: Background::default(),
            background_color: DEFAULT_SINGLE_BACKGROUND,
            zebra_stripes: 12,
            zebra_angle: 90,
            comb_scale: 100,
            origin_display: OriginDisplay::default(),
            grid_primary: 100.0,
            grid_graduations: 10,
            snap_to_point: true,
            snap_3d: false,
            show_constraints: true,
            zoom_invert: false,
            rotation_percent: 100,
            recovery: true,
            log_level: LogLevel::Warn,
            backup: true,
            step_ap242: false,
            manual_update: false,
            theme: crate::interface::theme::AS_BACKGROUND,
            document_units: None,
            admin: Arc::default(),
            shadowed: Map::new(),
            extra: Map::new(),
        }
    }
}

impl Options {
    /// Decimals are 0 to this.
    pub const MAX_DECIMALS: usize = 6;
    /// Rotation speed, percent.
    pub const ROTATION: std::ops::RangeInclusive<i64> = 25..=400;
    pub const ZEBRA_STRIPES: std::ops::RangeInclusive<i64> = 2..=64;
    pub const ZEBRA_ANGLE: std::ops::RangeInclusive<i64> = 0..=179;
    pub const COMB_SCALE: std::ops::RangeInclusive<i64> = 5..=2000;
    pub const GRID_PRIMARY: std::ops::RangeInclusive<f64> = 1.0e-3..=1.0e6;
    pub const GRADUATIONS: std::ops::RangeInclusive<u32> = 1..=100;

    /// The number format of editable values: the display units, the decimals
    /// and the way numbers are written (units/settings.rs).
    pub fn number_format(&self) -> crate::units::NumberFormat {
        crate::units::settings::format(self, false)
    }

    /// The number format of measured values: the same units with their own
    /// decimals.
    pub fn reading_format(&self) -> crate::units::NumberFormat {
        crate::units::settings::format(self, true)
    }

    /// How many earlier versions of a file a save keeps beside it: 0 when
    /// backup copies are off, or where there is no file (a browser).
    pub fn backup_copies(&self) -> usize {
        if !self.backup || !crate::platform::file_backup() {
            return 0;
        }
        self.whole(&table::BACKUPS).max(1) as usize
    }

    /// The factor the rotation of the view is multiplied by.
    pub fn rotation_factor(&self) -> f64 {
        self.rotation_percent as f64 / 100.0
    }

    /// The sign the zoom is multiplied by: -1 when inverted.
    pub fn zoom_sign(&self) -> f64 {
        if self.zoom_invert {
            -1.0
        } else {
            1.0
        }
    }

    pub fn view_mode_name(mode: ViewMode) -> &'static str {
        VIEW_MODES
            .iter()
            .find(|(_, m)| *m == mode)
            .map_or("shading_edges", |(n, _)| n)
    }

    /// Every value by its stored name.
    pub(crate) fn to_map(&self) -> Map<String, Value> {
        let mut map = self.extra.clone();
        map.insert(
            "language".into(),
            json!(match self.language {
                Lang::En => "en",
                Lang::Tr => "tr",
            }),
        );
        map.insert("field_decimals".into(), json!(self.field_decimals));
        map.insert("reading_decimals".into(), json!(self.reading_decimals));
        map.insert("length_unit".into(), json!(self.length_unit.name()));
        map.insert("angle_unit".into(), json!(self.angle_unit.name()));
        map.insert("live_preview".into(), json!(self.live_preview));
        map.insert(
            "view_mode".into(),
            json!(Self::view_mode_name(self.view_mode)),
        );
        map.insert("perspective".into(), json!(self.perspective));
        map.insert("background".into(), json!(self.background.name()));
        map.insert("background_color".into(), json!(hex(self.background_color)));
        map.insert("zebra_stripes".into(), json!(self.zebra_stripes));
        map.insert("zebra_angle".into(), json!(self.zebra_angle));
        map.insert("comb_scale".into(), json!(self.comb_scale));
        map.insert("origin_display".into(), json!(self.origin_display.name()));
        map.insert("grid_primary".into(), json!(self.grid_primary));
        map.insert("grid_graduations".into(), json!(self.grid_graduations));
        map.insert("snap_to_point".into(), json!(self.snap_to_point));
        map.insert("snap_3d".into(), json!(self.snap_3d));
        map.insert("show_constraints".into(), json!(self.show_constraints));
        map.insert("zoom_invert".into(), json!(self.zoom_invert));
        map.insert("rotation_percent".into(), json!(self.rotation_percent));
        map.insert("recovery".into(), json!(self.recovery));
        map.insert("backup".into(), json!(self.backup));
        map.insert(
            "step_schema".into(),
            json!(if self.step_ap242 { "ap242" } else { "ap214" }),
        );
        map.insert("log_level".into(), json!(self.log_level.name()));
        map.insert(
            "update".into(),
            json!(if self.manual_update {
                "manual"
            } else {
                "automatic"
            }),
        );
        map
    }

    /// The options of values by their stored names; anything unreadable is
    /// the default.
    fn from_map(mut map: Map<String, Value>) -> Self {
        let d = Options::default();
        let num = |v: Option<Value>| v.and_then(|v| v.as_f64());
        let flag = |v: Option<Value>, default: bool| v.and_then(|v| v.as_bool()).unwrap_or(default);
        let name = |v: Option<Value>| v.and_then(|v| v.as_str().map(str::to_owned));
        let decimals = |v: Option<Value>, default: usize| {
            num(v).map_or(default, |n| {
                (n.round().max(0.0) as usize).min(Self::MAX_DECIMALS)
            })
        };
        let language = match name(map.remove("language")).as_deref() {
            Some("tr") => Lang::Tr,
            _ => d.language,
        };
        let field_decimals = decimals(map.remove("field_decimals"), d.field_decimals);
        let reading_decimals = decimals(map.remove("reading_decimals"), d.reading_decimals);
        let length_unit = name(map.remove("length_unit"))
            .and_then(|n| crate::units::LengthUnit::from_name(&n))
            .unwrap_or(d.length_unit);
        let angle_unit = name(map.remove("angle_unit"))
            .and_then(|n| crate::units::AngleUnit::from_name(&n))
            .unwrap_or(d.angle_unit);
        let live_preview = flag(map.remove("live_preview"), d.live_preview);
        let view_mode = name(map.remove("view_mode"))
            .and_then(|n| VIEW_MODES.iter().find(|(k, _)| *k == n).map(|(_, m)| *m))
            .unwrap_or(d.view_mode);
        let perspective = flag(map.remove("perspective"), d.perspective);
        let background = name(map.remove("background"))
            .and_then(|n| Background::from_name(&n))
            .unwrap_or(d.background);
        let background_color = name(map.remove("background_color"))
            .and_then(|t| parse_hex(&t))
            .unwrap_or(d.background_color);
        let origin_display = name(map.remove("origin_display"))
            .and_then(|n| OriginDisplay::from_name(&n))
            .unwrap_or(d.origin_display);
        let grid_primary = num(map.remove("grid_primary"))
            .filter(|v| Self::GRID_PRIMARY.contains(v))
            .unwrap_or(d.grid_primary);
        let grid_graduations = num(map.remove("grid_graduations"))
            .map(|n| {
                (n.round().max(0.0) as u32)
                    .clamp(*Self::GRADUATIONS.start(), *Self::GRADUATIONS.end())
            })
            .unwrap_or(d.grid_graduations);
        let snap_to_point = flag(map.remove("snap_to_point"), d.snap_to_point);
        let snap_3d = flag(map.remove("snap_3d"), d.snap_3d);
        let show_constraints = flag(map.remove("show_constraints"), d.show_constraints);
        let zoom_invert = flag(map.remove("zoom_invert"), d.zoom_invert);
        let recovery = flag(map.remove("recovery"), d.recovery);
        let backup = flag(map.remove("backup"), d.backup);
        let step_ap242 = match name(map.remove("step_schema")).as_deref() {
            Some("ap242") => true,
            Some("ap214") => false,
            _ => d.step_ap242,
        };
        let log_level = name(map.remove("log_level"))
            .and_then(|n| LogLevel::from_name(&n))
            .unwrap_or(d.log_level);
        let manual_update = match name(map.remove("update")).as_deref() {
            Some("manual") => true,
            Some("automatic") => false,
            _ => d.manual_update,
        };
        let rotation_percent = num(map.remove("rotation_percent"))
            .map(|n| (n.round() as i64).clamp(*Self::ROTATION.start(), *Self::ROTATION.end()))
            .unwrap_or(d.rotation_percent);
        let whole = |map: &mut Map<String, Value>,
                     key: &str,
                     range: &std::ops::RangeInclusive<i64>,
                     default: i64| {
            num(map.remove(key))
                .map(|n| (n.round() as i64).clamp(*range.start(), *range.end()))
                .unwrap_or(default)
        };
        let zebra_stripes = whole(
            &mut map,
            "zebra_stripes",
            &Self::ZEBRA_STRIPES,
            d.zebra_stripes,
        );
        let zebra_angle = whole(&mut map, "zebra_angle", &Self::ZEBRA_ANGLE, d.zebra_angle);
        let comb_scale = whole(&mut map, "comb_scale", &Self::COMB_SCALE, d.comb_scale);
        Options {
            language,
            field_decimals,
            reading_decimals,
            length_unit,
            angle_unit,
            live_preview,
            view_mode,
            perspective,
            background,
            background_color,
            zebra_stripes,
            zebra_angle,
            comb_scale,
            origin_display,
            grid_primary,
            grid_graduations,
            snap_to_point,
            snap_3d,
            show_constraints,
            zoom_invert,
            rotation_percent,
            recovery,
            backup,
            step_ap242,
            log_level,
            manual_update,
            document_units: None,
            theme: d.theme,
            admin: Arc::default(),
            shadowed: Map::new(),
            // What is left are the rows without a field, and what is unknown
            // to this version.
            extra: map,
        }
    }
}

#[cfg(test)]
mod tests;
