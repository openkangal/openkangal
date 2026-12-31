// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat cells along walls: closed, as high as asked for, and right in what a flow makes of
//! them.

use super::{LayeredFace, Why};
use crate::walls::{Block, Bore, Joined, Rod};
use crate::{
    build, solve, Case, Condition, Fineness, Fluid, Layers, Options, Place, Region, Room,
    Turbulence, Wall, Walls, Watch,
};
use glam::DVec3;
use std::f64::consts::PI;

fn layers(first: f64, growth: f64, count: u32) -> Option<Layers> {
    Some(Layers {
        first,
        growth,
        count,
        faces: None,
    })
}

fn made(walls: &dyn Walls, room: &Room, fine: &Fineness) -> Region {
    let r = build(walls, room, fine, &|| false).unwrap();
    assert!(r.mesh.is_sound());
    assert!(r.mesh.worst_gap() < 1e-9, "{}", r.mesh.worst_gap());
    let told = r.layers.as_ref().unwrap();
    assert!(!told.given_up);
    assert_eq!(told.cells, r.mesh.flat.across.len());
    r
}

fn block(low: [f64; 3], high: [f64; 3], face: u32) -> Box<dyn Walls> {
    Box::new(Block {
        low: low.into(),
        high: high.into(),
        face,
    })
}

fn volume_of(r: &Region, cells: impl Iterator<Item = usize>) -> f64 {
    cells.map(|c| r.mesh.volume[c]).sum()
}

fn on(r: &Region, face: u32) -> &LayeredFace {
    let all = &r.layers.as_ref().unwrap().faces;
    all.iter().find(|f| f.face == face).unwrap()
}

/// A round rod across a box: the layers around it have the area of the ring, to second order.
/// By the same construction in two dimensions, in a program apart from this one, it misses by
/// 7.8e-3, 2.0e-3 and 5.3e-4 for 20, 40 and 80 cells across.
#[test]
fn layers_around_a_rod_fill_a_ring() {
    let (radius, high) = (0.3, 0.05);
    let rod = Rod {
        through: DVec3::new(0.5, 0.5, 0.0),
        along: DVec3::Z,
        radius,
        face: 7,
    };
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(1.0, 1.0, 0.1),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let growth: f64 = 1.3;
    let first = high * (growth - 1.0) / (growth.powi(6) - 1.0);
    let off = |across: f64| {
        let fine = Fineness {
            size: DVec3::new(1.0 / across, 1.0 / across, 0.1),
            keep: [false, false, true],
            layers: layers(first, growth, 6),
            ..Fineness::even(1.0)
        };
        let r = made(&rod, &room, &fine);
        let ring = PI * ((radius + high).powi(2) - radius * radius) * 0.1;
        let flat = volume_of(&r, r.mesh.flat.first..r.mesh.fluid);
        let all = volume_of(&r, 0..r.mesh.fluid);
        let whole = (1.0 - PI * radius * radius) * 0.1;
        println!("{across}: {} {}", flat / ring - 1.0, all / whole - 1.0);
        assert!((all / whole - 1.0).abs() < 0.01);
        assert!(on(&r, 7).full > 0.99, "{:?}", on(&r, 7));
        // The way across them leads out of the rod.
        for (c, across) in r.mesh.flat.across.iter().enumerate() {
            let out = r.mesh.centre[r.mesh.flat.first + c] - rod.through;
            assert!(across.dot(out) > 0.9 * across.length() * out.truncate().length());
        }
        (flat / ring - 1.0).abs()
    };
    let (coarse, fine) = (off(20.0), off(40.0));
    assert!(coarse < 1.5e-2 && fine < 4e-3, "{coarse} {fine}");
}

/// Over a flat floor that ends at the sides of the box every layer has its height, also where
/// large cubes stand beside small ones and where the upper side runs along the cubes.
#[test]
fn layers_over_a_floor_are_as_high_as_asked_for() {
    let floor = block([-9.0, -9.0, -9.0], [9.0, 0.0, 9.0], 10);
    let room = Room::Box {
        low: DVec3::new(0.0, -0.4, 0.0),
        high: DVec3::new(1.6, 1.2, 0.8),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    for (first, growth, count) in [(0.01, 1.2, 8), (0.05, 1.0, 4), (1e-5, 1.3, 30)] {
        let fine = Fineness {
            layers: layers(first, growth, count),
            finer: vec![(DVec3::ZERO, DVec3::new(0.7, 0.3, 0.3), 1)],
            ..Fineness::even(0.2)
        };
        let r = made(&*floor, &room, &fine);
        let own = on(&r, 13);
        assert!(
            (own.full - 1.0).abs() < 1e-9 && own.why.is_empty(),
            "{own:?}"
        );
        let all = volume_of(&r, 0..r.mesh.fluid);
        assert!((all / (1.6 * 1.2 * 0.8) - 1.0).abs() < 1e-9, "{all}");
        let flat = &r.mesh.flat;
        assert!(!flat.columns.is_empty());
        for c in &flat.columns {
            assert_eq!(c[1] - c[0], count);
            for (k, cell) in (c[0] as usize..c[1] as usize).enumerate() {
                let across = flat.across[cell - flat.first];
                let high = first * growth.powi(k as i32);
                let off = (across - DVec3::Y * high).length();
                assert!(off < 2e-3 * high.max(0.2 * first), "{k}: {across} {high}");
            }
        }
        // The sides of the box end the columns too.
        let side = (r.mesh.bounds.iter()).filter(|b| b.place == Place::Side(0));
        let side: f64 = side.map(|b| -b.area.x).sum();
        assert!((side / (1.2 * 0.8) - 1.0).abs() < 1e-9, "{side}");
    }
}

/// In a corner the layers run out, and where the next face has none too; what is told says so.
#[test]
fn layers_run_out_in_a_corner() {
    let walls = Joined(vec![
        block([-9.0, -9.0, -9.0], [9.0, 0.0, 9.0], 10),
        block([-9.0, -9.0, -9.0], [0.0, 9.0, 9.0], 20),
    ]);
    let room = Room::Box {
        low: DVec3::new(-0.23, -0.27, 0.0),
        high: DVec3::new(1.0, 1.0, 0.5),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        layers: layers(0.01, 1.2, 8),
        ..Fineness::even(0.09)
    };
    let r = made(&walls, &room, &fine);
    for face in [13, 21] {
        let own = on(&r, face);
        assert_eq!(own.why.first().map(|w| w.0), Some(Why::Room), "{own:?}");
        assert!(own.full > 0.3 && own.full < 0.8, "{own:?}");
    }
    let only = Fineness {
        layers: fine.layers.clone().map(|l| Layers {
            faces: Some([13].into_iter().collect()),
            ..l
        }),
        ..fine
    };
    let r = made(&walls, &room, &only);
    assert!(r
        .layers
        .as_ref()
        .unwrap()
        .faces
        .iter()
        .all(|f| f.face == 13));
    let own = on(&r, 13);
    let beside = |w: &(Why, f64)| matches!(w.0, Why::Room | Why::Beside);
    assert!(own.why.iter().all(beside) && own.full > 0.3, "{own:?}");
}

/// A bore that repeats along its axis: both ends have the same cells.
#[test]
fn layers_in_a_bore_that_repeats() {
    let bore = Bore(Rod {
        through: DVec3::new(0.01, 0.02, 0.0),
        along: DVec3::X,
        radius: 0.5,
        face: 3,
    });
    let room = Room::Box {
        low: DVec3::new(0.0, -0.6, -0.6),
        high: DVec3::new(0.2, 0.6, 0.6),
        openings: Vec::new(),
        repeats: [true, false, false],
    };
    let fine = Fineness {
        layers: layers(1e-3, 1.25, 14),
        ..Fineness::even(0.1)
    };
    let r = made(&bore, &room, &fine);
    assert!(on(&r, 3).full > 0.99);
    assert!(r.mesh.bounds.iter().all(|b| b.place == Place::Wall(3)));
    let all = volume_of(&r, 0..r.mesh.fluid);
    assert!((all / (0.05 * PI) - 1.0).abs() < 0.03, "{all}");
}

/// Two plates one apart, the flow between them driven by a force of one.
fn between_plates(viscosity: f64, turbulence: Turbulence, own: Layers) -> f64 {
    let walls = Joined(vec![
        block([-9.0, -9.0, -9.0], [9.0, 0.0, 9.0], 10),
        block([-9.0, 1.0, -9.0], [9.0, 9.0, 9.0], 20),
    ]);
    let room = Room::Box {
        low: DVec3::new(0.0, -0.2, 0.0),
        high: DVec3::new(0.2, 1.2, 0.2),
        openings: Vec::new(),
        repeats: [true, false, true],
    };
    let fine = Fineness {
        layers: Some(own),
        ..Fineness::even(0.05)
    };
    let r = made(&walls, &room, &fine);
    let wall = || Condition::Wall(Wall::default());
    let fluid = Fluid {
        density: 1.0,
        viscosity,
        conductivity: 1.0,
        heat_capacity: 1.0,
        expansion: 0.0,
    };
    let mut case = Case::new(fluid)
        .with(Place::Wall(13), wall())
        .with(Place::Wall(22), wall());
    case.drive = DVec3::X;
    case.turbulence = turbulence;
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let options = Options {
        rounds: 6000,
        ..Options::default()
    };
    let flow = solve(&r.mesh, &case, &options, &mut watch).unwrap();
    println!("{} rounds", flow.rounds.len());
    assert!(flow.converged);
    let passes = flow.velocity.iter().zip(&r.mesh.volume);
    passes.map(|(u, v)| u.x * v).sum::<f64>() / (0.2 * 0.2)
}

/// Laminar: a twelfth of force times width squared over the viscosity.
#[test]
fn a_laminar_flow_between_plates_with_layers() {
    let own = layers(2e-3, 1.3, 13).unwrap();
    let mean = between_plates(1.0, Turbulence::Laminar, own);
    assert!((12.0 * mean - 1.0).abs() < 0.01, "{}", 12.0 * mean);
}

/// Turbulent, at a friction Reynolds number of 508 of half the width: 17.98 friction
/// velocities (`turbulence_tests.rs` says from where), with the first cell in the film. The
/// law of the wall is not at work there, so the equations have to give it.
#[test]
#[ignore = "known fault: friction of a turbulent layer on a flat plate is 2 to 3 % off"]
fn a_turbulent_flow_between_plates_with_layers_in_the_film() {
    let star = 0.5f64.sqrt();
    let viscosity = 0.5 * star / 508.0;
    // The middle of the first cell at 1 in wall units.
    let first = 2.0 * viscosity / star;
    let own = Layers::up_to(first, 0.125, 1.2).unwrap();
    let mean = between_plates(viscosity, Turbulence::Sst, own) / star;
    let friction = (17.98 / mean).powi(2);
    assert!((friction - 1.0).abs() < 0.03, "{friction}");
}

#[test]
fn what_cannot_have_layers_is_refused() {
    let floor = block([-9.0, -9.0, -9.0], [9.0, 0.0, 9.0], 10);
    let room = Room::Box {
        low: DVec3::new(0.0, -0.4, 0.0),
        high: DVec3::new(1.6, 1.2, 0.8),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let refused = |fine: Fineness| build(&*floor, &room, &fine, &|| false).is_err();
    assert!(refused(Fineness {
        layers: layers(0.01, 1.2, 4),
        solid: true,
        ..Fineness::even(0.2)
    }));
    assert!(refused(Fineness {
        layers: layers(-0.01, 1.2, 4),
        ..Fineness::even(0.2)
    }));
    assert!(refused(Fineness {
        layers: layers(0.01, 1.2, 4),
        allowed: 260,
        ..Fineness::even(0.2)
    }));
}
