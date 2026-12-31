// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is taken out of a part for a thread inside it: its inner diameter,
//! countersunk at the mouth to a little more than the outer one.

use crate::family::Refusal;
use crate::shape::{Body, Outline};
use crate::thread::ThreadSize;

/// Radius of the bore, radius of the mouth.
pub fn radii(size: &ThreadSize) -> [f64; 2] {
    [0.5 * size.minor_internal(), 0.52 * size.diameter]
}

/// A thread from z = 0 through to z = `h`, open at both ends.
pub fn through(piece: u32, size: &ThreadSize, h: f64) -> Result<Body, Refusal> {
    let [bore, wide] = radii(size);
    let c = wide - bore;
    let hole = Outline::polygon(&[
        [0.0, -1.0],
        [wide, -1.0],
        [wide, 0.0],
        [bore, c],
        [bore, h - c],
        [wide, h],
        [wide, h + 1.0],
        [0.0, h + 1.0],
    ]);
    Body::turned(piece, hole)
}

/// How deep the hole for `depth` of thread is, with the run of the tap and
/// the tip of the drill.
pub fn drilled(size: &ThreadSize, depth: f64) -> f64 {
    let [bore, _] = radii(size);
    depth + size.pitch + bore * TIP
}

/// Height of a drill's tip for its radius: 118 degrees.
const TIP: f64 = 0.600_860_619;

/// `depth` of thread from the face z = `mouth` inwards: up, or down where
/// `down`.
pub fn blind(
    piece: u32,
    size: &ThreadSize,
    mouth: f64,
    down: bool,
    depth: f64,
) -> Result<Body, Refusal> {
    let [bore, wide] = radii(size);
    let z = |inwards: f64| {
        if down {
            mouth - inwards
        } else {
            mouth + inwards
        }
    };
    let hole = Outline::polygon(&[
        [0.0, z(-1.0)],
        [wide, z(-1.0)],
        [wide, z(0.0)],
        [bore, z(wide - bore)],
        [bore, z(depth + size.pitch)],
        [0.0, z(drilled(size, depth))],
    ]);
    Body::turned(piece, hole)
}
