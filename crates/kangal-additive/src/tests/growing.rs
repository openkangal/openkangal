// SPDX-License-Identifier: AGPL-3.0-or-later
//! Builds whose stresses are known by hand.

use super::never;
use crate::{build, Grid, Material, Plan, Stays};
use glam::DVec3;
use kangal_voxel::Frame;

const SHRINKS: f64 = 0.004;
const E: f64 = 100_000.0;

fn plan(yields: Option<f64>) -> Plan {
    Plan {
        material: Material {
            young: E,
            poisson: 0.0,
            yields,
        },
        strain: [-SHRINKS, 0.0, 0.0],
        keep: vec![2],
    }
}

/// `long` × 4 × 4 cubes of 1 mm.
fn slab(long: usize) -> Grid {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [long, 4, 4],
    };
    Grid::of(frame, |_| 1.0)
}

/// In the middle of a long low slab the plate lets nothing shrink: the
/// stress is that of the whole strain. Cut off, it is short by it and free.
#[test]
fn a_long_slab_is_pulled_by_its_plate_and_free_without_it() {
    let grid = slab(64);
    let mut done = 0;
    let built = build(&grid, &plan(None), &mut |k| done = k, &never).unwrap();
    assert_eq!((done, built.kept.len(), built.kept[0].layers), (4, 1, 2));
    let middle = |k: usize| grid.frame.index([32, 2, k]);
    for k in 0..4 {
        let s = f64::from(built.last.stress[middle(k)][0]);
        assert!((s / (E * SHRINKS) - 1.0).abs() < 0.03, "layer {k}: {s}");
    }
    let free = built.release(&grid, &Stays::Nothing, &never).unwrap();
    for k in 0..4 {
        let s = f64::from(free.state.stress[middle(k)][0]);
        assert!(s.abs() < 0.05 * E * SHRINKS, "layer {k}: {s} left");
    }
    // Ten cubes to both sides of the middle, along the lower edge.
    let at = |i: usize| free.sprung[i + 65 * 2].x;
    let short = (at(42) - at(22)) / 20.0;
    assert!((short / -SHRINKS - 1.0).abs() < 0.05, "{short}");
}

/// What yields holds no more than its yield strength, and springs back by
/// that much only.
#[test]
fn a_slab_that_yields_keeps_its_yield_strength() {
    let grid = slab(64);
    let yields = 0.5 * E * SHRINKS;
    let built = build(&grid, &plan(Some(yields)), &mut |_| {}, &never).unwrap();
    assert!(built.over < 0.02, "{}", built.over);
    let at = |j| built.last.stress[grid.frame.index([32, j, 1])].map(f64::from);
    // Its sides get thinner as it yields and what is above bends them, so a
    // cube is pressed or pulled upwards as well: what stays at the strength
    // is the even stress, not the pull along the slab.
    let even = crate::von_mises(at(2));
    assert!((even / yields - 1.0).abs() < 0.02, "{even} for {yields}");
    // Over the width the upward part cancels, and the pull is the strength.
    // Held across too, it can carry a little more than when only pulled.
    let s = (0..4).map(|j| at(j)[0]).sum::<f64>() / 4.0;
    assert!(s > 0.97 * yields && s < 1.2 * yields, "{s} for {yields}");
}

/// A bar of 48 × 8 × 4 cubes in steel, strained 1 % along and across. Cut off
/// without yielding, 480 MPa would be left in places of a steel that holds
/// 250 (docs/design/additive.md, "Off the plate").
#[test]
fn what_is_bent_back_by_the_cut_yields_again() {
    let yields = 250.0;
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 2.5,
        dims: [48, 8, 4],
    };
    let grid = Grid::of(frame, |_| 1.0);
    let steel = Plan {
        material: Material {
            young: 200_000.0,
            poisson: 0.3,
            yields: Some(yields),
        },
        strain: [-0.01, -0.01, 0.0],
        keep: Vec::new(),
    };
    let built = build(&grid, &steel, &mut |_| {}, &never).unwrap();
    let free = built.release(&grid, &Stays::Nothing, &never).unwrap();
    assert!(free.over < 0.02, "{}", free.over);
    let all = free.state.stress.iter();
    let most = all.map(|s| crate::von_mises(s.map(f64::from)));
    let most = most.fold(0.0, f64::max);
    assert!(most > 0.9 * yields && most < 1.02 * yields, "{most}");
}

/// Up it is free to shrink: that alone makes no stress.
#[test]
fn shrinking_up_only_makes_it_lower() {
    let grid = slab(6);
    let mut plan = plan(None);
    plan.strain = [0.0, 0.0, -SHRINKS];
    let built = build(&grid, &plan, &mut |_| {}, &never).unwrap();
    let most = built.last.stress.iter().flatten();
    let most = most.fold(0f32, |m, s| m.max(s.abs()));
    assert!(f64::from(most) < 1e-3 * E * SHRINKS, "{most}");
    let top = built.last.moved.last().unwrap();
    assert!((top.z + SHRINKS).abs() < 1e-6, "{top}");
}

#[test]
fn what_falls_apart_without_supports_is_said() {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [6, 2, 3],
    };
    let mut grid = Grid::of(frame, |p| if (p.x - 3.0).abs() > 1.0 { 1.0 } else { 0.0 });
    grid.support = grid.part.iter().map(|p| 0.5 * (1.0 - p)).collect();
    let built = build(&grid, &plan(None), &mut |_| {}, &never).unwrap();
    let free = built.release(&grid, &Stays::Nothing, &never);
    assert_eq!(free, Err(crate::PrintError::Loose(2)));
}
