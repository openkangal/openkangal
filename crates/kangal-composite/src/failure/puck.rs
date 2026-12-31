// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puck's criteria in plane stress: the fibres by their stress, and three
//! kinds of cracks between them (sources in docs/design/composites.md).

use super::{larger, largest, Exposure, Mode};
use crate::error::CompositeError;
use crate::material::Strength;
use serde::{Deserialize, Serialize};

/// How steeply the strength in shear along the fibres grows with pressure
/// across them, at no pressure: on the side of the pull and of the push.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slopes {
    pub pull: f64,
    pub push: f64,
}

impl Slopes {
    /// Carbon fibres in epoxy.
    pub const CARBON: Slopes = Slopes {
        pull: 0.35,
        push: 0.30,
    };
    /// Glass fibres in epoxy.
    pub const GLASS: Slopes = Slopes {
        pull: 0.30,
        push: 0.25,
    };

    pub(super) fn check(&self) -> Result<(), CompositeError> {
        let good = |v: f64| (0.0..1.0).contains(&v);
        if good(self.pull) && good(self.push) {
            Ok(())
        } else {
            Err(CompositeError::Setting(
                "the slopes of Puck's criterion lie between 0 and 1",
            ))
        }
    }
}

pub(super) fn exposure(s: &Strength, slopes: &Slopes, [s1, s2, s12]: [f64; 3]) -> Exposure {
    larger(largest::along(s, s1), matrix(s, slopes, s2, s12))
}

fn matrix(s: &Strength, slopes: &Slopes, s2: f64, s12: f64) -> Exposure {
    let r = s.shear12;
    if s2 >= 0.0 {
        let own = (r / s.pull2 - slopes.pull) * s2;
        return Exposure {
            value: (own.hypot(s12) + slopes.pull * s2) / r,
            mode: Mode::BetweenFibresA,
        };
    }
    let p = slopes.push;
    // The strength of the slanted plane against shear across the fibres, and
    // the slope there that goes with it.
    let slanted = if p > 0.0 {
        r / (2.0 * p) * ((1.0 + 2.0 * p * s.push2 / r).sqrt() - 1.0)
    } else {
        0.5 * s.push2
    };
    let p_across = p * slanted / r;
    let turn = r * (1.0 + 2.0 * p_across).sqrt();
    // Under light pressure the crack stands upright.
    if -s2 * turn <= slanted * s12.abs() {
        return Exposure {
            value: ((p * s2).hypot(s12) + p * s2) / r,
            mode: Mode::BetweenFibresB,
        };
    }
    let shear = s12 / (2.0 * (1.0 + p_across) * r);
    let value = (shear.powi(2) + (s2 / s.push2).powi(2)) * s.push2 / -s2;
    let cos = (slanted * value / -s2).min(1.0).sqrt();
    Exposure {
        value,
        mode: Mode::BetweenFibresC {
            crack: cos.acos().to_degrees(),
        },
    }
}
