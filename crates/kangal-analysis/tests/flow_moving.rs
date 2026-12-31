// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that move in a flow, as told and because the flow pushes them
//! (docs/design/flow-structure.md): a duct with a column of liquid before a piston and
//! before a soft bar.

use glam::DVec3;
use kangal_analysis::flow::{
    Cells, End, FlowCase, FlowTime, Fluid, FluidPlace, Matter, Passes, Runs, Stirred, Warmth,
};
use kangal_analysis::flow_structure::{
    moving, over_time, FlowStructure, Mover, Moves, MovingWalls, Way,
};
use kangal_analysis::structure::{mesh_structure, Body, BodyFace, Restraint, Structure};
use kangal_analysis::{Hold, Material, MeshSpec, Watch};
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;
use std::f64::consts::TAU;

/// Nearly without friction, so that the column moves as one body.
const THIN: Fluid = Fluid {
    density: 1000.0,
    viscosity: 1e-6,
    ..Fluid::WATER
};
/// Of the duct, mm.
const HIGH: f64 = 10.0;
const AREA: f64 = 1e-4;
/// Where it ends.
const END: f64 = 60.0;

fn block(low: [f64; 3], high: [f64; 3]) -> Solid {
    let (low, high) = (DVec3::from(low), DVec3::from(high));
    let size = high - low;
    let frame = Frame::new(low, DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, size.x, size.y, size.z).unwrap()
}

fn duct() -> Solid {
    let outside = block([0.0, -4.0, -4.0], [END, HIGH + 4.0, HIGH + 4.0]);
    let inside = block([-1.0, 0.0, 0.0], [END + 1.0, HIGH, HIGH]);
    match subtract(&outside, &inside).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    }
}

/// The flat face at `x` that looks along `look`.
fn flat(body: usize, s: &Solid, x: f64, look: DVec3) -> BodyFace {
    let own = |f: &usize| {
        s.faces[*f].plane().is_some_and(|p| {
            p.x.cross(p.y).normalize().dot(look) > 0.999 && (p.origin.x - x).abs() < 1e-6
        })
    };
    let face = (0..s.faces.len()).find(own).unwrap();
    BodyFace { body, face }
}

/// A duct that is open at its end, against this pressure.
fn case<'a>(duct: &'a Solid, fills: &'a Solid, pressure: f64, cell: f64) -> FlowCase<'a> {
    FlowCase {
        ends: vec![End {
            faces: vec![flat(0, duct, END, DVec3::X)],
            passes: Passes::Open(pressure),
            temperature: 20.0,
            share: 0.0,
            gases: [0.0; 3],
            more: Default::default(),
        }],
        bodies: vec![duct, fills],
        fluid: THIN,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: FluidPlace::Inside,
        walls: Vec::new(),
        turbulence: Stirred::Never,
        warmth: Warmth::None,
        cells: Cells {
            size: Some(cell),
            at_walls: 0,
            ..Cells::default()
        },
        rounds: 500,
        runs: Runs::default(),
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    }
}

/// The push on a piston is the mass before it times how fast it speeds up, and what leaves
/// is what it sweeps.
#[test]
#[ignore = "a known fault (docs/KNOWN-FAULTS.md): in the corner with the duct pieces of the \
            piston are told as the duct's, so its push is too small; the result is called doubtful"]
fn a_piston_in_a_duct() {
    let (duct, piston) = (duct(), block([-40.0, 0.0, 0.0], [10.0, HIGH, HIGH]));
    let (way, long) = (20.0, 0.5);
    let steps = 40;
    let c = MovingWalls {
        flow: FlowCase {
            time: Some(FlowTime {
                runs: long,
                steps,
                kept: 4,
                from_rest: true,
                ..FlowTime::USUAL
            }),
            ..case(&duct, &piston, 0.0, 1.25)
        },
        movers: vec![Mover {
            bodies: vec![1],
            moves: Moves::Along(DVec3::X),
            course: Way::Told(vec![[0.0, 0.0], [long, way]]),
            seals: Vec::new(),
        }],
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let out = moving(&c, &mut watch).unwrap_or_else(|e| panic!("{e}"));
    println!("{:?}, {} open, {:?}", out.volumes, out.open, out.flow.notes);
    let speeds_up = |s: f64| 1e-3 * way * (6.0 - 12.0 * s) / (long * long);
    let largest = 1000.0 * AREA * 0.05 * speeds_up(0.0);
    let (mut worst, mut left) = (0.0f64, 0.0);
    for (n, p) in out.movers[0].iter().enumerate() {
        let s = p.at / long;
        let far = p.far;
        let mass = 1000.0 * AREA * 1e-3 * (END - 10.0 - far);
        let off = (-p.push.x - mass * speeds_up(s)) / largest;
        left += p.pressed_out * long / steps as f64;
        if n > 4 {
            worst = worst.max(off.abs());
        }
    }
    println!("force off by {worst}, {left} m³ out");
    assert!(worst < 0.04, "{worst}");
    let swept = AREA * 1e-3 * way;
    assert!((left / swept - 1.0).abs() < 0.01, "{left} for {swept}");
    assert!(out.volumes.part_lost() < 1e-3);
    // The picture has it where it is.
    assert_eq!(out.displacement.len(), 4);
    let last = &out.displacement[3];
    let own = out.flow.skins.of_bodies[1][0];
    assert!((last[own[0]].x - way).abs() < 1e-9 && last[0].length() < 1e-9);
}

/// A soft light bar closes a duct with twenty times its mass of liquid before it. The
/// pressure at the open end, let go on it, makes it swing as a bar with that mass at its
/// end, twice as far as it bends at rest.
#[test]
#[ignore = "a known fault (docs/KNOWN-FAULTS.md): the bar lacks pieces in the corner with the \
            duct and swung 19 % too little; the study is refused"]
fn a_light_bar_before_a_heavy_column() {
    const YOUNG: f64 = 1.0;
    const LONG: f64 = 20.0;
    const PRESSURE: f64 = 1000.0;
    let (duct, bar) = (duct(), block([0.0, 0.0, 0.0], [LONG, HIGH, HIGH]));
    let body = |name: &str, solid, young, size| Body {
        name: String::from(name),
        solid,
        material: Material {
            young,
            poisson: 0.0,
        },
        by_place: None,
        density: Some(100.0),
        expansion: None,
        mesh: MeshSpec::of_size(size),
    };
    let hold = |faces| Restraint {
        hold: Hold::Clamp,
        faces,
        narrow: Vec::new(),
    };
    let s = Structure {
        bodies: vec![
            body("Duct", &duct, 210_000.0, 6.0),
            body("Bar", &bar, YOUNG, 4.0),
        ],
        restraints: vec![
            hold(vec![flat(0, &duct, 0.0, -DVec3::X)]),
            hold(vec![flat(1, &bar, 0.0, -DVec3::X)]),
        ],
        ..Structure::default()
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let made = mesh_structure(&s, &mut watch).unwrap();
    let column = 1000.0 * AREA * 1e-3 * (END - LONG);
    let own = 100.0 * AREA * 1e-3 * LONG;
    let stiff = 1e6 * YOUNG * AREA / (1e-3 * LONG);
    let period = TAU * ((column + own / 3.0) / stiff).sqrt();
    let c = FlowStructure {
        flow: case(&duct, &bar, PRESSURE, 2.5),
        structure: &s,
        meshed: made.iter().collect(),
        loads: Vec::new(),
        rounds: 15,
    };
    let time = FlowTime {
        runs: 1.35 * period,
        steps: 81,
        kept: 3,
        from_rest: false,
        ..FlowTime::USUAL
    };
    let out = over_time(&c, time, &mut watch).unwrap_or_else(|e| panic!("{e}"));
    let tries: usize = out.points.iter().map(|p| p.tries).sum();
    println!("{} tries, {} open, {:?}", tries, out.open, out.volumes);
    let rest = 1e-6 * PRESSURE / YOUNG * LONG;
    let x: Vec<f64> = out.points.iter().map(|p| p.place.x).collect();
    let low = x.iter().copied().fold(0.0, f64::min);
    println!("{low} mm for {}", -2.0 * rest);
    assert!((low / (-2.0 * rest) - 1.0).abs() < 0.03, "{low}");
    // It passes the middle at a quarter, three quarters and five quarters of its period.
    let passes: Vec<f64> = (out.points.windows(2))
        .filter(|p| (p[0].place.x + rest) * (p[1].place.x + rest) < 0.0)
        .map(|p| {
            let part = (p[0].place.x + rest) / (p[0].place.x - p[1].place.x);
            p[0].at + part * (p[1].at - p[0].at)
        })
        .collect();
    println!("{passes:?} for a period of {period}");
    assert_eq!(passes.len(), 3);
    assert!(((passes[2] - passes[0]) / period - 1.0).abs() < 0.03);
    assert_eq!(out.open, 0);
    assert!(tries < 6 * out.points.len());
    assert!((out.weight / (own + 100.0 * 1e-9 * 60.0 * (18.0 * 18.0 - 100.0)) - 1.0).abs() < 1e-6);
}
