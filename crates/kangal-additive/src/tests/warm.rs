// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat of a column that grows.

use super::never;
use crate::heat::{heat, Heating};
use crate::{Grid, Pace};
use glam::DVec3;
use kangal_voxel::Frame;

fn column(wide: impl Fn(f64) -> f64) -> Grid {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [7, 7, 12],
    };
    let middle = DVec3::new(3.5, 3.5, 0.0);
    Grid::of(frame, |p| {
        let d = (p - middle).abs();
        f32::from(u8::from(d.x.max(d.y) < wide(p.z)))
    })
}

const PACE: Pace = Pace {
    layer: 0.1,
    rate: 4.9,
    pause: 1.0,
};

/// So little heat is stored that each layer is as good as steady: the flow
/// over the way to the plate is the difference in temperature.
#[test]
fn a_column_that_stores_nothing_is_warmer_by_its_height() {
    let grid = column(|_| 9.0);
    let h = Heating {
        conducts: &|_| 0.02,
        holds: &|_| 1e-7,
        power: 40.0,
        plate: 400.0,
        room: 300.0,
        film: 0.0,
        shines: 0.0,
    };
    let warm = heat(&grid, &PACE, &h, &never).unwrap();
    // 49 mm³ in 10 s, ten pauses of 1 s.
    let flow = 40.0 * 10.0 / 20.0 / 49.0;
    for (k, t) in warm.layers.iter().enumerate() {
        let hand = 400.0 + flow * (k as f64 + 0.5) / 0.02;
        assert!((t - hand).abs() < 1e-3 * hand, "layer {k}: {t} for {hand}");
    }
}

/// All of the heat stays when none can leave.
#[test]
fn what_cannot_leave_is_stored() {
    let grid = column(|_| 9.0);
    let h = Heating {
        conducts: &|_| 1e-9,
        holds: &|_| 0.004,
        power: 2.0,
        plate: 300.0,
        room: 300.0,
        film: 0.0,
        shines: 0.0,
    };
    let warm = heat(&grid, &PACE, &h, &never).unwrap();
    let hand = 300.0 + 2.0 * 10.0 / (49.0 * 0.004);
    let t = warm.layers[5];
    assert!((t - hand).abs() < 1e-3 * hand, "{t} for {hand}");
}

/// Above a thin neck the part stays warmer.
#[test]
fn a_neck_keeps_the_heat_above_it() {
    let h = Heating {
        conducts: &|_| 0.02,
        holds: &|_| 0.004,
        power: 30.0,
        plate: 300.0,
        room: 300.0,
        film: 1e-5,
        shines: 0.0,
    };
    let neck = |z: f64| if (4.0..6.0).contains(&z) { 0.6 } else { 9.0 };
    let plain = heat(&column(|_| 9.0), &PACE, &h, &never).unwrap();
    let hot = heat(&column(neck), &PACE, &h, &never).unwrap();
    assert!(hot.layers[8] > 1.1 * plain.layers[8]);
    let most = hot.most.iter().copied().fold(0f32, f32::max);
    assert!(f64::from(most) >= hot.layers[8]);
}

/// In a vacuum the top of a column radiates off what comes up from the warm
/// plate: conduction to it and the fourth powers say how warm it is.
#[test]
fn a_column_in_a_vacuum_radiates() {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [1, 1, 1],
    };
    let h = Heating {
        conducts: &|_| 0.001,
        holds: &|_| 1e-7,
        power: 0.0,
        plate: 1300.0,
        room: 500.0,
        film: 0.0,
        shines: 0.7,
    };
    let warm = heat(&Grid::of(frame, |_| 1.0), &PACE, &h, &never).unwrap();
    let t = warm.layers[0];
    // Five free sides, half a cube of way.
    let off = 5.0 * 0.7 * 5.670_374e-14 * (t.powi(4) - 500f64.powi(4));
    let up = 2.0 * 0.001 * (1300.0 - t);
    assert!(
        t < 1290.0 && (off / up - 1.0).abs() < 0.01,
        "{t}: {off} for {up}"
    );
}
