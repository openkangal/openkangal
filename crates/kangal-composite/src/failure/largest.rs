// SPDX-License-Identifier: AGPL-3.0-or-later
//! Largest stress and largest strain: each direction on its own.

use super::{larger, Exposure, Mode};
use crate::material::{StrainLimits, Strength};

fn one(value: f64, pull: f64, push: f64, modes: [Mode; 2]) -> Exposure {
    if value >= 0.0 {
        Exposure {
            value: value / pull,
            mode: modes[0],
        }
    } else {
        Exposure {
            value: -value / push,
            mode: modes[1],
        }
    }
}

pub(super) fn along(s: &Strength, s1: f64) -> Exposure {
    one(s1, s.pull1, s.push1, [Mode::FibrePull, Mode::FibrePush])
}

pub(super) fn stress(s: &Strength, [s1, s2, s12]: [f64; 3]) -> Exposure {
    let across = one(s2, s.pull2, s.push2, [Mode::AcrossPull, Mode::AcrossPush]);
    let shear = one(s12, s.shear12, s.shear12, [Mode::Shear; 2]);
    larger(larger(along(s, s1), across), shear)
}

pub(super) fn strain(l: &StrainLimits, strain: [f64; 3]) -> Exposure {
    let as_strength = Strength {
        pull1: l.pull1,
        push1: l.push1,
        pull2: l.pull2,
        push2: l.push2,
        shear12: l.shear12,
        between: None,
    };
    stress(&as_strength, strain)
}
