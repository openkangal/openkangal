// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small motor drawn as solids: what the study gets is what the section
//! says, wherever the motor stands in space.

use super::*;
use crate::{Stage, Watch};
use glam::DVec2;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use std::f64::consts::TAU;

const SLOTS: usize = 12;
const POLES: usize = 10;

fn at(r: f64, angle: f64) -> DVec2 {
    r * DVec2::from_angle(angle)
}

fn round(r: f64) -> Curve2 {
    Curve2::Circle {
        center: DVec2::ZERO,
        radius: r,
    }
}

fn arc(r: f64, from: f64, to: f64) -> Curve2 {
    Curve2::Arc {
        center: DVec2::ZERO,
        start: at(r, from),
        end: at(r, to),
    }
}

/// A piece of a ring.
fn piece([low, high]: [f64; 2], middle: f64, wide: f64) -> [Curve2; 4] {
    let (a, b) = (middle - 0.5 * wide, middle + 0.5 * wide);
    let line = |angle| Curve2::Line {
        a: at(low, angle),
        b: at(high, angle),
    };
    [arc(low, a, b), arc(high, a, b), line(a), line(b)]
}

fn solid(plane: &Plane, curves: &[Curve2], [low, high]: [f64; 2]) -> Solid {
    prism(plane, &regions(&find_loops(curves, 1e-6)), low, high).0
}

/// Rotor, magnets, stator and copper.
fn drawn(plane: &Plane) -> [Solid; 4] {
    let (slot, pole) = (TAU / SLOTS as f64, TAU / POLES as f64);
    let open = 0.5 * slot;
    let long = [0.0, 30.0];
    let magnets: Vec<_> = (0..POLES)
        .flat_map(|k| piece([22.0, 25.0], pole * k as f64, 0.8 * pole))
        .collect();
    let copper: Vec<_> = (0..SLOTS)
        .flat_map(|j| piece([27.5, 37.5], slot * j as f64, 0.9 * open))
        .collect();
    let mut stator = vec![round(45.0)];
    for j in 0..SLOTS {
        let [_, bottom, a, b] = piece([26.0, 38.0], slot * j as f64, open);
        let after = slot * j as f64 + 0.5 * open;
        stator.extend([bottom, a, b, arc(26.0, after, after + slot - open)]);
    }
    [
        solid(plane, &[round(8.0), round(22.0)], long),
        solid(plane, &magnets, long),
        solid(plane, &stator, long),
        // The ends of the windings stand out.
        solid(plane, &copper, [-4.0, 34.0]),
    ]
}

fn case(solids: &[Solid; 4]) -> MachineCase<'_> {
    // A steel of electric machines, A/mm and V·s/mm².
    let points = [
        [0.05, 0.5e-6],
        [0.1, 1.0e-6],
        [0.4, 1.4e-6],
        [2.0, 1.6e-6],
        [10.0, 1.85e-6],
        [40.0, 2.1e-6],
    ];
    let iron = iron_of(&points, 0.97).unwrap();
    let magnet = Stuff::Magnet {
        permeability: 1.05,
        remanence: 1.2e-6,
    };
    let copper = Stuff::Conductor { permeability: 1.0 };
    let own = [
        ("Rotor", iron.clone()),
        ("Magnets", magnet),
        ("Stator", iron),
        ("Copper", copper),
    ];
    let bodies = own.into_iter().zip(solids).map(|((name, stuff), solid)| {
        let is_copper = name == "Copper";
        MachineBody {
            name: name.to_owned(),
            solid,
            stuff,
            turns: None,
            magnet: None,
            resistivity: is_copper.then_some(1.72e-5),
            coercivity: (name == "Magnets").then_some(900.0),
        }
    });
    MachineCase {
        bodies: bodies.collect(),
        axis: None,
        off_middle: 0.0,
        asked: Asked {
            pairs: POLES / 2,
            drawn: 1,
            magnetised: Magnetised::Parallel,
            span: None,
            two_layers: true,
            in_slot: 20.0,
            size: Some(3.0),
            off: 0.0,
            whole: false,
        },
        long: None,
        copper: CopperOf {
            filled: 0.45,
            around_end: None,
            paths: 1,
        },
        sheets: Some(Sheets {
            at_50_hz: 2.7,
            thickness: 0.35,
            resistivity: 5.2e-4,
            density: 7650.0,
            filled: 0.97,
            cut: None,
        }),
        current: 15.0,
        advance: 0.0,
        speed: 1500.0,
        steps: 12,
        pictures: 6,
        range: None,
        slant: Slant::NONE,
        aside: 0.0,
        switches: None,
    }
}

fn run(case: &MachineCase) -> Result<MachineResult, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_: Stage| true,
        stopped: || false,
    };
    compute_machine(case, &mut watch)
}

#[test]
fn a_drawn_motor_turns_and_its_heat_is_all_handed_on() {
    let solids = drawn(&Plane::XY);
    let case = case(&solids);
    let r = run(&case).unwrap();
    assert_eq!((r.slots, r.sectors), (SLOTS, 2));
    assert!((r.long - 30.0).abs() < 1e-6 && (r.gap - 1.0).abs() < 1e-3);
    assert!(r.loaded.torque > 1.0, "{}", r.loaded.torque);
    let off = r.loaded.torque / r.loaded.torque_of_work - 1.0;
    assert!(off.abs() < 0.02, "{off}");
    // The winding of 12 slots and 10 poles, from the tables.
    assert!((r.winding.as_ref().unwrap().factor(1) - 0.933).abs() < 1e-3);
    let sum: f64 = r.heat.iter().sum();
    let handed: f64 = r.placed.heat.iter().sum();
    assert!(r.heat.iter().all(|h| *h > 0.0), "{:?}", r.heat);
    assert!((handed / sum - 1.0).abs() < 0.01, "{handed} {sum}");
    assert!((2..=6).contains(&r.picture.steps.len()));
    let nodes = r.picture.nodes.len();
    for s in &r.picture.steps {
        assert_eq!((s.flux.len(), s.moved.len()), (nodes, nodes));
        assert!(!s.lines.is_empty());
    }
}

#[test]
fn it_does_not_matter_how_the_motor_lies() {
    let of = |plane: Plane| {
        let solids = drawn(&plane);
        let r = run(&MachineCase {
            steps: 6,
            ..case(&solids)
        })
        .unwrap();
        (r.idle.linkage, r.loaded.torque)
    };
    let (up, along) = (of(Plane::XY), of(Plane::YZ));
    assert!((up.0 / along.0 - 1.0).abs() < 5e-3, "{up:?} {along:?}");
    assert!((up.1 / along.1 - 1.0).abs() < 1e-2, "{up:?} {along:?}");
}

#[test]
fn what_is_no_such_machine_is_refused_with_its_reason() {
    let solids = drawn(&Plane::XY);
    let why = |case: &MachineCase| run(case).unwrap_err().to_string();
    let mut none = case(&solids);
    none.bodies.remove(1);
    assert!(why(&none).contains("magnet"));
    let mut along = case(&solids);
    along.bodies[1].magnet = Some(WayOfMagnet::Along(DVec3::Z));
    assert!(why(&along).contains("along the axis"));
    let off = MachineCase {
        off_middle: 100.0,
        ..case(&solids)
    };
    assert!(run(&off).is_err());
}

/// Slant takes the cogging away, the switches add to the current, a rotor off
/// the middle is pulled, and the teeth carry the torque.
#[test]
fn slant_switches_and_forces_come_with_it() {
    let solids = drawn(&Plane::XY);
    let straight = run(&case(&solids)).unwrap();
    // Of 12 slots and 10 poles: 60 waves in a turn.
    let slant = Slant {
        angle: std::f64::consts::TAU / 60.0,
        slices: 3,
    };
    let switches = Switches {
        supply: 100.0,
        hertz: 8000.0,
        is_delta: false,
    };
    let r = run(&MachineCase {
        slant,
        aside: 0.1,
        switches: Some(switches),
        ..case(&solids)
    })
    .unwrap();
    assert!(r.idle.cogging_swing < 1e-6 * straight.idle.cogging_swing);
    let less = r.idle.linkage / straight.idle.linkage;
    assert!((less - slant.factor(5.0)).abs() < 1e-9, "{less}");
    let off = r.loaded.torque / (straight.loaded.torque * slant.factor_of_slices(5.0));
    assert!((off - 1.0).abs() < 0.03, "{off}");
    let own = r.trembling.unwrap();
    assert!(own.current > 0.0 && own.current < 15.0 && own.drive < 1.0);
    assert!(r.pulled.unwrap() > 0.0 && straight.pulled.is_none());
    assert!(r.ends.unwrap() > 0.0);
    // The teeth are pushed back by what the rotor gets.
    let steps = r.forces.teeth.len() as f64;
    let along = r.forces.teeth.iter().flatten().map(|t| t[1]);
    let torque = -along.sum::<f64>() / steps * r.forces.radius * 1e-3;
    assert!((torque / r.loaded.torque - 1.0).abs() < 0.02, "{torque}");
}
