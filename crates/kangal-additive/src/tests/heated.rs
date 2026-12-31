// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strains along turned tracks, and those the heat of the build adds, on a
//! wide low slab: in its middle the plate lets nothing move, so the stress is
//! known by hand.

use super::never;
use crate::heat::{Heater, Heating};
use crate::{build_by, Built, ByTracks, Grid, Material, Pace, Plan, Shrinking, Tracks, Warming};
use glam::DVec3;
use kangal_voxel::Frame;

const E: f64 = 100_000.0;

fn slab() -> Grid {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [24, 24, 2],
    };
    Grid::of(frame, |_| 1.0)
}

fn built(grid: &Grid, poisson: f64, how: &mut dyn Shrinking) -> Built {
    let plan = Plan {
        material: Material {
            young: E,
            poisson,
            yields: None,
        },
        strain: [0.0; 3],
        keep: Vec::new(),
    };
    build_by(grid, &plan, how, &mut |_| {}, &never).unwrap()
}

fn near(got: f32, want: f64) {
    let got = f64::from(got);
    assert!((got / want - 1.0).abs() < 0.03, "{got} for {want}");
}

#[test]
fn tracks_pull_along_themselves() {
    let grid = slab();
    let tracks = Tracks {
        strain: [-0.013, -0.003],
        first: 30f64.to_radians(),
        turn: 0.0,
        layer: 0.1,
    };
    let mut how = ByTracks {
        of_layer: |k| tracks.of_cubes(k, 1.0),
        cubes: grid.layer(),
    };
    let own = built(&grid, 0.0, &mut how);
    let s = own.last.stress[grid.frame.index([12, 12, 0])];
    near(s[0], 0.0105 * E);
    near(s[1], 0.0055 * E);
    // The shear modulus is half of E without a side effect.
    near(s[5], 0.008_660_25 * 0.5 * E);
}

/// Each layer gets 100 K hotter than the room and keeps that: cooled at the
/// end it is pulled by its strain and by what it had grown.
#[test]
fn heat_left_in_the_part_adds_to_its_stress() {
    let grid = slab();
    let pace = Pace {
        layer: 0.1,
        rate: 100.0,
        pause: 0.0,
    };
    let h = Heating {
        conducts: &|_| 1e-9,
        holds: &|_| 0.004,
        power: 40.0,
        plate: 300.0,
        room: 300.0,
        film: 0.0,
        shines: 0.0,
    };
    let cold = |power: f64| {
        let h = Heating { power, ..h };
        let heater = Heater::new(&grid, &pace, &h).unwrap();
        let of_layer = |_: usize, at: f64| {
            assert!((at - 300.0 - power / 0.4).abs() < 0.1, "{at}");
            [-0.002, -0.002, 0.0, 0.0, 0.0, 0.0]
        };
        let grows = |t: f64| 1e-5 * (t - 300.0);
        let share = (vec![1.0; grid.part.len()], grid.layer());
        let mut how = Warming::new(heater, share, &of_layer, &grows, None, 300.0);
        let own = built(&grid, 0.3, &mut how);
        assert_eq!(how.done().layers.len(), 2);
        own.last.stress[grid.frame.index([12, 12, 0])]
    };
    near(cold(0.0)[0], E * 0.002 / 0.7);
    near(cold(40.0)[0], E * 0.003 / 0.7);
}
