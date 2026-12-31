// SPDX-License-Identifier: AGPL-3.0-or-later
//! The piece that breaks off a turning body: all of it beyond a plane, or of
//! that only what hangs together with a place
//! (docs/design/impact-cases.md, "A piece that breaks off").

use super::impact::of_length_one;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// A point of the plane it breaks along, mm.
    pub at: [f64; 3],
    /// Square to the plane, from what stays to the piece; of any length.
    pub toward: [f64; 3],
    /// Of all that lies beyond the plane only what this place is in, mm:
    /// beyond the root of one blade there can be the tips of others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<[f64; 3]>,
}

impl Piece {
    /// Half of what turns about the line through `through` along `axis`.
    pub fn half(through: [f64; 3], axis: [f64; 3]) -> Piece {
        // Across the axis, near that of X, Y and Z the axis has least of.
        let axis = of_length_one(axis);
        let least = (0..3).min_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()));
        let least = least.unwrap_or(0);
        let mut toward = axis.map(|v| -v * axis[least]);
        toward[least] += 1.0;
        Piece {
            at: through,
            toward: of_length_one(toward),
            of: None,
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let finite = |d: [f64; 3]| d.iter().all(|v| v.is_finite());
        finite(self.at)
            && finite(self.toward)
            && self.toward != [0.0; 3]
            && self.of.is_none_or(finite)
    }

    pub(super) fn stamp(&self) -> String {
        format!("piece {:?} {:?} {:?} ", self.at, self.toward, self.of)
    }

    /// From what stays to the piece, of length one.
    pub fn direction(&self) -> [f64; 3] {
        of_length_one(self.toward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_body_breaks_along_its_axis() {
        let of = |axis| Piece::half([1.0, 2.0, 3.0], axis);
        assert_eq!(of([0.0, 0.0, 9.0]).toward, [1.0, 0.0, 0.0]);
        assert_eq!(of([-4.0, 0.0, 0.0]).toward, [0.0, 1.0, 0.0]);
        let slanted = of([1.0, 2.0, 2.0]);
        let along: f64 = slanted
            .toward
            .iter()
            .zip([1.0, 2.0, 2.0])
            .map(|(a, b)| a * b)
            .sum();
        assert!(along.abs() < 1e-12 && slanted.is_usable());
        let long: f64 = slanted.direction().iter().map(|v| v * v).sum();
        assert!((long - 1.0).abs() < 1e-12);
    }
}
