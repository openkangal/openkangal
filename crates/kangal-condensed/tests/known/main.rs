// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed parts against what is known (docs/design/condensed-parts.md,
//! "Checked against").

mod arm;
mod beam;
mod files;
mod parts;

#[track_caller]
fn assert_near(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() <= within, "{got} is not {want}");
}
