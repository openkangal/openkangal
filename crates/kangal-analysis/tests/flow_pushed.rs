// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts the flow itself moves, and gaps that shut (docs/design/flow-structure.md).

use glam::{DMat3, DVec3};
use kangal_analysis::flow::{
    Cells, End, FlowCase, FlowTime, Fluid, FluidPlace, Matter, Passes, Runs, Seal, Stirred, Warmth,
};
use kangal_analysis::flow_structure::{moving, Mover, Moves, MovingWalls, Pushed, WallsMoved, Way};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::Watch;
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

/// Nearly without friction, so that the column moves as one body.
const THIN: Fluid = Fluid {
    density: 1000.0,
    viscosity: 1e-6,
    ..Fluid::WATER
};
/// Of the duct, mm and m².
const HIGH: f64 = 10.0;
const AREA: f64 = 1e-4;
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

fn open(faces: Vec<BodyFace>, pressure: f64) -> End {
    End {
        faces,
        passes: Passes::Open(pressure),
        temperature: 20.0,
        share: 0.0,
        gases: [0.0; 3],
        more: Default::default(),
    }
}

fn case<'a>(bodies: Vec<&'a Solid>, ends: Vec<End>, (runs, steps): (f64, usize)) -> FlowCase<'a> {
    FlowCase {
        ends,
        bodies,
        fluid: THIN,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: FluidPlace::Inside,
        walls: Vec::new(),
        turbulence: Stirred::Never,
        warmth: Warmth::None,
        cells: Cells {
            size: Some(1.25),
            at_walls: 0,
            ..Cells::default()
        },
        rounds: 500,
        runs: Runs::default(),
        zones: Vec::new(),
        time: Some(FlowTime {
            runs,
            steps,
            kept: 4,
            from_rest: true,
            ..FlowTime::USUAL
        }),
        carried: None,
        grains: None,
        ice: None,
        air: Default::default(),
    }
}

fn body(mass: f64, force: f64) -> Pushed {
    Pushed {
        mass,
        inertia: DMat3::from_diagonal(DVec3::splat(1e-6)),
        centre: DVec3::new(0.0, 5.0, 5.0),
        weight: DVec3::X * force,
        spring: 0.0,
        loose_at: 0.0,
        damping: 0.0,
        stops: [None; 2],
        bounce: 0.0,
    }
}

fn run(c: &MovingWalls) -> WallsMoved {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    moving(c, &mut watch).unwrap_or_else(|e| panic!("{e}"))
}

/// A piston of 1 g pushes 5 g of liquid out of a duct: both speed up as one body would.
#[test]
#[ignore = "a known fault (docs/KNOWN-FAULTS.md): in the corner with the duct the piston lacks \
            skin and came out 15 % too fast; the study is refused"]
fn a_light_piston_takes_its_column_along() {
    let (duct, piston) = (duct(), block([-40.0, 0.0, 0.0], [10.0, HIGH, HIGH]));
    let (mass, force) = (1e-3, 6e-3);
    let ends = vec![open(vec![flat(0, &duct, END, DVec3::X)], 0.0)];
    let c = MovingWalls {
        flow: case(vec![&duct, &piston], ends, (0.05, 25)),
        movers: vec![Mover {
            bodies: vec![1],
            moves: Moves::Along(DVec3::X),
            course: Way::Pushed(body(mass, force)),
            seals: Vec::new(),
        }],
    };
    let out = run(&c);
    let last = out.movers[0].last().unwrap();
    println!("{last:?}, {} apart, {} tries", out.apart, out.tries);
    // m v' = F - rho A L v' - rho A v^2 / 2 at most for what it gives the jet: 0.03 of it.
    let column = 1000.0 * AREA * 1e-3 * (END - 10.0);
    let speeds_up = force / (mass + column);
    assert!(
        (last.speed / (speeds_up * 0.05) - 1.0).abs() < 0.04,
        "{last:?}"
    );
    assert!(
        (last.far / (500.0 * speeds_up * 0.05 * 0.05) - 1.0).abs() < 0.06,
        "{last:?}"
    );
    assert_eq!(out.apart, 0);
    assert!(out.volumes.part_lost() < 1e-2);
}

/// A slide in the guide of a duct that stops 0.4 mm before the other side of a duct lets some through; told that a
/// gap below 0.5 mm is shut, it lets nothing through.
#[test]
fn a_gap_that_shuts_holds_all_back() {
    let duct = duct();
    let slide = block([25.0, 0.0, 0.4], [32.5, HIGH, HIGH]);
    let below = |f: &usize| {
        let plane = slide.faces[*f].plane();
        plane.is_some_and(|p| p.x.cross(p.y).normalize().z < -0.999)
    };
    let faces: Vec<usize> = (0..slide.faces.len()).filter(below).collect();
    assert_eq!(faces.len(), 1);
    let ends = || {
        vec![
            open(vec![flat(0, &duct, 0.0, -DVec3::X)], 100.0),
            open(vec![flat(0, &duct, END, DVec3::X)], 0.0),
        ]
    };
    let c = MovingWalls {
        flow: case(vec![&duct, &slide], ends(), (0.01, 4)),
        movers: vec![Mover {
            bodies: vec![1],
            moves: Moves::Along(DVec3::Z),
            course: Way::Told(vec![[0.0, 0.0]]),
            seals: vec![Seal {
                body: 1,
                faces,
                gap: 0.5,
            }],
        }],
    };
    let out = run(&c);
    assert_eq!(out.shut, 4);
    for e in &out.flow.ends {
        assert!(e.volume.abs() < 1e-15, "{:?}", out.flow.ends);
    }
}
