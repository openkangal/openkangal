// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast models made of finished runs (docs/design/fast-models.md). They answer
//! at once what a computation takes minutes for, inside what they were taught.
//!
//! * [`Network`]: how a place warms up, as few resistances and stores, for any
//!   course of power; [`Warmth`] for every place at once; [`ladder`] in the
//!   form that can be joined to another body.
//! * [`Field`]: a whole field for new inputs, from a few main shapes of the
//!   finished ones.
//! * [`Reduced`]: warmth over time in main shapes while films change.
//! * [`Learned`]: a course over time from some courses, without its equations.
//! * [`Magnet`]: flux linkage and force over current and place from one energy.
//! * [`links`]: conductances between few places from runs under many coolings.
//!
//! No documents and no geometry; the units are those of the numbers given.

mod dense;
mod field;
mod ladder;
mod learned;
mod links;
mod magnet;
mod network;
mod nonneg;
mod reduced;
mod shapes;
mod spline;
mod warmth;

pub use field::{miss, Field, NoField};
pub use ladder::{ladder, Rung};
pub use learned::{Learned, Run};
pub use links::{links, Links, Settled};
pub use magnet::Magnet;
pub use network::{states, Network};
pub use nonneg::nonneg;
pub use reduced::{Operator, Reduced};
pub use shapes::main_shapes;
pub use warmth::{NoWarmth, Warmth};

/// The largest size of `all`; none that is a number stays none.
fn largest(all: impl IntoIterator<Item = f64>) -> f64 {
    let bigger = |a: f64, v: f64| {
        if a.is_nan() || a > v.abs() {
            a
        } else {
            v.abs()
        }
    };
    all.into_iter().fold(0.0, bigger)
}
