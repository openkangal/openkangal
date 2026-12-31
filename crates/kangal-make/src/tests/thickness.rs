// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{block, cut, Made};
use crate::thickness::{picture, Band, Reading};
use kangal_kernel::interrupt;
use kangal_kernel::measure::Walls;

/// Walls of 2 on a floor of 3: two colours, no stripe along the rim.
#[test]
fn a_box_has_two_colours_and_no_stripe_at_its_rim() {
    let inside = block([2.0, 2.0, 3.0], [58.0, 38.0, 40.0]);
    let made = Made::new(cut(block([0.0; 3], [60.0, 40.0, 25.0]), &[inside]));
    let walls = Walls::new(&made.solid).unwrap();
    let p = picture(&walls, &made.mesh, Reading::Ball, [1.5, 2.5]).unwrap();
    assert!(!interrupt::stopped());
    let [below, inside, above, _] = p.shares;
    assert_eq!(below, 0.0);
    let least = p.least.unwrap();
    assert!((least.0 - 2.0).abs() < 1e-6, "{least:?}");
    // Bottom, floor, rim, outer and inner sides.
    let whole = 2400.0 + 2016.0 + 384.0 + 25.0 * 200.0 + 22.0 * 184.0;
    // The floor from below and from inside. A ball at the height z of an outer
    // side touches the inner edge at 3 and is 2 + (3 - z)^2 / 2 wide: above 2.5
    // on a strip 2 high round the foot.
    let own = 2400.0 + 2016.0 + 2.0 * 200.0;
    assert!((above * whole - own).abs() < 60.0, "{above} {own}");
    assert!(inside > 0.55, "{inside}");
    // With wide limits it is all one colour.
    let one = picture(&walls, &made.mesh, Reading::Ball, [1.0, 30.0]).unwrap();
    assert!(one
        .pieces
        .iter()
        .all(|(_, b)| *b != Band::Below && *b != Band::Above));
    // Straight through, the rim is as high as the box.
    let ray = picture(&walls, &made.mesh, Reading::Ray, [1.5, 2.5]).unwrap();
    assert!(ray.most.unwrap().0 >= 25.0 - 1e-6);
}

#[test]
fn a_wall_at_the_limit_is_inside() {
    let of = |v| Band::of(Some(v), [2.0, 4.0]);
    assert_eq!((of(2.0), of(4.0)), (Band::Inside, Band::Inside));
    assert_eq!((of(1.99), of(4.01)), (Band::Below, Band::Above));
    assert_eq!(Band::of(None, [2.0, 4.0]), Band::NoWall);
}
