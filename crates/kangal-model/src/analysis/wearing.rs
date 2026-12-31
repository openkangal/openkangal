// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the faces of a connection lose where they rub
//! (docs/design/nonlinear-case.md, "Wear, and a pressure that enters").

use super::Behaviour;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wearing {
    /// Of the first and the second side, 1e-6 mm³ for each N and m.
    pub sides: [f64; 2],
    /// How often the way of the study is gone.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub repeats: f64,
}

fn once() -> f64 {
    1.0
}

fn is_once(v: &f64) -> bool {
    *v == 1.0
}

impl Wearing {
    /// Nothing wears, once.
    pub const NONE: Wearing = Wearing {
        sides: [0.0; 2],
        repeats: 1.0,
    };

    pub fn is_usable(&self) -> bool {
        let good = |v: &f64| v.is_finite() && *v >= 0.0;
        self.sides.iter().all(good)
            && self.sides.iter().any(|v| *v > 0.0)
            && self.repeats.is_finite()
            && self.repeats > 0.0
    }

    /// Depth over pressure and way, mm²/N.
    pub fn numbers(&self) -> [f64; 2] {
        self.sides.map(|k| 1e-9 * k)
    }
}

impl Behaviour {
    /// Can its sides slide while they press, so that they wear?
    pub fn rubs(&self) -> bool {
        matches!(self, Behaviour::Touching | Behaviour::Friction(_))
    }

    /// Can a pressure get between its sides?
    pub fn lets_in(&self) -> bool {
        self.rubs() || matches!(self, Behaviour::Rough)
    }
}
