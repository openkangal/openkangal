// SPDX-License-Identifier: AGPL-3.0-or-later
//! Balances over cells: gradients, what flows through faces, and the equation
//! of one carried value. Second order in space.

mod carry;
mod gradient;
mod gradient_back;
mod room;
mod shape;
mod skin;
mod spanned;

pub(crate) use carry::{Carried, Edge, KeptValue, Means, Pace, Transport};
pub(crate) use gradient::{Alone, Gradient};
pub(crate) use gradient_back::Ways;
use room::room;
pub(crate) use shape::{BoundShape, Cells, FaceShape};
