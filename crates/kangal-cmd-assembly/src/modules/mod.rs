// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modules of this crate: each registers its commands, ribbon places and
//! texts (docs/design/registry.md).

pub mod assembly;
pub mod assembly_options;
mod assembly_text;
mod component_state;
mod drill;
mod equal_gaps;
pub mod kinematics;
mod kinematics_more;
mod kinematics_range;
mod looks;
mod product_features;
mod quick_joining;
pub mod standard_parts;
mod tolerance_chain;
mod versions;
mod weld;
