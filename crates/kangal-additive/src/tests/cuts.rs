// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports and plate cut one after the other, and how high a layer rises.

use super::never;
use crate::{build, Blade, Built, Cut, Grid, Material, Order, Plan, Released, Stays};
use glam::DVec3;
use kangal_voxel::Frame;

fn frame(dims: [usize; 3]) -> Frame {
    Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims,
    }
}

fn plan(poisson: f64, strain: [f64; 3], yields: Option<f64>) -> Plan {
    Plan {
        material: Material {
            young: 100_000.0,
            poisson,
            yields,
        },
        strain,
        keep: Vec::new(),
    }
}

/// A plate of 14 by 4 by 2 on a foot of 4 by 4 by 3, held up elsewhere.
fn held_up(yields: Option<f64>) -> (Grid, Built) {
    let on_foot = |p: DVec3| p.z > 3.0 || p.x < 4.0;
    let mut grid = Grid::of(frame([14, 4, 5]), |p| f32::from(u8::from(on_foot(p))));
    grid.support = grid.part.iter().map(|p| 0.5 * (1.0 - p)).collect();
    let how = plan(0.3, [-0.004, -0.004, 0.0], yields);
    let built = build(&grid, &how, &mut |_| {}, &never).unwrap();
    (grid, built)
}

const ALL: [Cut; 4] = [
    Cut {
        order: Order::AtOnce,
        blade: None,
    },
    Cut {
        order: Order::SupportsFirst,
        blade: None,
    },
    Cut {
        order: Order::SupportsFirst,
        blade: Some(Blade {
            axis: 0,
            back: false,
            cuts: 4,
        }),
    },
    Cut {
        order: Order::PlateFirst,
        blade: Some(Blade {
            axis: 1,
            back: true,
            cuts: 3,
        }),
    },
];

fn cut_all(grid: &Grid, built: &Built) -> Vec<Released> {
    let one = |cut| built.release_by(grid, &Stays::Nothing, cut, &never);
    ALL.iter().map(|cut| one(cut).unwrap()).collect()
}

fn largest_gap(a: &Released, b: &Released) -> f64 {
    let both = a.state.moved.iter().zip(&b.state.moved);
    both.map(|(a, b)| (*a - *b).length()).fold(0.0, f64::max)
}

/// A body that never yields forgets the way it was let go.
#[test]
fn without_yielding_the_order_of_the_cuts_does_not_count() {
    let (grid, built) = held_up(None);
    let all = cut_all(&grid, &built);
    let warp = all[0].state.moved.iter().map(|m| m.length());
    let warp = warp.fold(0.0, f64::max);
    assert!(warp > 0.01, "{warp}");
    for one in &all[1..] {
        let gap = largest_gap(&all[0], one);
        assert!(gap < 5e-3 * warp, "{gap} of {warp}");
    }
}

#[test]
fn with_yielding_each_order_keeps_to_the_strength() {
    let yields = 200.0;
    let (grid, built) = held_up(Some(yields));
    for one in cut_all(&grid, &built) {
        assert!(one.over < 0.02, "{}", one.over);
        let all = one.state.stress.iter();
        let most = all.map(|s| crate::von_mises(s.map(f64::from)));
        let most = most.fold(0.0, f64::max);
        assert!(most > 0.0 && most < 1.03 * yields, "{most}");
        // What has yielded stays so.
        let both = one.state.yielded.iter().zip(&built.last.yielded);
        assert!(both.into_iter().all(|(now, before)| now >= before));
    }
}

/// An arm of 24 by 4 on a column: the last layer of 1 mm bends it up by its
/// strain. A program of its own for the flat arm gives 88.5 times the strain;
/// the beam alone, held stiffly, 81.
#[test]
fn an_arm_rises_as_its_last_layer_shrinks() {
    let on = |p: DVec3| p.x < 4.0 || p.z > 4.0;
    let grid = Grid::of(frame([28, 2, 8]), |p| f32::from(u8::from(on(p))));
    let strain = 1e-3;
    let how = plan(0.0, [-strain, 0.0, 0.0], None);
    let built = build(&grid, &how, &mut |_| {}, &never).unwrap();
    assert_eq!(built.rises.len(), 8);
    let last = built.rises[7] / strain;
    assert!((last / 88.5 - 1.0).abs() < 0.05, "{last}");
    // On the plate alone nothing can lift.
    assert!(built.rises[0] < strain, "{}", built.rises[0]);
    // The thinner the arm the higher it goes.
    assert!(built.rises[5] > built.rises[7]);
}

/// Fully held in its plane, all of the strain over the yield stays: twice
/// that of one direction, for it gets thicker by both.
#[test]
fn what_yields_is_counted() {
    let grid = Grid::of(frame([24, 24, 2]), |_| 1.0);
    let (strain, yields) = (0.006, 300.0);
    let how = plan(0.3, [-strain, -strain, 0.0], Some(yields));
    let built = build(&grid, &how, &mut |_| {}, &never).unwrap();
    let got = f64::from(built.last.yielded[grid.frame.index([12, 12, 0])]);
    let hand = 2.0 * (strain - yields * 0.7 / 100_000.0);
    assert!((got / hand - 1.0).abs() < 0.04, "{got} for {hand}");
}

#[test]
fn a_drawn_support_carries_and_leaves_with_the_plate() {
    use super::{a_box, boxes};
    let table = boxes(&[
        a_box([0.0, 0.0, 0.0], [2.0, 4.0, 6.0]),
        a_box([2.0, 0.0, 4.0], [10.0, 4.0, 6.0]),
    ]);
    let block = boxes(&[a_box([5.0, 0.0, 0.0], [10.0, 4.0, 4.0])]);
    let mut grid = Grid::with_supports(&table, &block, DVec3::Z, 0.5).unwrap();
    let [part, drawn] = grid.volumes();
    assert!((part - (48.0 + 64.0)).abs() < 0.5, "{part}");
    assert!((drawn - 80.0).abs() < 0.5, "{drawn}");
    // Only the gap of 3 mm beside the block still wants support.
    grid.hold_up(45f64.to_radians(), 0.5);
    let [_, both] = grid.volumes();
    assert!(both > drawn && both < drawn + 0.5 * 48.0 + 0.5, "{both}");
    grid.hold_up(0.0, 0.5);
    assert_eq!(grid.volumes()[1], drawn);
}
