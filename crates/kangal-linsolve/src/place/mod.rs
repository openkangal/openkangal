// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a large system is solved: on the processor, or near enough in single
//! precision elsewhere (a graphics card) and corrected here in double
//! precision until it is as exact as the processor alone would have it.
//!
//! This crate knows no card. A program that has a [`Backend`] hands it over
//! once with [`install`]; without one everything stays on the processor.
//! Whatever goes wrong there is a [`Declined`], after which the processor
//! solves the system as if nothing had been tried; the [`log`] tells it.
//! Design: `docs/design/card.md`.

mod iterated;
pub mod log;
mod outer;

pub use iterated::{on_card, Iterated, Kept};
pub use log::Solved;
pub use outer::outer;

use crate::{BlockCsr, Csr, Prolongation};
use kangal_limits::Place;
use std::fmt;
use std::sync::OnceLock;

/// What is known of the three unknowns of a node.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub place: [f64; 3],
    /// Unit vectors at right angles along which its unknowns are; `None`:
    /// the axes of the space.
    pub axes: Option<[[f64; 3]; 3]>,
    /// The unknowns are turns, not shifts.
    pub turns: bool,
    /// Unknowns whose equation is `x = 0`.
    pub held: [bool; 3],
}

/// A symmetric positive definite system to be prepared.
#[derive(Clone, Copy)]
pub enum System<'a> {
    /// Solids: three unknowns for each node.
    Solid {
        matrix: &'a BlockCsr,
        /// What the corner nodes give the others.
        coarse: &'a Prolongation,
        nodes: &'a [Node],
    },
    /// One number for each node, such as a temperature.
    Single(&'a Csr),
    /// The pressure of the cells of a flow: one number for each cell, bound
    /// to its neighbours only.
    Cells(&'a Csr),
}

/// The kinds of [`System`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Solid,
    Single,
    Cells,
}

impl System<'_> {
    pub fn unknowns(&self) -> usize {
        match self {
            System::Solid { matrix, .. } => 3 * matrix.rows(),
            System::Single(matrix) | System::Cells(matrix) => matrix.nrows,
        }
    }
}

/// Why something was not solved elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Declined {
    /// There is no card, or none that can compute.
    NoCard,
    /// It needs so many bytes, which the card does not have free.
    Memory(usize),
    /// The card went away in the middle of the work.
    Lost,
    /// Single precision does not get near enough to the solution.
    Slow,
    /// The matrix does not allow what the card needs.
    Matrix,
    Stopped,
}

impl fmt::Display for Declined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Declined::NoCard => f.write_str("there is no graphics card that can compute"),
            Declined::Memory(bytes) => write!(
                f,
                "the graphics card has less than the {} MB free that it takes",
                bytes.div_ceil(1 << 20)
            ),
            Declined::Lost => f.write_str("the graphics card was lost while it computed"),
            Declined::Slow => {
                f.write_str("the single precision of the graphics card is not enough for it")
            }
            Declined::Matrix => f.write_str("its equations do not suit the graphics card"),
            Declined::Stopped => f.write_str("it was stopped"),
        }
    }
}

/// How near an approximate solution should be.
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    /// The error it may leave, as a part of the solution in energy.
    pub part: f64,
    /// An energy ([`Near::energy`]) of the right side at which nothing is to
    /// be solved any more.
    pub enough: f64,
}

/// What one approximate solution did.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// The right side in the norm of the preconditioner, squared: about the
    /// energy of the error that was left before.
    pub energy: f64,
    /// None: the energy was [`Aim::enough`], and nothing was solved.
    pub rounds: usize,
}

/// One prepared system.
pub trait Prepared: Send + Sync {
    /// `z` near `A⁻¹ r`.
    fn near(
        &self,
        r: &[f64],
        z: &mut [f64],
        aim: Aim,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Near, Declined>;
    /// Takes a system over that differs from the prepared one in its numbers
    /// alone, and by little; `false` when it cannot.
    fn renew(&self, _: &System) -> bool {
        false
    }
    /// The name of the card.
    fn name(&self) -> &str;
}

/// Something that solves systems elsewhere.
pub trait Backend: Send + Sync {
    /// Prepares `system`. The memory is asked for here, before anything is
    /// computed.
    fn prepare(
        &self,
        system: &System,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Prepared>, Declined>;
    /// Is it known to be quicker than the processor for so many unknowns?
    fn pays(&self, kind: Kind, unknowns: usize) -> bool;
    /// Gives back what it keeps for the next system.
    fn let_go(&self) {}
}

static BACKEND: OnceLock<Box<dyn Backend>> = OnceLock::new();

/// Hands the program its backend; the first one stays.
pub fn install(backend: Box<dyn Backend>) {
    let _ = BACKEND.set(backend);
}

/// The backend gives back what it keeps for the next system, if there is one.
pub fn let_go() {
    if let Some(backend) = BACKEND.get() {
        backend.let_go();
    }
}

/// Prepares `system` elsewhere if the setting and its size speak for it.
/// `None`: nobody wanted that, and there is nothing to tell.
fn prepare(
    system: &System,
    stopped: &dyn Fn() -> bool,
) -> Option<Result<Box<dyn Prepared>, Declined>> {
    let kind = match system {
        System::Solid { .. } => Kind::Solid,
        System::Single(_) => Kind::Single,
        System::Cells(_) => Kind::Cells,
    };
    if !wanted(kind, system.unknowns()) {
        return None;
    }
    let backend = BACKEND.get().ok_or(Declined::NoCard);
    Some(backend.and_then(|b| b.prepare(system, stopped)))
}

/// Do the setting and the size speak for another place?
fn wanted(kind: Kind, unknowns: usize) -> bool {
    match kangal_limits::place() {
        Place::Processor => false,
        Place::Card => true,
        Place::Automatic => BACKEND.get().is_some_and(|b| b.pays(kind, unknowns)),
    }
}

#[cfg(test)]
#[path = "../place_tests.rs"]
mod tests;
