// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large symmetric systems solved on the graphics card, through wgpu, so on
//! any card of Windows, Linux and macOS.
//!
//! * [`levels`]: the system as a row of ever coarser ones in single
//!   precision. No card is needed for it, and [`levels::Cycle`] runs it on
//!   the processor, which is what the card is compared with.
//! * `card`: the device of its own, its shaders, its memory.
//! * `run`: conjugate gradients on the card in short pieces of work.
//!
//! Only this crate knows wgpu. The programs call [`install`]; the solvers
//! find it through `kangal_linsolve::place`, which also corrects what single
//! precision leaves. Design: `docs/design/card.md`.

pub mod levels;

#[cfg(not(target_arch = "wasm32"))]
mod card;
#[cfg(not(target_arch = "wasm32"))]
mod run;

#[cfg(not(target_arch = "wasm32"))]
pub use run::Cards;

/// Gives the card back that waits for the next system; that one opens it anew.
/// For a program whose window lost its device: the system gives both the same
/// one.
pub fn let_go() {
    kangal_linsolve::place::let_go();
}

/// Lets the solvers use the graphics card. No card is touched before a
/// system is large enough for one.
pub fn install() {
    #[cfg(not(target_arch = "wasm32"))]
    kangal_linsolve::place::install(Box::new(Cards::default()));
}
