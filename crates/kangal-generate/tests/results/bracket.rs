// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bracket from its design space to a mesh.

use crate::never;
use glam::DVec3;
use kangal_generate::{body, filled, recheck, Around, BodyError, BodySpec};
use kangal_implicit::{Graph, Limits, NodeId, Tape};
use kangal_mesh::{convert, Quality};
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::Model;
use kangal_topology::{optimise, Cell, Goal, Load, Over, Problem, Run, Shape};
use kangal_voxel::{Dense, Frame};

const SIZE: DVec3 = DVec3::new(72.0, 24.0, 40.0);
/// Two bolts through the wall side, along x, and a pin across the far end.
const BOLTS: [f64; 2] = [8.0, 32.0];
const BOLT: f64 = 3.0;
const PIN: (f64, f64) = (62.0, 12.0);
const PIN_RADIUS: f64 = 5.0;

/// The exact shapes of the bracket.
fn shapes(g: &mut Graph) -> Around {
    let along = |g: &mut Graph, [radius, long]: [f64; 2], axis: DVec3, at: DVec3| -> NodeId {
        let bar = g.cylinder(radius, long).unwrap();
        let turned = g.rotate(bar, axis, std::f64::consts::FRAC_PI_2).unwrap();
        g.translate(turned, at).unwrap()
    };
    let space = g.cuboid_between(DVec3::ZERO, SIZE).unwrap();
    let plate = g
        .cuboid_between(DVec3::ZERO, DVec3::new(4.0, SIZE.y, SIZE.z))
        .unwrap();
    let mut kept = vec![plate];
    let mut empty = Vec::new();
    for z in BOLTS {
        empty.push(along(g, [BOLT, 16.0], DVec3::Y, DVec3::new(0.0, 12.0, z)));
    }
    let pin = DVec3::new(PIN.0, 0.0, PIN.1);
    let sleeve = along(g, [PIN_RADIUS + 4.0, 200.0], DVec3::X, pin);
    kept.push(g.intersection(sleeve, space).unwrap());
    empty.push(along(g, [PIN_RADIUS, 200.0], DVec3::X, pin));
    Around {
        space: Some(space),
        kept,
        empty,
    }
}

fn any(g: &Graph, nodes: &[NodeId], p: DVec3) -> bool {
    nodes
        .iter()
        .any(|n| Tape::new(g, *n).unwrap().eval(p) < 0.0)
}

#[test]
fn a_bracket_from_its_space_to_a_mesh() {
    let mut g = Graph::new();
    let around = shapes(&mut g);
    let frame = Frame::around(DVec3::ZERO, SIZE, 2.0, 0).unwrap();
    let cells: Vec<Cell> = (0..frame.len())
        .map(|e| {
            let p = frame.centre(frame.cube(e));
            if any(&g, &around.empty, p) {
                Cell::Empty
            } else if any(&g, &around.kept, p) {
                Cell::Kept
            } else {
                Cell::Free
            }
        })
        .collect();
    let mut model = Model::new(frame);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let sleeve: Vec<usize> = (0..frame.len())
        .filter(|e| cells[*e] == Cell::Kept && frame.cube(*e)[0] > 3)
        .collect();
    let middle = DVec3::new(PIN.0, 12.0, PIN.1);
    let force = model.spread(sleeve, DVec3::new(0.0, 0.0, -900.0), DVec3::ZERO, middle);
    let problem = Problem {
        model,
        material: isotropic(70_000.0, 0.33),
        cells,
        loads: vec![Load::new(force)],
        goal: Goal::Stiffest {
            volume: 0.35,
            over: Over::All,
        },
        shape: Shape::new(5.0),
        run: Run {
            rounds: 60,
            ..Run::default()
        },
    };
    let done = optimise(&problem, None, &mut |_| {}, &never).unwrap();
    // A crumb that hangs on nothing.
    let mut density = done.density.clone();
    let crumb = frame.index([30, 1, 18]);
    assert!(
        density.values()[crumb] < 0.5,
        "the test needs an empty place"
    );
    density.values_mut()[crumb] = 1.0;

    let space: Vec<bool> = problem.cells.iter().map(|c| *c != Cell::Empty).collect();
    let kept: Vec<usize> = (0..frame.len())
        .filter(|e| problem.cells[*e] == Cell::Kept)
        .collect();
    let spec = BodySpec {
        blend: 1.5,
        ..BodySpec::default()
    };
    let made = body(&mut g, &density, &space, &kept, &around, &spec).unwrap();
    println!(
        "level {}, dropped {:?}, {} bytes",
        made.level, made.dropped, made.memory
    );
    assert_eq!(made.dropped, (1, 1));

    // The bores and the wall are exact, whatever the voxels.
    let e = Tape::new(&g, made.root).unwrap();
    for n in 0..16 {
        let a = n as f64 * std::f64::consts::TAU / 16.0;
        let at = |r: f64| DVec3::new(PIN.0 + r * a.cos(), 12.0, PIN.1 + r * a.sin());
        assert!(e.eval(at(PIN_RADIUS - 1e-6)) > 0.0 && e.eval(at(PIN_RADIUS + 1e-6)) < 0.0);
        let bolt = |r: f64| DVec3::new(2.0, 12.0 + r * a.cos(), BOLTS[0] + r * a.sin());
        assert!(e.eval(bolt(BOLT - 1e-6)) > 0.0 && e.eval(bolt(BOLT + 1e-6)) < 0.0);
    }
    assert!(
        e.eval(DVec3::new(-1e-6, 5.0, 20.0)) > 0.0 && e.eval(DVec3::new(1e-6, 5.0, 20.0)) < 0.0
    );

    let tape = Tape::new(&g, made.root).unwrap();
    let mesh = convert(
        &tape,
        DVec3::ZERO,
        SIZE,
        1.0,
        Quality::Export,
        Limits::default(),
    )
    .unwrap();
    assert!(mesh.topology.is_watertight(), "{:?}", mesh.topology);
    let full = filled(&tape, frame, &never).unwrap();
    let volume = full.values().iter().map(|f| f64::from(*f)).sum::<f64>() * frame.cell_volume();
    println!(
        "{} triangles, volume {} and {volume}",
        mesh.mesh.triangles.len(),
        mesh.mesh.volume()
    );
    assert!((mesh.mesh.volume() / volume - 1.0).abs() < 0.02);

    let checked = recheck(&problem, &done, &full, &never).unwrap();
    println!("{checked:?}, softer by {}", checked.softer());
    assert_eq!(checked.pieces, 1);
    assert!((checked.volume[1] / checked.volume[0] - 1.0).abs() < 0.08);
    assert!(checked.softer().abs() < 0.15, "{}", checked.softer());
}

#[test]
fn a_ball_fills_its_volume() {
    let mut g = Graph::new();
    let ball = g.sphere(8.0).unwrap();
    let tape = Tape::new(&g, ball).unwrap();
    let frame = Frame::around(DVec3::splat(-10.0), DVec3::splat(10.0), 1.0, 0).unwrap();
    let full = filled(&tape, frame, &never).unwrap();
    let volume: f64 = full.values().iter().map(|f| f64::from(*f)).sum();
    let want = 4.0 / 3.0 * std::f64::consts::PI * 512.0;
    assert!((volume / want - 1.0).abs() < 0.002, "{volume} for {want}");
    assert!(filled(&tape, frame, &|| true).is_err());
}

#[test]
fn densities_without_material_make_no_body() {
    let frame = Frame::around(DVec3::ZERO, DVec3::splat(8.0), 1.0, 0).unwrap();
    let thin = Dense::filled(frame, 0.3f32).unwrap();
    let all = vec![true; frame.len()];
    let mut g = Graph::new();
    let make = |g: &mut Graph, d: &Dense<f32>, space: &[bool]| {
        body(g, d, space, &[], &Around::default(), &BodySpec::default())
    };
    assert_eq!(make(&mut g, &thin, &all), Err(BodyError::Nothing));
    assert_eq!(make(&mut g, &thin, &all[1..]), Err(BodyError::Voxels));
}
