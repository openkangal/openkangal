// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turbomachinery for OpenKangal (docs/design/bladed-wheel.md): the sizing of
//! stages by mean-line theory, the shape of blades, and bladed wheels and
//! volutes as exact solids. Pure: no document, no user interface, no platform code.

pub mod blade;
pub mod checks;
pub mod duty;
pub mod engine;
pub mod offdesign;
pub mod running;
pub mod shaping;
pub mod sizing;
pub mod spec;
pub mod stages;
pub mod straighten;
pub mod throughflow;
pub mod volute;
pub mod wheel;

pub use duty::{Duty, Figure};
pub use spec::{Fibres, WheelKind, WheelSpec};
