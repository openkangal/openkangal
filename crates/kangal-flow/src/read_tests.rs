// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::{blocks, Flow, Fluid, Mesh, Place, Turbulence, WallValue};
use glam::DVec3;

/// A room with a flow that turns about the z axis as a solid body.
fn turning(n: usize) -> (Mesh, Flow) {
    let mesh = blocks([n, n, 2], [false; 3], |p| {
        DVec3::new(2.0 * p.x - 1.0, 2.0 * p.y - 1.0, 0.1 * p.z)
    });
    let flow = Flow {
        velocity: mesh.centre.iter().map(|c| DVec3::Z.cross(*c)).collect(),
        ..Flow::default()
    };
    (mesh, flow)
}

#[test]
fn a_line_in_a_turning_flow_comes_back() {
    let (mesh, flow) = turning(40);
    let mut tracks = Tracks::new(&mesh, &flow);
    tracks.steps = 420;
    let line = tracks.line(DVec3::new(0.5, 0.0, 0.05), false);
    assert_eq!(line.end, TrackEnd::Lingers);
    let once = (line.time.iter()).position(|t| *t >= std::f64::consts::TAU);
    let back = line.points[once.unwrap()];
    assert!((back - line.points[0]).length() < 0.04, "{back}");
    let out = tracks.line(DVec3::new(3.0, 0.0, 0.05), false);
    assert_eq!(out.end, TrackEnd::Outside);
}

/// A heavy ball is thrown out of the turn, and in still water it sinks with
/// the speed of Stokes.
#[test]
fn particles_have_weight() {
    let (mesh, flow) = turning(40);
    let tracks = Tracks::new(&mesh, &flow);
    let ball = Particle {
        diameter: 1e-3,
        density: 8000.0,
        gravity: DVec3::ZERO,
    };
    let track = tracks.particle(DVec3::new(0.3, 0.0, 0.05), &ball, &Fluid::WATER);
    assert!(matches!(track.end, TrackEnd::At(Place::Side(_))));

    let still = Flow {
        velocity: vec![DVec3::Y * -1e-9; mesh.cells()],
        ..Flow::default()
    };
    let grain = Particle {
        diameter: 2e-5,
        density: 2650.0,
        gravity: DVec3::Y * -9.81,
    };
    let track = Tracks::new(&mesh, &still).particle(DVec3::Z * 0.05, &grain, &Fluid::WATER);
    let sinks = 1651.8 * 9.81 * 4e-10 / (18.0 * 1.002e-3);
    assert_eq!(track.end, TrackEnd::At(Place::Side(2)));
    let speed = track.speed.last().unwrap();
    assert!((speed / sinks - 1.0).abs() < 0.01, "{speed} {sinks}");
}

#[test]
fn a_force_has_its_moment() {
    let wall = |x: f64| WallValue {
        place: Place::Wall(1),
        cell: 0,
        centre: DVec3::X * x,
        // The part is below, so the fluid ends downwards.
        area: DVec3::Z * -0.5,
        pressure: 100.0,
        shear: DVec3::X * 2.0,
        temperature: 50.0,
        fluid_temperature: 20.0,
        heat: 300.0,
        film: 10.0,
        shine: 0.0,
        y_plus: 1.0,
    };
    let flow = Flow {
        walls: vec![wall(1.0), wall(2.0)],
        ..Flow::default()
    };
    let force = flow.force(|_| true, DVec3::ZERO);
    assert!((force.total() - DVec3::new(2.0, 0.0, -100.0)).length() < 1e-12);
    assert!((force.moment - DVec3::Y * 150.0).length() < 1e-12);
    assert!((flow.wall_heat(|_| true) - 300.0).abs() < 1e-12);
}

#[test]
fn a_limit_is_told_from_three_sizes() {
    let of = |h: f64| 3.0 + 0.5 * h * h;
    let e = extrapolate(&[of(0.1), of(0.2), of(0.4)], 2.0).unwrap();
    assert!((e.value - 3.0).abs() < 1e-12 && (e.order - 2.0).abs() < 1e-9);
    assert!((e.error - 1.25 * 0.005).abs() < 1e-12);
    assert!(extrapolate(&[1.0, 2.0, 1.5], 2.0).is_none());
    let e = extrapolate(&[0.812, 0.820, 0.850], 2.0).unwrap();
    assert!((e.order - 1.9069).abs() < 1e-4 && (e.value - 0.80909).abs() < 1e-5);
    assert!((e.error / 0.812 - 0.00448).abs() < 1e-5, "{}", e.error);
    // Hardly falling, and falling faster than any scheme does.
    let slow = extrapolate(&[1.0, 1.1, 1.21], 2.0).unwrap();
    assert!((slow.error - 1.25 * 0.11).abs() < 1e-9 && slow.value > 0.88);
    let fast = extrapolate(&[1.0, 1.01, 1.5], 2.0).unwrap();
    assert!((fast.error - 1.25 * 0.49).abs() < 1e-9);
}

#[test]
fn an_unfinished_flow_is_not_called_good() {
    let flow = Flow {
        mass_error: 0.05,
        ..Flow::default()
    };
    let q = flow.quality(&[], Turbulence::Laminar);
    assert_eq!(q.verdict, Verdict::Doubtful);
    assert!(q.findings.contains(&Finding::MassLost(0.05)));
}

#[test]
fn a_reader_means_the_cells_around_a_place() {
    let mesh = blocks([4; 3], [false; 3], |p| 4.0 * p);
    let reader = Reader::new(&mesh);
    let (middle, size) = reader.cell(DVec3::new(0.4, 1.6, 2.7)).unwrap();
    assert!(middle.distance(DVec3::new(0.5, 1.5, 2.5)) < 1e-12);
    assert!((size - 1.0).abs() < 1e-12);
    // On a middle the value of that cell alone, halfway between all alike the same.
    let x: Vec<f64> = mesh.centre.iter().map(|c| c.x).collect();
    assert!((reader.around(middle).number(&x) - 0.5).abs() < 1e-12);
    let even = vec![DVec3::Y; mesh.fluid];
    let there = reader.around(DVec3::new(2.0, 2.1, 1.3)).vector(&even);
    assert!(there.distance(DVec3::Y) < 1e-12);
}
