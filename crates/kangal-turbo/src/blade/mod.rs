// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shape of a blade in the flow path of a wheel
//! (docs/design/bladed-wheel.md): meridional curves ([`meridian`]), the
//! camber surface from blade angles ([`camber`]) and how they run ([`course`]),
//! the skin around it with its thickness, typed or of a known [`section`], and
//! its noses ([`skin`]), and where the skin meets the walls
//! ([`wall`]).
//!
//! The axis of the wheel is Z, the flow enters at the larger z; lengths in
//! mm, angles in radians, positive turning about +Z.

pub mod camber;
pub mod course;
pub mod flank;
pub mod meridian;
pub mod section;
pub mod skin;
pub mod wall;

pub use camber::{Angles, Camber, Fibre, Stacking};
pub use course::{Course, Load, Loaded, Middle, Still};
pub use meridian::Meridian;
pub use section::Section;
pub use skin::{BladeShape, Skin, Station, Tail, Thickness};
pub use wall::Wall;
