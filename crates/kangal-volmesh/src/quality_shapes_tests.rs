// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bricks, wedges and pyramids whose measures are known by hand.

use super::*;

const BRICK: [[f64; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 0.0, 1.0],
    [1.0, 1.0, 1.0],
    [0.0, 1.0, 1.0],
];

fn of(ty: ElementType, nodes: &[DVec3]) -> ElementQuality {
    let solid = Solid::new(ty, nodes.iter().map(DVec3::to_array));
    quality(&solid, ty, nodes)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

#[test]
fn ideal_elements_have_one_for_all() {
    for (ty, volume, angles) in [
        (ElementType::Hex8, 1.0, [90.0, 90.0]),
        (ElementType::Wedge6, 0.75f64.sqrt() / 2.0, [60.0, 90.0]),
        (
            ElementType::Pyramid5,
            0.5f64.sqrt() / 3.0,
            [54.735610, 109.471221],
        ),
    ] {
        let q = of(ty, &ideal(ty));
        for v in [
            q.scaled_jacobian.unwrap(),
            q.shape,
            q.aspect_ratio,
            q.edge_ratio,
        ] {
            near(v, 1.0);
        }
        near(q.volume, volume);
        near(q.min_dihedral, angles[0]);
        near(q.max_dihedral, angles[1]);
    }
}

#[test]
fn a_cube_pushed_over_and_a_pyramid_pressed_flat() {
    let pushed = BRICK.map(|[x, y, z]| DVec3::new(x + z, y, z));
    let q = of(ElementType::Hex8, &pushed);
    near(q.scaled_jacobian.unwrap(), 0.707107);
    near(q.shape, 0.75);
    near(q.min_dihedral, 45.0);

    let mut pressed = ideal(ElementType::Pyramid5);
    pressed[4].z *= 0.5;
    let q = of(ElementType::Pyramid5, &pressed);
    near(q.scaled_jacobian.unwrap(), 0.632456);
    near(q.shape, 0.839947);
}

#[test]
fn a_flat_box_is_known_by_its_aspect() {
    let flat = BRICK.map(|[x, y, z]| DVec3::new(10.0 * x, 10.0 * y, z));
    let q = of(ElementType::Hex8, &flat);
    near(q.scaled_jacobian.unwrap(), 1.0);
    near(q.aspect_ratio, 10.0);
    near(q.edge_ratio, 10.0);
}

/// All corners, edge middles and the centre are sound, yet a place inside is
/// turned over.
#[test]
fn a_brick_turned_over_inside_is_found() {
    let nodes = [
        [0.2, -2.2, -0.1],
        [0.9, -0.1, -0.2],
        [1.3, 0.0, -1.8],
        [-1.3, 0.2, -0.3],
        [-1.9, -1.5, 0.9],
        [0.2, -0.9, -0.1],
        [1.6, 2.1, 1.5],
        [-1.3, 1.1, 0.3],
    ]
    .map(DVec3::from);
    let solid = Solid::new(ElementType::Hex8, nodes.iter().map(DVec3::to_array));
    let (least, largest) = brick_range(&|p| solid.det(p));
    assert!(least < -0.0694 + 0.01 * largest, "{least} of {largest}");
    let q = of(ElementType::Hex8, &nodes);
    assert!(q.scaled_jacobian.unwrap() < 2.0 * SCALED_JACOBIAN_TOLERANCE);
}

#[test]
fn an_element_inside_out_has_no_shape() {
    let mut turned = BRICK.map(DVec3::from);
    turned.swap(0, 4);
    turned.swap(1, 5);
    turned.swap(2, 6);
    turned.swap(3, 7);
    let q = of(ElementType::Hex8, &turned);
    near(q.scaled_jacobian.unwrap(), -1.0);
    assert_eq!((q.shape, q.aspect_ratio), (0.0, f64::INFINITY));
    near(q.volume, -1.0);
}

/// A middle node moved along its edge by `d` of it leaves `1 - 4 d` of the
/// determinant at the end it goes to.
#[test]
fn middle_nodes_out_of_place_count() {
    let ty = ElementType::Hex20;
    let mut nodes = BRICK.map(DVec3::from).to_vec();
    let middles = ty
        .edges()
        .iter()
        .map(|(a, b)| 0.5 * (nodes[*a] + nodes[*b]));
    let middles: Vec<DVec3> = middles.collect();
    nodes.extend(middles);
    near(of(ty, &nodes).scaled_jacobian.unwrap(), 1.0);
    let between = ty.middle(0, 1).unwrap();
    nodes[between].x += 0.1;
    near(of(ty, &nodes).scaled_jacobian.unwrap(), 0.6);
    nodes[between].x += 0.2;
    assert!(of(ty, &nodes).scaled_jacobian.unwrap() < 0.0);
}
