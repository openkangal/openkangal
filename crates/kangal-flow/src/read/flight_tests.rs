// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains that bounce, sink and are shaken, against what is known of them.

use super::*;
use crate::{blocks, Flow, Fluid, Mesh, Place, TurbulentFields};
use glam::DVec3;

/// A room of 1 m with walls all around and nothing moving in it.
fn room(n: usize) -> (Mesh, Flow) {
    let mut mesh = blocks([n; 3], [false; 3], |p| p);
    for b in &mut mesh.bounds {
        if let Place::Side(s) = b.place {
            b.place = Place::Wall(s.into());
        }
    }
    let flow = Flow {
        velocity: vec![DVec3::ZERO; mesh.cells()],
        ..Flow::default()
    };
    (mesh, flow)
}

/// Next to nothing.
fn thin() -> Fluid {
    Fluid {
        density: 1e-9,
        viscosity: 1e-12,
        ..Fluid::WATER
    }
}

fn ball(gravity: f64) -> Particle {
    Particle {
        diameter: 1e-3,
        density: 2650.0,
        gravity: DVec3::NEG_Z * gravity,
    }
}

/// Falls half a metre, comes back to the square of the part of its speed it
/// keeps, and at last lies on the floor.
#[test]
fn the_height_after_a_bounce() {
    let (mesh, flow) = room(20);
    let tracks = Tracks::new(&mesh, &flow);
    let flight = Flight {
        fluid: thin(),
        eddies: None,
        strike: &|_| Strike::Bounces {
            square: 0.7,
            along: 1.0,
        },
        seed: 0,
    };
    let start = DVec3::new(0.52, 0.52, 0.5);
    let t = tracks.flight(start, Some(DVec3::ZERO), &ball(9.81), &flight, 0);
    let low = (t.points.iter()).position(|p| p.z < 1e-4).unwrap();
    let hit = (2.0 * 0.5 / 9.81f64).sqrt();
    assert!((t.time[low] / hit - 1.0).abs() < 0.01, "{}", t.time[low]);
    let high = t.points[low..].iter().map(|p| p.z).fold(0.0, f64::max);
    assert!((high / (0.5 * 0.49) - 1.0).abs() < 0.03, "{high}");
    assert!(t.bounces > 3 && matches!(t.end, TrackEnd::At(Place::Wall(_))));

    let sticks = Flight {
        strike: &|_| Strike::Sticks,
        ..flight
    };
    let t = tracks.flight(start, Some(DVec3::ZERO), &ball(9.81), &sticks, 0);
    assert!(t.bounces == 0 && matches!(t.end, TrackEnd::At(Place::Wall(_))));
}

/// A grain of 0.2 mm sinks in water as the drag of a ball says, slower than
/// Stokes.
#[test]
fn a_grain_sinks_at_its_speed() {
    let (mesh, flow) = room(10);
    let tracks = Tracks::new(&mesh, &flow);
    let flight = Flight {
        fluid: Fluid::WATER,
        eddies: None,
        strike: &|_| Strike::Sticks,
        seed: 0,
    };
    let grain = Particle {
        diameter: 2e-4,
        ..ball(9.81)
    };
    let start = DVec3::new(0.5, 0.5, 0.9);
    let t = tracks.flight(start, None, &grain, &flight, 0);
    let (rho, mu) = (Fluid::WATER.density, Fluid::WATER.viscosity);
    let stokes = (2650.0 - rho) * 9.81 * 4e-8 / (18.0 * mu);
    // u (1 + 0.15 Re^0.687) = stokes.
    let mut u = stokes;
    for _ in 0..200 {
        u = 0.5 * (u + stokes / (1.0 + 0.15 * (rho * u * 2e-4 / mu).powf(0.687)));
    }
    let speed = t.speed.last().unwrap();
    assert!((speed / u - 1.0).abs() < 0.01, "{speed} {u}");
    assert!(u < 0.8 * stokes);
}

/// In a room whose eddies are stronger in the middle, what floats and starts
/// evenly spread is found evenly spread, and the same in every run.
#[test]
fn what_floats_stays_evenly_spread() {
    let (mesh, mut flow) = room(12);
    let k = |z: f64| {
        let size = 0.3 + 0.7 * (std::f64::consts::PI * z).sin();
        1.5 * size * size
    };
    flow.turbulence = Some(TurbulentFields {
        k: mesh.centre.iter().map(|c| k(c.z)).collect(),
        omega: vec![0.15 / 0.09 / 0.1; mesh.cells()],
        viscosity: vec![0.0; mesh.cells()],
        ..TurbulentFields::default()
    });
    let eddies = Eddies::new(&mesh, &flow).unwrap();
    let mut tracks = Tracks::new(&mesh, &flow);
    tracks.steps = 60;
    let flight = Flight {
        fluid: Fluid::WATER,
        eddies: Some(&eddies),
        strike: &|_| Strike::Bounces {
            square: 1.0,
            along: 1.0,
        },
        seed: 11,
    };
    let speck = Particle {
        diameter: 1e-6,
        density: Fluid::WATER.density,
        gravity: DVec3::ZERO,
    };
    const GRAINS: u64 = 3000;
    let ends = |g: u64| {
        let along = (g as f64 + 0.5) / GRAINS as f64;
        let start = DVec3::new(0.5, 0.5, along);
        tracks.flight(start, None, &speck, &flight, g)
    };
    let mut calm = 0;
    for g in 0..GRAINS {
        let t = ends(g);
        let last = t.points.last().unwrap();
        assert!(last.min_element() > -1e-3 && last.max_element() < 1.001);
        calm += usize::from(last.z < 0.25 || last.z > 0.75);
    }
    let share = calm as f64 / GRAINS as f64;
    assert!((share - 0.5).abs() < 0.04, "{share}");
    assert_eq!(ends(17), ends(17));
    assert!(Eddies::new(&mesh, &Flow::default()).is_none());
}
