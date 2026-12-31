// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets of one thickness everywhere, measured along the normal of their
//! middle surface, for the comparison with published cells.

use glam::DVec3;
use std::f64::consts::TAU;

/// The value of a periodic function at a place in a cell of side 1, and its
/// slope there.
pub type Sheet = fn(DVec3) -> (f64, DVec3);

pub fn gyroid(p: DVec3) -> (f64, DVec3) {
    let (s, c) = ((p * TAU).map(f64::sin), (p * TAU).map(f64::cos));
    let value = s.x * c.y + s.y * c.z + s.z * c.x;
    let slope = DVec3::new(
        c.x * c.y - s.z * s.x,
        c.y * c.z - s.x * s.y,
        c.z * c.x - s.y * s.z,
    );
    (value, slope * TAU)
}

pub fn schwarz_p(p: DVec3) -> (f64, DVec3) {
    let (s, c) = ((p * TAU).map(f64::sin), (p * TAU).map(f64::cos));
    (c.x + c.y + c.z, s * -TAU)
}

/// The distance to the surface where the function is zero, for places nearer
/// to it than it is bent: step to it along the slope, then along it to the
/// foot of the normal.
fn distance(sheet: Sheet, p: DVec3) -> f64 {
    let onto = |q: DVec3| {
        let (value, slope) = sheet(q);
        q - slope * (value / (slope.length_squared() + 1e-12))
    };
    let mut q = p;
    for _ in 0..4 {
        q = onto(q);
        let slope = sheet(q).1;
        let off = p - q;
        q += off - slope * (off.dot(slope) / (slope.length_squared() + 1e-12));
    }
    onto(q).distance(p)
}

/// How much of each voxel of a cell of side 1 lies in a wall of this
/// thickness, by 4³ samples; x runs fastest.
pub fn shares(sheet: Sheet, thickness: f64, voxels: usize) -> Vec<f32> {
    const SAMPLES: usize = 4;
    let fine = (voxels * SAMPLES) as f64;
    let mut out = Vec::with_capacity(voxels.pow(3));
    for e in 0..voxels.pow(3) {
        let at = [e % voxels, e / voxels % voxels, e / voxels.pow(2)];
        let inside = (0..SAMPLES.pow(3)).filter(|s| {
            let own = [s % SAMPLES, s / SAMPLES % SAMPLES, s / SAMPLES.pow(2)];
            let place = |k: usize| ((at[k] * SAMPLES + own[k]) as f64 + 0.5) / fine;
            let p = DVec3::new(place(0), place(1), place(2));
            distance(sheet, p) <= 0.5 * thickness
        });
        out.push(inside.count() as f32 / SAMPLES.pow(3) as f32);
    }
    out
}
