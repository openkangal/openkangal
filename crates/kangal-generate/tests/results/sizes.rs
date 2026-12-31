// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sizes that follow a field.

use crate::never;
use glam::DVec3;
use kangal_generate::{Sizing, SizingError, Warp, WarpError};
use kangal_implicit::{Graph, GridLeaf, Limits, Tape, TpmsKind};
use kangal_mesh::{convert, Quality};
use kangal_voxel::{Dense, Frame};
use std::sync::Arc;

fn frame() -> Frame {
    Frame::around(DVec3::ZERO, DVec3::new(60.0, 24.0, 24.0), 2.0, 0).unwrap()
}

#[test]
fn a_size_follows_the_stress_within_its_limits() {
    // A peak of stress in a corner, no value in the last third.
    let field = Dense::of(frame(), |p| {
        if p.x > 40.0 {
            f32::NAN
        } else {
            (100.0 * (-p.length() / 6.0).exp()) as f32
        }
    })
    .unwrap();
    let sizing = Sizing {
        field: [5.0, 50.0],
        size: [0.8, 4.0],
        power: 1.0,
        smooth: 0.0,
        growth: 0.1,
    };
    let size = sizing.apply(&field).unwrap();
    let values = size.values();
    let near = |v: f32, w: f64| (f64::from(v) - w).abs() < 1e-5;
    assert!(near(size.get([0, 0, 0]), 4.0) && near(size.get([29, 11, 11]), 0.8));
    // Nowhere thinner than asked for, and never steeper than allowed.
    for (e, (s, f)) in values.iter().zip(field.values()).enumerate() {
        if f.is_finite() {
            assert!(f64::from(*s) >= sizing.of(f64::from(*f)) - 1e-6);
        }
        let at = frame().cube(e);
        if at[0] > 0 {
            assert!((s - values[e - 1]).abs() <= 0.2 + 1e-5);
        }
    }
    let auto = Sizing::over(&field, [1.0, 2.0]).unwrap();
    assert!(auto.field[0] < 1.0 && auto.field[1] > 5.0 && auto.field[1] < 60.0);
    let none = field.map(|_| f32::NAN);
    assert_eq!(sizing.apply(&none), Err(SizingError::NoField));
    let wrong = Sizing {
        growth: 0.0,
        ..sizing
    };
    assert_eq!(wrong.apply(&field), Err(SizingError::Value("the growth")));
}

/// A gyroid whose cells go from 6 to 12 along the part and whose wall is a
/// field of its own: it meshes in one piece with the fill its walls and
/// cells give.
#[test]
fn a_gyroid_with_growing_cells_stays_whole() {
    let sizes = Dense::of(frame(), |p| (6.0 + 0.1 * p.x) as f32).unwrap();
    let mut pattern = Graph::new();
    let sheet = pattern.tpms(TpmsKind::Gyroid, 8.0, 1e-6).unwrap();
    let tape = Tape::new(&pattern, sheet).unwrap();
    let (warp, fit) = Warp::new("cells", tape, 8.0, &sizes, |_| true, &never).unwrap();
    println!("{fit:?}");
    // Along the axis the sizes can be had, across it only as a compromise.
    assert!(
        fit.off[0] < 0.08 && fit.off[1] < 0.35 && fit.skew < 15.0,
        "{fit:?}"
    );
    // The count of cells along the part: the integral of 1 / size.
    let cells = |y: f64| {
        let end = |x: f64| warp.place(DVec3::new(x, y, 12.0)).x;
        (end(58.0) - end(2.0)) / 8.0
    };
    let want = 10.0 * (11.8f64 / 6.2).ln();
    assert!(
        (cells(12.0) / want - 1.0).abs() < 0.03,
        "{} for {want}",
        cells(12.0)
    );

    let mut g = Graph::new();
    let walls = Dense::of(frame(), |p| (0.8 + 0.02 * p.x) as f32).unwrap();
    let wall = g.leaf(Arc::new(GridLeaf::field("wall", walls)));
    let half = g.constant(-0.5).unwrap();
    let less = g.mul_nodes(wall, half).unwrap();
    let sheet = g.leaf(Arc::new(warp));
    let thick = g.add_nodes(sheet, less).unwrap();
    let space = g
        .cuboid_between(DVec3::splat(1.0), DVec3::new(59.0, 23.0, 23.0))
        .unwrap();
    let root = g.intersection(thick, space).unwrap();
    let tape = Tape::new(&g, root).unwrap();
    let limits = Limits::default();
    let made = convert(
        &tape,
        DVec3::ZERO,
        DVec3::new(60.0, 24.0, 24.0),
        0.5,
        Quality::Preview,
        limits,
    );
    let made = made.unwrap();
    assert!(made.topology.is_watertight());
    // Area of a gyroid per cell: 3.09 / size.
    let part = |x: f64| 3.09 * (0.8 + 0.02 * x) / (6.0 + 0.1 * x);
    let want = (1..=58).map(|x| part(f64::from(x) + 0.5)).sum::<f64>() / 58.0;
    let got = made.mesh.volume() / (58.0 * 22.0 * 22.0);
    println!("fill {got} for {want}");
    assert!((got / want - 1.0).abs() < 0.05, "{got} for {want}");
}

#[test]
fn even_cells_are_left_alone() {
    let sizes = Dense::filled(frame(), 5.0f32).unwrap();
    let mut g = Graph::new();
    let node = g.gyroid(8.0, 0.5).unwrap();
    let pattern = Tape::new(&g, node).unwrap();
    let (warp, fit) = Warp::new("w", pattern.clone(), 8.0, &sizes, |_| true, &never).unwrap();
    assert!(fit.off[1] < 1e-6 && fit.skew < 1e-6);
    let p = DVec3::new(10.0, 5.0, 7.5);
    assert!((warp.place(p) - 1.6 * p).length() < 1e-9);
    let bad = Dense::filled(frame(), 0.0f32).unwrap();
    let refused = Warp::new("w", pattern, 8.0, &bad, |_| true, &never);
    assert_eq!(refused.err(), Some(WarpError::Size));
}
