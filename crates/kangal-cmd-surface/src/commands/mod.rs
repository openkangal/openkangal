// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of surfaces and curves: Surface Design, free-form shapes, laws, and solids cut or closed by a surface.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod blend_rows;
pub mod cage;
mod close_surface;
pub mod curve_laws;
pub mod freeform;
pub mod gsd_surface;
pub mod gsd_wire;
pub mod healing;
mod hiding;
mod limit_box;
pub mod part_split;
pub(crate) mod profile_box;
pub mod sew_surface;
pub mod shaping;
pub mod skin_check;
mod skin_check_heights;
mod skin_check_read;
mod skin_check_rows;
pub mod surface_analysis;
mod surface_analysis_connect;
mod surface_analysis_peaks;
mod surface_analysis_values;
pub mod surface_ops;
pub mod surface_split;
pub mod surface_sweep;
pub mod surface_trim;
pub mod thick_surface;
pub mod wireframe;

pub use close_surface::CloseSurfaceCommand;
pub use freeform::{FfTool, FreeformCommand};
#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
pub use part_split::SplitCommand;
pub use sew_surface::SewSurfaceCommand;
pub use surface_split::SurfaceSplitCommand;
pub use surface_trim::TrimCommand;
pub use thick_surface::ThickSurfaceCommand;
