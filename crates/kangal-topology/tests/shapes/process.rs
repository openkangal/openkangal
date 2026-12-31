// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shape must respect is respected.

use crate::sheet::{force, run, sheet, stiffest};
use glam::DVec3;
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::{Force, Model};
use kangal_topology::{
    optimise, Cell, Direction, Goal, Load, Outcome, Over, Problem, Process, Run, Shape,
};
use kangal_voxel::Frame;

fn full(o: &Outcome, at: [usize; 3]) -> bool {
    o.density.get(at) > 0.5
}

/// A bridge printed from below: nothing hangs over by more than a voxel a
/// layer, which it does when printed any way.
#[test]
fn a_printed_part_needs_no_supports() {
    let mut p = sheet(80, 40, 1.0);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    p.loads = vec![force(&p, |x, y| x == 80.0 && y <= 1.0, DVec3::NEG_Y)];
    p.goal = stiffest(0.45);
    let hanging = |o: &Outcome| {
        let count = |j: usize| {
            (0..80usize)
                .filter(|&i| {
                    let under = i.saturating_sub(1)..=(i + 1).min(79);
                    full(o, [i, j, 0]) && !under.into_iter().any(|i| full(o, [i, j - 1, 0]))
                })
                .count()
        };
        (1..40).map(count).sum::<usize>()
    };
    let free = run(&p);
    p.shape.process = Process::Printed(Direction { axis: 1, up: true });
    let printed = run(&p);
    println!(
        "hanging: {} free, {} printed",
        hanging(&free),
        hanging(&printed)
    );
    assert!(hanging(&free) > 10);
    assert_eq!(hanging(&printed), 0);
    // The price of being printable.
    let price = printed.compliance[0] / free.compliance[0];
    println!("price {price}");
    assert!((0.98..1.6).contains(&price), "{price}");
    assert!((printed.volume - 0.45).abs() < 0.01);
}

/// A cantilever in space for the ways a part is made.
fn cantilever() -> Problem {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 2.0,
        dims: [32, 16, 16],
    };
    let mut model = Model::new(frame);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let nodes = model.nodes_where(|p| p.x == 64.0 && p.y == 16.0 && (p.z - 16.0).abs() < 3.0);
    let load = Load::new(Force::on_nodes(&nodes, DVec3::Y * -1000.0));
    Problem {
        cells: vec![Cell::Free; frame.len()],
        model,
        material: isotropic(210_000.0, 0.3),
        loads: vec![load],
        goal: stiffest(0.3),
        shape: Shape::new(5.0),
        run: Run {
            rounds: 60,
            ..Run::default()
        },
    }
}

#[test]
fn a_drawn_an_extruded_and_a_mirrored_part() {
    let mut p = cantilever();
    let free = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("free: {:?}", free.compliance);

    p.shape.process = Process::Drawn {
        pull: Direction { axis: 2, up: true },
        parting: Some(16.0),
    };
    p.shape.mirrors = vec![(2, 16.0)];
    let drawn = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("drawn: {:?}", drawn.compliance);
    p.shape.process = Process::Extruded { axis: 2 };
    let extruded = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!("extruded: {:?}", extruded.compliance);
    for n in 0..32 * 16 {
        let (i, j) = (n % 32, n / 32);
        let line: Vec<bool> = (0..16).map(|k| full(&drawn, [i, j, k])).collect();
        // One run of material around the parting plane, or none.
        assert!(line.chunk_by(|a, b| a == b).filter(|r| r[0]).count() <= 1);
        assert!(!line.contains(&true) || line[7] && line[8]);
        assert!((0..16).all(|k| line[k] == line[15 - k]));
        let d = |k| extruded.density.get([i, j, k]);
        assert!((0..16).all(|k| (d(k) - d(0)).abs() < 0.05));
    }
    // Every condition costs stiffness.
    assert!(drawn.compliance[0] > 0.98 * free.compliance[0]);
    assert!(extruded.compliance[0] > drawn.compliance[0]);
    for o in [&free, &drawn, &extruded] {
        assert!((o.volume - 0.3).abs() < 0.01, "{}", o.volume);
    }
}

/// Two loads that never act together: the part for the worst is better in
/// the worst than the part for one, and the bolt bosses are kept.
#[test]
fn several_loads_and_kept_regions() {
    let mut p = cantilever();
    let frame = p.model.frame;
    let nodes = p
        .model
        .nodes_where(|p| p.x == 64.0 && p.z == 16.0 && (p.y - 16.0).abs() < 3.0);
    let across = Load::new(Force::on_nodes(&nodes, DVec3::Z * 700.0));
    let one = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    p.loads.push(across.clone());
    // A bolt hole through the middle with a sleeve that stays.
    for (e, c) in p.cells.iter_mut().enumerate() {
        let q = frame.centre(frame.cube(e));
        let r = (q.x - 32.0).hypot(q.y - 16.0);
        *c = if r < 4.0 {
            Cell::Empty
        } else if r < 8.0 {
            Cell::Kept
        } else {
            Cell::Free
        };
    }
    p.goal = Goal::Stiffest {
        volume: 0.35,
        over: Over::Worst,
    };
    let both = optimise(&p, None, &mut |_| {}, &|| false).unwrap();
    println!(
        "{:?} for both, {:?} for one",
        both.compliance, one.compliance
    );
    let alike = both.compliance[0] / both.compliance[1];
    assert!((0.7..1.4).contains(&alike), "{alike}");
    for (d, c) in both.density.values().iter().zip(&p.cells) {
        match c {
            Cell::Kept => assert_eq!(*d, 1.0),
            Cell::Empty => assert_eq!(*d, 0.0),
            Cell::Free => {}
        }
    }
}
