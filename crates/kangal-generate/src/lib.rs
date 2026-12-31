// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometry made from results (docs/design/geometry-from-results.md).
//!
//! - [`body`]: from the densities of an optimised part to a smooth body
//!   with sharp kept regions, as an expression of `kangal-implicit`.
//! - [`Space`]: a solid as the voxels of a design space, with its loads and
//!   supports; [`at_points`]: a solution read on the surface of the body.
//! - [`filled`]: how much of each voxel an expression fills; [`recheck`]
//!   computes the smooth body again and compares it with the densities.
//! - [`Sizing`]: from a field (stress, energy, temperature) to a wall, a
//!   strut, a texture depth or a cell size, within limits.
//! - [`Warp`]: cells whose size follows a field, without tearing them.
//! - [`CellLaw`]: the stiffness of a cell over its density, to judge a sized
//!   body before it is built.
//! - [`EvenCell`]: a repeating cell as one even solid with directions;
//!   [`conducts`]: how it passes heat; [`waves`]: which waves run through it.
//! - [`grow`]: a surface that grows where the stress is high and shrinks
//!   where it is low; [`MovingSurface`] takes the faces that may out of a
//!   solid.
//!
//! The expressions are those of the Generative Texture workbench: the
//! results go on there, and to a mesh by `kangal-mesh`.

mod bands;
mod body;
mod cells;
mod check;
mod conducting;
mod even_cell;
mod fill;
mod grow;
mod moving;
mod on_points;
mod sizing;
mod space;
mod warp;

pub use bands::{path_of, waves, Bands, Look, Stop, Waving, WavingError};
pub use body::{body, surface, Around, BodyError, BodySpec, Made, Surface};
pub use cells::{cubic_bases, shares, CellLaw, LawError, LawRow};
pub use check::{recheck, Rechecked};
pub use conducting::conducts;
pub use even_cell::{
    layered, size_for, CellError, CellStiffness, Directions, EvenCell, Filler, Stuffs,
};
pub use fill::{filled, FillError};
pub use grow::{along, grow, Aim, Grown, Growth, GrowthRound};
pub use moving::{MovingFaces, MovingSurface};
pub use on_points::{at_points, AtPoints};
pub use sizing::{Sizing, SizingError};
pub use space::{Space, SpaceError};
pub use warp::{Warp, WarpError, WarpFit};
