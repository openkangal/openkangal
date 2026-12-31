// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel of flat blades for the tests of passages.

use glam::DVec3;
use kangal_geom::boolean::{unite, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use std::f64::consts::TAU;

pub const HUB: f64 = 10.0;
pub const TIP: f64 = 30.0;
#[allow(dead_code)] // Not every test takes this length.
pub const LONG: f64 = 60.0;
pub const BLADES: u32 = 12;

pub fn whole(r: Result<BooleanResult, impl std::fmt::Debug>) -> Solid {
    match r.unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    }
}

/// A hub with flat blades that stand along the axis, from `z` on.
pub fn paddles(z: f64, long: f64) -> Solid {
    let base = Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let mut wheel = make_cylinder(&base, HUB, long).unwrap();
    for k in 0..BLADES {
        let angle = TAU * f64::from(k) / f64::from(BLADES);
        let out = DVec3::new(angle.cos(), angle.sin(), 0.0);
        let side = DVec3::Z.cross(out);
        let from = DVec3::Z * z + out * 0.8 * HUB - side * 0.75;
        let frame = Frame::new(from, DVec3::Z, out).unwrap();
        let blade = make_box(&frame, TIP - 0.8 * HUB, 1.5, long).unwrap();
        wheel = whole(unite(&wheel, &blade));
    }
    wheel
}
