// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of products: components, constraints, clash, section, exploded views and kinematics.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod asm_bill;
pub mod asm_constraints;
pub mod asm_copy;
pub mod asm_distance;
pub mod asm_equal_gaps;
pub mod asm_flexible;
pub mod asm_free;
pub mod asm_insert;
pub mod asm_multi;
pub mod asm_new_part_at;
pub mod asm_new_version;
pub mod asm_section;
mod asm_section_plane;
pub mod asm_snap;
pub mod asm_structure;
pub mod asm_symmetry;
pub mod asm_tools;
pub mod clash;
pub mod component;
pub mod component_state;
pub mod drill;
pub mod explode;
pub mod kinematics;
pub mod manipulation;
pub mod stand_in;
pub mod standard_parts;
pub mod taking_apart;
pub mod tolerance_chain;
pub mod versions;
mod way_out;
pub mod weld;

#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
