// SPDX-License-Identifier: AGPL-3.0-or-later
//! A controller: it compares what it senses with what it should be and says
//! how far a valve opens, a heater heats or a motor pulls, 0 to 1.
//! Proportional, with a reset that takes away what error remains.

use crate::curve::Curve;

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub name: String,
    pub senses: Sense,
    /// What the value should be over time, in SI units.
    pub target: Curve,
    /// The error that takes the output from one end to the other. Positive:
    /// more output when the value is too low; negative: when too high.
    pub band: f64,
    /// Seconds in which the error alone would move the output as much again;
    /// `None` for none: the output is a half where there is no error.
    pub reset: Option<f64>,
    /// The output at the start.
    pub start: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// Of a node.
    Pressure(usize),
    Temperature(usize),
    /// How much warmer than its boiling point the fluid is, K.
    AboveBoiling(usize),
    /// Mass flow of a link.
    Flow(usize),
    /// Of a shaft.
    Speed(usize),
}

impl Control {
    /// The output wanted, before it is limited, from the kept part `kept`.
    pub(crate) fn wanted(&self, time: f64, value: f64, kept: f64) -> f64 {
        (self.target.at(time) - value) / self.band + kept
    }
}
