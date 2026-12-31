// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cracks by formula: stress intensity, fracture and growth, held against
//! numbers from other sources (docs/design/cracks.md, "Checked against").

mod growing;
mod holding;
mod intensity;
mod placing;

use kangal_crack::{Crack, Shape, Wall};

#[track_caller]
fn near(found: f64, expected: f64, part: f64) {
    let off = (found - expected).abs() / expected.abs();
    assert!(off < part, "{found}, expected {expected}");
}

/// A wall so large that only the crack counts.
const ENDLESS: Wall = Wall {
    thickness: 1e4,
    width: 1e6,
    hole: 10.0,
};

/// A crack through that wall, `length` mm to each side.
fn long(length: f64) -> Crack {
    Crack::new(Shape::Through, 0.0, length)
}
