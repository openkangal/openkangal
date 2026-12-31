// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factor on the loads at which something fails, when a part of the stress
//! (temperature, moisture) does not grow with them.

use super::{Exposure, Mode};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reserve {
    /// On the loads; infinite when they never cause a failure, 0 when it fails
    /// without them.
    pub factor: f64,
    pub mode: Mode,
}

/// Shares of a strength beyond which nothing is looked for: heat that presses
/// against the loads can hold a layer that long.
const FARTHEST: f64 = 1e3;

/// Steps from no load to where a convex criterion has failed for sure.
const STEPS: usize = 48;

/// The same for a judge that says only on which side of failure a stress lies:
/// its value is 1 at failure and grows in no known way. `near`: the largest
/// share of a strength in `grown`.
pub(super) fn by_index(
    judge: impl Fn([f64; 3]) -> Exposure,
    near: f64,
    constant: [f64; 3],
    grown: [f64; 3],
) -> Reserve {
    let at = |r: f64| judge([0, 1, 2].map(|i| constant[i] + r * grown[i]));
    let start = at(0.0);
    if start.value >= 1.0 {
        return Reserve {
            factor: 0.0,
            mode: start.mode,
        };
    }
    let mut out = Reserve {
        factor: f64::INFINITY,
        mode: start.mode,
    };
    if near <= 1e-12 {
        return out;
    }
    // Shear under pressure holds more than its strength, several times at most.
    let step = 0.05 / near;
    let mut low = 0.0;
    let mut high = step;
    while at(high).value < 1.0 {
        low = high;
        high = (high + step).max(1.05 * high);
        if high * near > FARTHEST {
            return out;
        }
    }
    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        if at(mid).value >= 1.0 {
            high = mid;
        } else {
            low = mid;
        }
    }
    out.factor = high;
    out.mode = at(high).mode;
    out
}

/// `constant + factor * grown` where the exposure first reaches 1.
pub(super) fn reserve(
    judge: impl Fn([f64; 3]) -> Exposure,
    constant: [f64; 3],
    grown: [f64; 3],
) -> Reserve {
    let at = |r: f64| judge([0, 1, 2].map(|i| constant[i] + r * grown[i]));
    let start = at(0.0);
    if start.value >= 1.0 {
        return Reserve {
            factor: 0.0,
            mode: start.mode,
        };
    }
    let alone = judge(grown);
    if alone.value <= 1e-12 {
        return Reserve {
            factor: f64::INFINITY,
            mode: alone.mode,
        };
    }
    if constant == [0.0; 3] {
        return Reserve {
            factor: 1.0 / alone.value,
            mode: alone.mode,
        };
    }
    // For a convex criterion e(c + r g) >= r e(g) - e(-c).
    let against = judge(constant.map(|v| -v)).value;
    let far = (1.0 + against) / alone.value;
    let (mut low, mut high) = (0.0, far);
    let mut reach = far;
    'search: loop {
        for n in 1..=STEPS {
            let r = reach * n as f64 / STEPS as f64;
            if at(r).value >= 1.0 {
                high = r;
                break 'search;
            }
            low = r;
        }
        // Puck's curve is not convex everywhere.
        reach *= 2.0;
        if reach > 1e6 * far {
            break;
        }
    }
    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        if at(mid).value >= 1.0 {
            high = mid;
        } else {
            low = mid;
        }
    }
    Reserve {
        factor: high,
        mode: at(high).mode,
    }
}
