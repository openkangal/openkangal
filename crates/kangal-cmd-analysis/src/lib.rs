// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: structural analysis: studies, supports, loads, results and reports
//! (docs/design/registry.md, ADR-0009). Its modules are registered by the
//! crate `kangal-commands`; nothing here knows of another workbench.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub(crate) mod air_tables;
pub mod analysis_body_meshes;
pub mod analysis_case;
pub mod analysis_connect;
mod analysis_make_mesh;
pub mod analysis_mesh_picture;
pub mod analysis_mesh_words;
mod analysis_pairs;
pub mod analysis_report;
pub mod analysis_run;
pub mod analysis_snapshot;
mod analysis_standing;
pub mod analysis_structure;
pub mod analysis_words;
pub mod apart;
pub(crate) mod blow_words;
pub(crate) mod bolt_tightening;
mod brittle;
pub mod commands;
pub(crate) mod cut_forces;
pub mod design_bench;
pub(crate) mod doubts;
pub(crate) mod engines;
pub(crate) mod fatigue_tables;
mod finer_mesh;
pub(crate) mod flow_tables;
mod force_pair;
pub(crate) mod forms;
pub(crate) mod hand_check;
pub(crate) mod heat_tables;
pub mod help;
mod joined_before;
mod joined_faces;
pub(crate) mod joint_kinds;
pub(crate) mod joint_rating;
pub(crate) mod joint_tables;
pub(crate) mod leaf_words;
mod mesh_doubts;
pub(crate) mod mesh_for_study;
pub(crate) mod mode_motion;
pub(crate) mod mode_pairs;
pub mod modules;
pub(crate) mod nonlinear_tables;
mod nothing_acts;
pub(crate) mod parameter_study;
pub(crate) mod picture;
mod point_holds;
pub(crate) mod reading;
pub(crate) mod result_tables;
pub(crate) mod room_tables;
pub(crate) mod rotor_tables;
pub mod run_tables;
pub mod settings;
pub(crate) mod solution_quality;
mod standard_bolts;
pub(crate) mod study_compare;
pub(crate) mod told_before;
pub(crate) use kangal_cmd_base::table;
#[cfg(test)]
mod test_words;
mod values_by_place;
pub(crate) mod wall_limits;
pub(crate) mod weld_marks;
pub(crate) mod weld_sizes;
mod whole_fields;
mod wished_error;
pub mod worked_out;
