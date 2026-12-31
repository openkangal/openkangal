// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases that are mixed into the one of a circuit: water vapour in air, what
//! a flame leaves. Each travels with the flow; its share of the mass is one
//! more unknown at every point of the circuit.

/// A gas that can be in a circuit besides its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Guest {
    pub name: String,
    /// The fluid of the network it is mixed into, by its place: a gas.
    pub fluid: usize,
    pub gas: crate::Gas,
}

/// How much of a guest is in what comes in at an open end, or fills a room
/// at the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub node: usize,
    pub guest: usize,
    /// Of the mass, 0 to 1.
    pub part: f64,
}
