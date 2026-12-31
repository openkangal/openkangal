// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a front end reads from the session, as JSON for an agent, and the
//! compact "what changed" summary returned after every mutating tool call.
//!
//! Units: lengths and coordinates in millimetres, angles in degrees (the core
//! keeps radians; conversion happens only here and in `tools`).

use kangal_core::build::Shape;
use kangal_core::command::{Field, FieldValue, Pick, SelFilter, SelItem, Unit};
use kangal_core::doc::{FeatureId, FeatureKind, Limit, LimitType, Reference, TranslationMode};
use kangal_core::i18n::tr;
use kangal_core::kernel::brep::{BodyKind, Curve, Surface};
use kangal_core::naming::{SubName, SubRef};
use kangal_core::session::Session;
use kangal_core::sketch::{
    ConstraintKind, ElementRole, Geom, Part, Ref, Sketch, SketchEntity, Support,
};
use kangal_core::workbench::{command_info, commands, WorkbenchId};
use kangal_core::{DVec2, DVec3};
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ---- numbers ---------------------------------------------------------------------

/// Rounds away floating point noise (1e-9) and negative zero.
pub fn round(x: f64) -> f64 {
    let r = (x * 1e9).round() / 1e9;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// The designation of a hole thread's table row (`M8`), if it is one.
fn hole_thread_size(thread: &kangal_core::doc::Thread) -> Option<&'static str> {
    kangal_core::thread::row_of(thread).map(|i| kangal_core::thread::table(thread.standard)[i].name)
}

pub fn num(x: f64) -> Value {
    if x.is_finite() {
        json!(round(x))
    } else {
        Value::Null
    }
}

pub fn v2(p: DVec2) -> Value {
    json!([num(p.x), num(p.y)])
}

pub fn v3(p: DVec3) -> Value {
    json!([num(p.x), num(p.y), num(p.z)])
}

/// A number for text: at most 6 decimals, no trailing zeros.
pub fn fmt(x: f64) -> String {
    let s = format!("{:.6}", round(x));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn fmt2(p: DVec2) -> String {
    format!("({}, {})", fmt(p.x), fmt(p.y))
}

pub use kangal_core::constrain::{constraint_kind_name, constraint_name};

mod analysis;
mod application;
mod dialog;
mod drawing;
mod elements;
mod labels;
mod on_solid;
mod part_notes;
mod part_options;
mod placed;
mod renamed;
mod rows_cable;
mod rows_fillet;
mod rows_frame;
mod rows_lens;
mod rows_model;
mod rows_other;
mod rows_part_design;
mod rows_pipes;
mod rows_skin_check;
mod rows_standard;
mod rows_surface;
mod rows_wheel;
mod sketch;
mod solid;
mod subs;
mod summary;
mod tree;
pub(crate) use analysis::step_key;
pub use application::{
    command_json, failed_features_json, refusal, ribbon_json, shortcuts_json, state_json,
    toolbars_json, warned_features_json,
};
use dialog::graphics_json;
pub use dialog::{
    dialog_json, field_json, messages_json, param_from_number, param_number, parameters_json,
    put_words, refused_text, short_dialog, tool_settings_json, value_fields_json,
};
pub(crate) use drawing::{things as drawing_things, Thing};
use elements::{
    element_json, pattern_json, reference_text, support_text, thread_copy_json, transformation_json,
};
pub(crate) use labels::filter_name;
pub use labels::{
    feature_name, item_json, kind_name, part_name, ref_name, role_name, shown_value, sub_display,
    sub_text, sub_text_short, workbench_key,
};
use labels::{item_text, kept_measures_json};
use on_solid::numbered;
pub use on_solid::{is_old, OnSolid};
pub use placed::{holes, sketch_axes};
use rows_model::model_row;
use rows_other::other_row;
use rows_part_design::part_design_row;
use rows_skin_check::skin_check_row;
use rows_surface::surface_row;
pub use sketch::entity_json;
use sketch::{sketch_json, status_name};
use solid::{
    arr, bbox, generator_name, implicit_reading, link_json, materials_json, params_object,
    sets_json, shapes_of, solid_conversion_reading,
};
pub use solid::{
    body_kind_name, mesh_json, points_json, resolved_json, sheet_json, solid_json, wire_json,
};
pub use subs::{curve_json, face_extent, face_tris, subs_json, surface_json};
use summary::revolution_axis_name;
pub use summary::{param_text, point_of, summary_json, Snapshot};
use tree::{bodies_json, freeform_reading, limit_json, limit_text, tree_json};
