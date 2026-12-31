// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hashin's criteria of 1980 in plane stress (NASA/TM-2003-212663, table 1).

use super::{larger, of_powers, Exposure, Mode};
use crate::material::Strength;

/// The shear strength across the fibres: given, or from the push across them
/// with the usual crack at 53 degrees (same report, equations 10 and 11).
fn across(s: &Strength) -> f64 {
    if let Some([_, across]) = s.between {
        return across;
    }
    let crack = 53f64.to_radians();
    s.push2 * crack.cos() * (crack.sin() + crack.cos() / (2.0 * crack).tan())
}

pub(super) fn exposure(s: &Strength, [s1, s2, s12]: [f64; 3]) -> Exposure {
    let shear = s12 / s.shear12;
    let fibre = if s1 >= 0.0 {
        Exposure {
            value: (s1 / s.pull1).hypot(shear),
            mode: Mode::FibrePull,
        }
    } else {
        Exposure {
            value: -s1 / s.push1,
            mode: Mode::FibrePush,
        }
    };
    let matrix = if s2 >= 0.0 {
        Exposure {
            value: (s2 / s.pull2).hypot(shear),
            mode: Mode::AcrossPull,
        }
    } else {
        let st = across(s);
        let square = (s2 / (2.0 * st)).powi(2) + shear * shear;
        let linear = ((s.push2 / (2.0 * st)).powi(2) - 1.0) * s2 / s.push2;
        Exposure {
            value: of_powers(square, linear),
            mode: Mode::AcrossPush,
        }
    };
    // Shear alone counts in both; it breaks the matrix.
    larger(matrix, fibre)
}
