// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that touch.

use super::*;
use crate::{Contact, Skin};
use std::sync::Arc;

/// A box between two corners, its faces seen from outside anticlockwise.
fn cuboid(lo: DVec3, hi: DVec3, most: f64) -> Arc<Skin> {
    let p = |i: u32| {
        let of = |bit: u32, l: f64, h: f64| if i & bit == 0 { l } else { h };
        DVec3::new(of(1, lo.x, hi.x), of(2, lo.y, hi.y), of(4, lo.z, hi.z))
    };
    let points: Vec<DVec3> = (0..8).map(p).collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles: Vec<[u32; 3]> = (quads.iter())
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    Arc::new(Skin::new(&points, &triangles, most))
}

/// A box of 20 mm that is `gap` above a table and moves along x.
fn box_on_table(gap: f64, speed: f64, friction: f64) -> Model {
    let size = DVec3::splat(20.0);
    let lo = DVec3::new(-10.0, -10.0, gap);
    let mass = 2e-3;
    let inertia = DMat3::IDENTITY * (mass * 400.0 / 6.0);
    let mut block = Body::new("Box", mass, lo + 0.5 * size, inertia);
    block.speed = DVec3::X * speed;
    let table = [DVec3::new(-30.0, -30.0, -10.0), DVec3::new(30.0, 30.0, 0.0)];
    Model {
        bodies: vec![Body::ground("Table"), block],
        contacts: vec![Contact {
            name: "Contact".into(),
            bodies: [0, 1],
            skins: [cuboid(table[0], table[1], 6.0), cuboid(lo, lo + size, 6.0)],
            stiffness: 10.0,
            bounce: 0.3,
            friction,
        }],
        gravity: DVec3::NEG_Z * G,
        ..Model::default()
    }
}

#[test]
fn a_dropped_box_comes_to_rest_on_the_table() {
    let model = box_on_table(2.0, 0.0, 0.2);
    let out = go(&model, 0.3, 30);
    let last = &out.moments[30];
    let weight = 2e-3 * G;
    assert_near(last.places[1].at.z, 10.0, 0.05);
    assert!(last.speeds[1].along.length() < 0.5);
    let up = last.applied.iter().find(|a| a.body == 1).unwrap().force.z;
    assert_near(up, weight, 0.02 * weight);
    // It lost its height.
    assert_near(last.energy.lost, weight * 2.0, 0.02 * weight * 2.0);
    assert!(out.quality.imbalance < 1e-3, "{:?}", out.quality);
}

#[test]
fn a_pushed_box_slides_to_a_stop() {
    let model = box_on_table(0.0, 300.0, 0.4);
    let out = go(&model, 0.2, 10);
    let last = &out.moments[10];
    let want = crate::hand::sliding_distance(300.0, 0.4, G);
    assert_near(last.places[1].at.x, want, 0.03 * want);
    assert!(last.speeds[1].along.length() < 0.5);
}
