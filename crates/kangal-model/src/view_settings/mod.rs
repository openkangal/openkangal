// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a named view keeps of the 3D view (docs/design/view-display.md):
//! where it looks from and the section that is on. The user's settings of
//! the view are above (`kangal_core::view_settings`).

mod camera;
mod cut_face;
mod outline;
mod section;

pub use camera::CameraState;
pub use cut_face::cut_face;
pub use outline::outline;
pub use section::{Cut, Keep, Section, MAX_CUTS};
