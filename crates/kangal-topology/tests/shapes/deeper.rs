// SPDX-License-Identifier: AGPL-3.0-or-later
//! Own weight, greatest thickness, copies, tools from several sides, natural
//! frequencies and heat, each against theory (docs/design/
//! topology-optimisation.md, "Verified by").

use crate::sheet::{force, picture, run, sheet, stiffest};
use glam::DVec3;
use kangal_topology::elastic::stiffness::{isotropic, plane_stress};
use kangal_topology::{
    heat, optimise, Cell, Drive, Goal, Load, Problem, Process, Remark, Repeat, Shape, Tools,
};
use std::f64::consts::TAU;

/// A bar that hangs and carries a load at its end: with a stress that falls from
/// `F L / V + g L` at the end to `F L / V` at the top the work is least,
/// `F (F L / V + g L) L / E` for the load and the weight together. The section
/// goes with one over the square of the stress: 6.4 at the end, 25.6 at the top.
/// The load sits on six voxels in the middle of the end; one over the whole end
/// must first be gathered, which the formula leaves out.
#[test]
fn a_hanging_bar_is_thickest_at_the_top() {
    let (long, wide, volume) = (80.0, 32.0, 0.4);
    let mut p = sheet(80, 32, 1000.0);
    p.material = plane_stress(1000.0, 0.0);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    let load = force(
        &p,
        |x, y| x == long && (y - 0.5 * wide).abs() <= 3.0,
        DVec3::X * 10.0,
    );
    // As much weight as load.
    let g = 10.0 / (long * wide * volume);
    p.loads = vec![Load {
        own: vec![Drive::weight(1e-9, DVec3::X * g * 1e9)],
        ..load
    }];
    p.goal = stiffest(volume);
    let o = run(&p);
    let across = |i: usize| -> f64 {
        let column = (0..32).map(|j| f64::from(o.density.get([i, j, 0])));
        column.sum()
    };
    let filled = o.volume * long * wide;
    let least = 10.0 * (10.0 * long / filled + g * long) * long / 1000.0;
    let worse = o.compliance[0] / least;
    println!(
        "{worse} times the least; {} at the top, {} at the end",
        across(5),
        across(70)
    );
    assert!((0.97..1.1).contains(&worse), "{worse}");
    assert!(across(5) > 2.0 * across(70));
    assert!(o.volume < volume * 1.01);
}

/// Under its weight alone, with nothing that must stay, no part is the best.
#[test]
fn a_part_that_carries_nothing_is_refused() {
    let mut p = sheet(20, 10, 1000.0);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    p.loads = vec![Load {
        own: vec![Drive::weight(7.85e-9, DVec3::Y * -9810.0)],
        ..Load::new(Default::default())
    }];
    let why = optimise(&p, None, &mut |_| {}, &|| false).unwrap_err();
    assert!(why.to_string().contains("nothing to carry"), "{why}");
}

fn cantilever() -> Problem {
    let mut p = sheet(80, 40, 1.0);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    p.loads = vec![force(
        &p,
        |x, y| x == 80.0 && (y - 20.0).abs() < 1.5,
        DVec3::NEG_Y,
    )];
    p
}

#[test]
fn no_ball_larger_than_the_limit_fits() {
    let mut p = cantilever();
    let free = run(&p);
    p.shape.widest = Some(8.0);
    let thin = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("{}", picture(&thin));
    println!("{:?} and {:?}", free.compliance, thin.compliance);
    assert!(thin.too_thick < 0.02, "{}", thin.too_thick);
    assert!(!thin.quality(&p).remarks().contains(&Remark::Missed));
    let price = thin.compliance[0] / free.compliance[0];
    assert!((0.98..1.8).contains(&price), "{price}");
    p.shape.widest = Some(5.0);
    assert!(optimise(&p, None, &mut |_| {}, &|| false).is_err());
}

/// Four panels that are the same.
#[test]
fn copies_along_an_axis_are_equal() {
    let mut p = cantilever();
    p.shape.repeats = vec![Repeat::Along { axis: 0, count: 4 }];
    let o = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("{}", picture(&o));
    // Away from the ends, where the cone meets the outside.
    for i in 25..35 {
        for j in 0..40 {
            let of = |n: usize| o.density.get([i - 20 + 20 * n, j, 0]);
            assert!((of(1) - of(2)).abs() < 1e-3);
        }
    }
    p.shape.repeats = vec![Repeat::Along { axis: 0, count: 3 }];
    assert!(optimise(&p, None, &mut |_| {}, &|| false).is_err());
}

/// Every empty place is open to the left or to the right.
#[test]
fn two_tools_reach_every_hollow() {
    let mut p = cantilever();
    p.shape.process = Process::Cut(Tools::Ends { axis: 1 });
    let o = run(&p);
    for i in 0..80 {
        let line: Vec<bool> = (0..40).map(|j| o.density.get([i, j, 0]) > 0.5).collect();
        let runs = line.chunk_by(|a, b| a == b).filter(|r| r[0]).count();
        assert!(runs <= 1, "{i}: {line:?}");
    }
    assert!((o.volume - 0.5).abs() < 0.02, "{}", o.volume);
}

/// The first root of `x tan x = r`: a rod held at one end with `1 / r` times its
/// mass at the other.
fn even_rod(r: f64) -> f64 {
    let (mut low, mut high) = (0.0, 0.5 * std::f64::consts::PI);
    for _ in 0..60 {
        let x: f64 = 0.5 * (low + high);
        if x * x.tan() > r {
            high = x;
        } else {
            low = x;
        }
    }
    low
}

/// A rod that swings along itself with a mass at its end as heavy as it is:
/// the best has `ω L √(ρ / E) = asinh 1` and tapers to half its section (Turner,
/// "Design of minimum mass structures with specified natural frequencies", 1967).
#[test]
fn a_rod_with_a_mass_at_its_end_tapers() {
    let (long, wide, volume) = (80.0, 24.0, 0.4);
    let (young, dense) = (200_000.0, 7.85e-9);
    let mut p = sheet(80, 24, young);
    // Not the material of a sheet: that one resists no shear across the sheet, so
    // the nodes of its two sides swing apart, lower than the rod does.
    p.material = isotropic(young, 0.0);
    // It moves along itself only.
    p.model.hold_where(|_| true, [false, true, false]);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    let frame = p.model.frame;
    for (e, c) in p.cells.iter_mut().enumerate() {
        if frame.cube(e)[0] == 79 {
            *c = Cell::Kept;
        }
    }
    let end = p.model.nodes_where(|p| p.x == long);
    let mass = volume * long * wide * dense;
    let each = mass / end.len() as f64;
    p.goal = Goal::Highest {
        volume,
        per_volume: dense,
        carried: end.into_iter().map(|n| (n, each)).collect(),
    };
    let o = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("{}", picture(&o));
    let unit = (young / dense).sqrt() / (TAU * long);
    let full = o.full_tones[0] / (unit * even_rod(1.0 / volume));
    assert!((full - 1.0).abs() < 0.005, "{full}");
    let best = o.tones[0] / unit;
    println!("{best} for {} at best", 1f64.asinh());
    assert!((0.78..0.90).contains(&best), "{best}");
    assert!(o.volume < 1.01 * volume);
}

/// Heat made evenly in a square of 40 by 40 that leaves at five nodes in the middle of
/// one side: 0.89054 when it is full; 1.751 for the tree of our own
/// computation with a program of its own, which is one of several nearly as good.
#[test]
fn heat_finds_its_way_out_of_a_square() {
    let mut p = sheet(40, 40, 1.0);
    p.model.holds.clear();
    heat::only_heat(&mut p.model);
    let cold = |q: DVec3| q.x == 0.0 && (q.y - 20.0).abs() < 2.5;
    let cold = p.model.nodes_where(cold);
    heat::keep_cold(&mut p.model, cold);
    p.material = heat::conductor(1.0);
    let nodes = p.model.node_count();
    p.loads = vec![Load::new(heat::heat(
        (0..nodes).map(|n| (n, 1.0 / nodes as f64)),
    ))];
    p.goal = stiffest(0.4);
    p.shape = Shape {
        crisp: false,
        ..Shape::new(2.0)
    };
    p.run = heat::run();
    let o = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("{}", picture(&o));
    println!("{:?} of {:?}", o.compliance, o.full_compliance);
    assert!((o.full_compliance[0] / 0.89054 - 1.0).abs() < 1e-3);
    assert!((o.compliance[0] / 1.75086 - 1.0).abs() < 0.05);
}

/// Along an even bar no place is better than another, so an even grey would be cut
/// through as a whole (560 times as warm). With 40 % of it left the best is 2.5
/// times; the lengths of the edges and the cold ends make it 3.3, own computation.
#[test]
fn an_even_bar_is_not_cut_through() {
    let mut p = sheet(30, 10, 1.0);
    p.model.holds.clear();
    heat::only_heat(&mut p.model);
    let cold = p.model.nodes_where(|q: DVec3| q.x == 0.0);
    heat::keep_cold(&mut p.model, cold);
    p.material = heat::conductor(1.0);
    let warm = p.model.nodes_where(|q: DVec3| q.x == 30.0);
    let count = warm.len() as f64;
    p.loads = vec![Load::new(heat::heat(
        warm.into_iter().map(|n| (n, 1.0 / count)),
    ))];
    let frame = p.model.frame;
    for (e, c) in p.cells.iter_mut().enumerate() {
        if matches!(frame.cube(e)[0], 0 | 29) {
            *c = Cell::Kept;
        }
    }
    p.goal = stiffest(0.4);
    p.shape = Shape::new(3.0);
    p.run = heat::run();
    p.run.rounds = 30;
    let o = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    let times = o.compliance[0] / o.full_compliance[0];
    println!("{} {times}", picture(&o));
    assert!((2.5..4.0).contains(&times), "{times}");
}
