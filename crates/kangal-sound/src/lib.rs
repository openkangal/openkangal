// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound: the pressure that swings in air, water or any other still fluid.
//!
//! * [`resonances`]: at which frequencies an enclosed space rings, and with
//!   which shapes of the pressure.
//! * [`Room`]: the sound at given frequencies between walls that swallow some
//!   of it, from sources, moving walls and waves that come in; [`silencer`]
//!   reads what gets through.
//! * [`filling`]: a gas in narrow passages, wool or small holes, where it
//!   rubs; [`panel`]: what a wall lets through.
//! * [`radiation`]: the sound a swinging skin sends into the open, and what a
//!   hard one throws back.
//! * [`together`]: a part that swings with the fluid it holds.
//! * [`heard`]: a pressure over time as the ear takes it.
//! * [`flowing`]: the noise of fans, jets and pipes, estimated.
//!
//! The spaces are meshes of tetrahedra of the fluid. All values swing as
//! `Re(p e^(j w t))`, and complex amplitudes are peak values. Any consistent
//! system of units will do (m, kg, s, Pa or mm, t, s, MPa).
//! Design: `docs/design/sound.md`.

mod affine;
mod error;
pub mod filling;
pub mod flowing;
pub mod gas;
pub mod hand;
pub mod heard;
pub mod levels;
pub mod medium;
pub mod panel;
pub mod piston;
pub mod radiation;
mod resonances;
mod room;
pub mod silencer;
mod space;
pub mod together;
mod walls;
mod waves;

pub use error::SoundError;
pub use kangal_linsolve::c64;
pub use medium::Medium;
pub use resonances::{resonances, Resonance};
pub use room::{Border, Moving, Room, Sound, Source};
pub use space::Space;
pub use walls::Wall;
pub use waves::{Fineness, Verdict};
