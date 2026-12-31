// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a dimension without a tolerance of its own may be off: the general
//! tolerances of ISO 2768-1:1989, tables 1 and 3 (docs/design/adjoint.md, "What
//! a tolerance matters").

use crate::params::ParamKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Fine,
    Medium,
    Coarse,
}

/// Up to this length, and how far it may be off for each class, mm.
const LENGTHS: [(f64, [Option<f64>; 3]); 8] = [
    (3.0, [Some(0.05), Some(0.1), Some(0.2)]),
    (6.0, [Some(0.05), Some(0.1), Some(0.3)]),
    (30.0, [Some(0.1), Some(0.2), Some(0.5)]),
    (120.0, [Some(0.15), Some(0.3), Some(0.8)]),
    (400.0, [Some(0.2), Some(0.5), Some(1.2)]),
    (1000.0, [Some(0.3), Some(0.8), Some(2.0)]),
    (2000.0, [Some(0.5), Some(1.2), Some(3.0)]),
    (4000.0, [None, Some(2.0), Some(4.0)]),
];
/// The shortest length the table is for, mm.
const LEAST: f64 = 0.5;

impl Class {
    /// To each side of `now`, mm or radians; none: the standard says nothing.
    pub(super) fn off(self, kind: ParamKind, now: f64) -> Option<f64> {
        let column = self as usize;
        match kind {
            ParamKind::Length if now.abs() >= LEAST => {
                let row = LENGTHS.iter().find(|r| now.abs() <= r.0)?;
                row.1[column]
            }
            // For sides of 10 to 50 mm; how long they are is not known here.
            ParamKind::Angle => Some([0.5f64, 0.5, 1.0][column].to_radians()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_has_the_tolerance_of_its_range() {
        let of = |now| Class::Medium.off(ParamKind::Length, now);
        assert_eq!(
            [of(6.0), of(6.1), of(-200.0)],
            [Some(0.1), Some(0.2), Some(0.5)]
        );
        assert_eq!([of(0.2), of(5000.0)], [None, None]);
        assert_eq!(Class::Fine.off(ParamKind::Length, 3000.0), None);
        assert_eq!(Class::Coarse.off(ParamKind::Real, 3.0), None);
    }
}
