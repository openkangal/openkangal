// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// A corner 1 beside the line it belongs to: each split halves the piece, where a
/// point on the line would always be 1 away.
#[test]
fn a_piece_from_a_corner_beside_its_curve_gets_shorter_with_every_split() {
    let corner = DVec3::Y;
    let (mut share_x, mut off, mut before) = (8.0, DVec3::ZERO, f64::INFINITY);
    for _ in 0..30 {
        share_x *= 0.5;
        let exact = DVec3::X * share_x;
        let new = led_over(exact, [corner, off], 0.5, 2.0 * share_x);
        off = new - exact;
        let long = new.distance(corner);
        assert!(long < 0.51 * before || before.is_infinite(), "{long}");
        before = long;
    }
    assert!(before < 1e-7);
}

/// Nothing is moved by rounding.
#[test]
fn ends_on_the_curve_leave_the_exact_place() {
    let exact = DVec3::new(0.1, 0.2, 0.3);
    let off = [DVec3::splat(1e-13), DVec3::ZERO];
    assert_eq!(led_over(exact, off, 0.5, 1.0), exact);
}
