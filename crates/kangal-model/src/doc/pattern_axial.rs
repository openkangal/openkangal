// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of a circular pattern along its axis (docs/design/part-options.md
//! §4): holes round a pipe, a drum or a cone in several rows, every other row
//! turned by half a spacing.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxialRows {
    /// The original's included; 1: no rows.
    pub rows: u32,
    /// mm along the axis from one row to the next; negative the other way.
    pub spacing: f64,
    /// mm away from the axis from one row to the next, for a cone.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub outward: f64,
    /// Every other row is turned by half an angular spacing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub staggered: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for AxialRows {
    fn default() -> Self {
        AxialRows {
            rows: 1,
            spacing: 20.0,
            outward: 0.0,
            staggered: false,
        }
    }
}

impl AxialRows {
    pub fn is_default(&self) -> bool {
        *self == AxialRows::default()
    }

    /// The number of rows, or the i18n key of why the values give none.
    pub fn layout(&self) -> Result<u32, &'static str> {
        let apart = self.spacing.is_finite() && self.spacing.abs() > 1e-9;
        match self.rows {
            0 => Err("err_pattern_instances"),
            1 => Ok(1),
            _ if !apart || !self.outward.is_finite() => Err("err_pattern_axial_spacing"),
            n => Ok(n),
        }
    }

    /// How far row `a` (0-based) is turned, in angular spacings.
    pub fn turned(&self, a: u32) -> f64 {
        if self.staggered && a % 2 == 1 {
            0.5
        } else {
            0.0
        }
    }
}
