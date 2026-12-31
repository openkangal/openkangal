// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measuring how long something takes (docs/design/diagnostics.md).

/// A running measurement on the platform timer ([`crate::platform::now_ms`]).
#[derive(Clone, Copy, Debug)]
pub struct Stopwatch(Option<f64>);

impl Stopwatch {
    pub fn start() -> Stopwatch {
        Stopwatch(crate::platform::now_ms())
    }

    /// Milliseconds since [`Stopwatch::start`] (0 without a timer).
    pub fn ms(&self) -> f64 {
        match (self.0, crate::platform::now_ms()) {
            (Some(a), Some(b)) => (b - a).max(0.0),
            _ => 0.0,
        }
    }
}
