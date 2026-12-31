// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light as rays (docs/design/optics.md).
//!
//! * [`glass`]: how glasses bend light of each colour, with their sources;
//! * [`surface`]: how a ray meets a surface: refraction, reflection, the
//!   share of light on each way, coatings;
//! * [`lens`]: a row of surfaces along an axis: focal length, aberrations,
//!   spots, wavefront, contrast, tolerances and the search for a better one;
//! * [`lamp`]: many rays from sources through parts of any shape: how much
//!   light falls where, how it leaves, and its colour;
//! * [`path`]: a way that bends: mirrors, prisms and ruled gratings anywhere
//!   in space, one after the other along a ray;
//! * [`layers`]: light as a wave in thin layers: what goes back and through,
//!   and what layers and round fibres guide along;
//! * [`grooves`]: how much light goes into each order of a grating.
//!
//! Lengths in mm, angles in radians, wavelengths in nm unless a name says
//! otherwise. Indices are those against air at 20 °C, so air counts as 1.
//! No document, no window: the caller brings surfaces and triangles.

mod error;
pub mod glass;
pub mod grooves;
pub mod lamp;
pub mod layers;
mod least;
pub mod lens;
pub mod path;
mod polynomial;
mod random;
pub mod surface;

pub use error::OpticsError;
pub use least::fit;
pub use polynomial::Bend;
pub use random::Random;
