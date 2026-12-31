// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modules of this crate: each registers its commands, ribbon places and
//! texts (docs/design/registry.md).

pub mod bar_frame;
pub mod bladed_wheel;
pub mod cable_bundle;
mod fillet_radii;
pub mod found_features;
pub mod hole_list;
pub mod in_context;
pub mod lens;
pub mod machine_layout;
pub mod middle_sizes;
mod mould_halves;
mod mould_holes;
pub mod move_face;
pub mod part_bodies;
pub mod part_design;
pub mod part_fillets;
pub mod part_notes;
pub mod part_options;
pub mod part_pattern;
pub mod part_transform;
pub mod pipes;
pub mod reference;
pub mod sheet_metal;
mod sheet_rolled;
mod sheet_stamps;
pub mod standard_part;
pub mod tube;
mod weld_edge;
