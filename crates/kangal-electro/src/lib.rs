// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric and magnetic fields that change slowly or not at all, on
//! tetrahedra that fill the bodies and the room around them.
//!
//! * [`electric`]: charges and voltages at rest: field, capacitances, forces.
//! * [`magnetic`]: steady currents, magnets and iron: field, inductances,
//!   forces; and currents at one frequency with those they drive in metal.
//! * [`circuit`]: conductors joined at their ends, and as the text of a circuit.
//! * [`gas`]: when a gap filled with gas starts to conduct.
//! * [`bars`]: inductances by formula.
//!
//! Nothing here knows solids, documents or a window. The mesh comes from
//! elsewhere ([`ElectroMesh`]); elements have straight edges.
//!
//! **Units**: mm, s, V and A. So a charge is in C, a field in V/mm, a flux
//! density in V·s/mm² (one is 10⁶ T), an energy in J. Forces are given in N
//! (1 J/mm is 1000 N) and torques in N·mm.
//!
//! Design: `docs/design/electro.md`.

pub mod bars;
mod beyond;
pub mod circuit;
mod direct;
pub mod electric;
mod error;
mod far;
pub mod gas;
mod iterate;
pub mod magnetic;
mod mesh;
mod small;

pub use error::ElectroError;
pub use mesh::{ElectroMesh, OuterFace, Outside, RoundEdge, WallEdge, ROUND};

/// The permittivity of empty space, C/(V·mm) (CODATA 2018).
pub const EPSILON_0: f64 = 8.854_187_812_8e-15;

/// The permeability of empty space, V·s/(A·mm) (CODATA 2018).
pub const MU_0: f64 = 1.256_637_062_12e-9;

/// N in a J/mm.
pub const NEWTON: f64 = 1000.0;

/// The shape of the functions on an element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The field is even inside an element.
    First,
    /// The field changes linearly inside an element: far better for the same
    /// time.
    #[default]
    Second,
}

/// How the equations are solved.
#[derive(Clone, Copy)]
pub struct SolveOptions<'a> {
    pub order: Order,
    /// A factor may take so many bytes, usually half of what all solvers may
    /// (a field varies more than a stress, so there are several); above, the equations are solved by
    /// iteration where that is possible.
    pub memory: usize,
    /// Asked often; `true` ends the computation.
    pub stopped: &'a dyn Fn() -> bool,
}

impl Default for SolveOptions<'_> {
    fn default() -> Self {
        SolveOptions {
            order: Order::Second,
            memory: kangal_limits::memory() / 2,
            stopped: &kangal_linsolve::never,
        }
    }
}
