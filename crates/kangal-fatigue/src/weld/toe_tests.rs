// SPDX-License-Identifier: AGPL-3.0-or-later
//! The toe of a weld on a small mesh and its life by hand.

use super::{Along, HotSpot, Plate, Toe, Weld};
use crate::curve_tests::near;
use crate::loading::Loading;
use glam::DVec3;

/// mm between two nodes.
const STEP: f64 = 2.0;
const LONG: u32 = 10;
const WIDE: u32 = 5;

/// A sheet of `LONG` by `WIDE` squares from the origin along `u` and `v`,
/// outwards `u x v`, its nodes behind those there are.
fn sheet(nodes: &mut Vec<DVec3>, u: DVec3, v: DVec3) -> Vec<[u32; 3]> {
    let start = nodes.len() as u32;
    let row = WIDE + 1;
    for i in 0..=LONG {
        for j in 0..=WIDE {
            nodes.push(STEP * (f64::from(i) * u + f64::from(j) * v));
        }
    }
    let mut out = Vec::new();
    for i in 0..LONG {
        for j in 0..WIDE {
            let a = start + i * row + j;
            let (b, c, d) = (a + row, a + row + 1, a + 1);
            out.extend([[a, b, c], [a, c, d]]);
        }
    }
    out
}

/// A plate in x and y that faces z, and a wall on it at `x = 0` that faces
/// x; they share the nodes of that line.
fn corner() -> (Vec<DVec3>, Vec<[u32; 3]>, Vec<[u32; 3]>) {
    let mut nodes = Vec::new();
    let plate = sheet(&mut nodes, DVec3::X, DVec3::Y);
    let first = nodes.len() as u32;
    // Outwards z x -y: the wall runs from y = 0 down, so it is moved up.
    let wall = sheet(&mut nodes, DVec3::Z, -DVec3::Y);
    let moved = |n: DVec3| n + DVec3::Y * STEP * f64::from(WIDE);
    for n in &mut nodes[first as usize..] {
        *n = moved(*n);
    }
    let all = nodes.clone();
    let same = |n: u32| {
        let at = |m: &DVec3| m.distance(all[n as usize]) < 1e-9;
        all.iter().position(at).unwrap() as u32
    };
    let wall = wall.into_iter().map(|t| t.map(same)).collect();
    (nodes, plate, wall)
}

fn toes(nodes: &[DVec3], triangles: Vec<[u32; 3]>, wall: &[[u32; 3]]) -> Vec<Toe> {
    let plate = Plate { nodes, triangles };
    let mut lines = plate.toes(wall);
    assert_eq!(lines.len(), 1);
    lines.remove(0)
}

#[test]
fn the_toe_is_where_plate_and_weld_meet() {
    let (nodes, plate, wall) = corner();
    let line = toes(&nodes, plate, &wall);
    assert_eq!(line.len(), WIDE as usize + 1);
    near(line.last().unwrap().at, STEP * f64::from(WIDE), 1e-12);
    for t in &line {
        assert!((t.across - DVec3::X).length() < 1e-12, "{:?}", t.across);
        assert!(t.along.y.abs() > 1.0 - 1e-12);
        assert_eq!(nodes[t.node as usize].x, 0.0);
    }
}

/// 100 MPa at the toe, falling by 2 MPa for each mm.
#[test]
fn a_straight_stress_gives_the_life_of_its_class() {
    let (nodes, plate, wall) = corner();
    let line = toes(&nodes, plate.clone(), &wall);
    let field: Vec<[f64; 6]> = nodes
        .iter()
        .map(|n| [100.0 - 2.0 * n.x, 0.0, 0.0, 0.0, 0.0, 0.0])
        .collect();
    let plate = Plate {
        nodes: &nodes,
        triangles: plate,
    };
    let toe = &line[2];
    let read = plate.structural(toe, &field, HotSpot::Linear, 10.0);
    let read = read.unwrap();
    near(read[0], 100.0, 1e-3);
    // The plate ends after 20 mm.
    let beyond = plate.structural(toe, &field, HotSpot::Linear, 30.0);
    assert!(beyond.is_none());
    let mut along = Along {
        weld: Weld::new(100.0),
        shear: Some(80.0),
        loading: Loading::ZeroToMax,
        raised: 1.0,
        wanted: 1e6,
    };
    let stress = [[100.0, 0.0, 0.0, 0.0, 0.0, 0.0]];
    let j = along.judge(toe, &stress).unwrap();
    near(j.used(), 0.5, 1e-6);
    near(j.range, 100.0, 1e-9);
    near(along.reserve(toe, &stress).unwrap(), 2f64.cbrt(), 1e-6);
    // Shear of its class beside it, slope 5: the shares add up.
    let both = [[100.0, 0.0, 0.0, 0.0, 0.0, 80.0]];
    near(along.judge(toe, &both).unwrap().used(), 1.0, 1e-6);
    // Plates out of line by a tenth more stress.
    along.raised = 1.1;
    near(
        along.judge(toe, &stress).unwrap().used(),
        0.5 * 1.1f64.powi(3),
        1e-6,
    );
}

/// Two toes that nothing damages: class 100 with a range of 10 MPa may have
/// ten times the loads for two million repeats, class 90 with 40 MPa 2.25.
#[test]
fn the_least_reserve_of_many_is_found_whatever_comes_first() {
    let toe = {
        let (nodes, plate, wall) = corner();
        toes(&nodes, plate, &wall)[2]
    };
    let of = |class: f64| Along {
        weld: Weld::new(class),
        shear: None,
        loading: Loading::ZeroToMax,
        raised: 1.0,
        wanted: 2e6,
    };
    let across = |s: f64| toe.across.to_array().map(|c| c * c * s);
    let pull = |s: f64| {
        let [x, y, z] = across(s);
        [[x, y, z, 0.0, 0.0, 0.0]]
    };
    let all = [(of(100.0), pull(10.0), 10.0), (of(90.0), pull(40.0), 2.25)];
    for order in [[0, 1], [1, 0]] {
        let mut least = f64::INFINITY;
        for (along, stress, own) in order.map(|i| all[i].clone()) {
            assert_eq!(along.judge(&toe, &stress).unwrap().used(), 0.0);
            let found = along.reserve_below(least, &toe, &stress).unwrap();
            assert_eq!(found.is_some(), own < least);
            least = found.unwrap_or(least);
            near(least, least.min(own), 1e-6);
        }
        near(least, 2.25, 1e-6);
    }
}
