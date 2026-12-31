// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lightest parts within limits, on the L-shaped bracket.

use crate::sheet::{force, run, sheet, stiffest};
use glam::DVec3;
use kangal_topology::elastic::Force;
use kangal_topology::{optimise, Cell, Goal, Limit, Problem, Remark, TopologyError};

/// An L of 60 by 60 with arms 24 wide, held at the top, loaded at the end
/// of the lower arm.
fn bracket() -> Problem {
    let mut p = sheet(60, 60, 70_000.0);
    let frame = p.model.frame;
    for (e, c) in p.cells.iter_mut().enumerate() {
        let at = frame.cube(e);
        if at[0] >= 24 && at[1] >= 24 {
            *c = Cell::Empty;
        }
    }
    p.model
        .hold_where(|p| p.y == 60.0 && p.x <= 24.0, [true, true, false]);
    p.loads = vec![force(
        &p,
        |x, y| x == 60.0 && (18.0..=24.0).contains(&y),
        DVec3::Y * -100.0,
    )];
    p
}

/// The lightest part for the compliance that the stiffest part of 40 %
/// reaches has 40 % again: the two goals are two sides of one problem.
#[test]
fn the_lightest_and_the_stiffest_bracket_are_one() {
    let mut p = bracket();
    p.goal = stiffest(0.4);
    let stiff = run(&p);
    p.goal = Goal::Lightest {
        limits: vec![Limit::Compliance {
            load: 0,
            at_most: stiff.compliance[0],
        }],
    };
    let light = run(&p);
    assert!(light.compliance[0] < 1.02 * stiff.compliance[0]);
    assert!((light.volume - 0.4).abs() < 0.015, "{}", light.volume);
}

/// A limit on the displacement of the loaded end is that on the compliance
/// divided by the force.
#[test]
fn a_displacement_can_be_limited() {
    let mut p = bracket();
    let on = p.loads[0].force.on.iter().map(|(n, f)| (*n, *f / 100.0));
    let reading = Force { on: on.collect() };
    let full = optimise(&p, None, &mut |_| {}, &|| false)
        .unwrap()
        .full_compliance[0]
        / 100.0;
    p.goal = Goal::Lightest {
        limits: vec![Limit::Displacement {
            load: 0,
            reading: reading.clone(),
            at_most: 2.0 * full,
        }],
    };
    let o = run(&p);
    println!("{} of {}", o.limits[0], 2.0 * full);
    assert!((o.limits[0] / (2.0 * full) - 1.0).abs() < 0.02);
    assert!((o.compliance[0] / 100.0 / o.limits[0] - 1.0).abs() < 1e-6);
    assert!(o.volume < 0.55, "{}", o.volume);

    p.goal = Goal::Lightest {
        limits: vec![Limit::Displacement {
            load: 0,
            reading,
            at_most: 0.9 * full,
        }],
    };
    let refused = optimise(&p, None, &mut |_| {}, &|| false);
    assert!(matches!(
        refused,
        Err(TopologyError::OutOfReach { limit: 0, .. })
    ));
}

/// The arm alone bends with `6 · 100 N · 36 mm / (24 mm)² = 37.5 MPa`; the full
/// bracket has 103 MPa at the inner corner. With its stress limited the
/// bracket is rounded there: at the same volume its largest stress is well
/// below that of the stiffest.
#[test]
fn a_stress_limit_rounds_the_inner_corner() {
    let bracket_of = |at_most: f64| {
        let mut p = bracket();
        let limits = vec![Limit::Stress { load: 0, at_most }];
        p.goal = Goal::Lightest { limits };
        run(&p)
    };
    let easy = bracket_of(85.0);
    assert!(easy.limits[0] <= 85.0 * 1.01, "{}", easy.limits[0]);
    let o = bracket_of(70.0);
    println!("{} MPa at {:.3}", o.limits[0], o.volume);
    assert!(o.limits[0] <= 70.0 * 1.01, "{}", o.limits[0]);
    // The lower stress costs volume.
    assert!(easy.volume < o.volume && o.volume < 0.75, "{}", o.volume);
    let mut stiff = bracket();
    stiff.goal = stiffest(o.volume);
    let s = run(&stiff);
    let solver = kangal_topology::elastic::Solver::new(&stiff.model, &[stiff.material]).unwrap();
    let largest = |o: &kangal_topology::Outcome| {
        let own = |e: usize| (o.density.values()[e] > 0.5).then_some(stiff.material);
        let all = solver.stresses(&o.answers[0], own).von_mises();
        // The inner corner and what is around it.
        (0..all.len())
            .filter(|e| {
                let at = stiff.model.frame.cube(*e);
                at[0].abs_diff(24) < 8 && at[1].abs_diff(24) < 8
            })
            .map(|e| all[e])
            .fold(0.0, f32::max)
    };
    println!("at the corner {} against {}", largest(&o), largest(&s));
    assert!(largest(&o) < 0.8 * largest(&s));
}

/// Wherever the rounds run out, a part above its limit is called one that
/// misses it, and one that met it before goes out instead.
#[test]
fn a_part_above_its_limit_says_so() {
    for rounds in [4, 12, 25] {
        let mut p = bracket();
        let limits = vec![Limit::Stress {
            load: 0,
            at_most: 85.0,
        }];
        p.goal = Goal::Lightest { limits };
        p.run.rounds = rounds;
        // Not with `run`: a part stopped this early may have loose pieces.
        let o = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
        let said = o.quality(&p).remarks().contains(&Remark::Missed);
        assert_eq!(said, o.limits[0] > 85.0 * 1.01, "{}", o.limits[0]);
    }
}

#[test]
fn it_stops_when_told() {
    let p = bracket();
    let asked = std::cell::Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 60
    };
    let stopped = optimise(&p, None, &mut |_| {}, &stop);
    assert_eq!(
        stopped,
        Err(TopologyError::Elastic(
            kangal_topology::elastic::ElasticError::Stopped
        ))
    );
}
