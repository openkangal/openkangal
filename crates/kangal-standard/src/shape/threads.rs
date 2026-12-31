// SPDX-License-Identifier: AGPL-3.0-or-later
//! The groove of a modelled thread, as the tool that cuts it.

use super::{swept_along, Body, Outline};
use crate::family::Refusal;
use crate::part::ThreadRun;

/// How far the floor of the groove in a shank lies below the root, in
/// pitches. The chamfer of a shank ends at the root: a floor there would run
/// along the rim of the end face, and what is swept along a helix lies some
/// 1e-6 to 1e-4 mm beside the true cylinder, once on this side of the rim
/// and once on the other. (A bore is countersunk past the floor of its
/// groove: `families/tapped.rs`.)
const BELOW_THE_ROOT: f64 = 0.02;

/// The groove, half a pitch wide at the pitch diameter with flanks of 60
/// degrees. It starts a turn outside the end the mate enters.
pub fn groove(piece: u32, run: &ThreadRun) -> Result<Body, Refusal> {
    let (size, pitch) = (run.size, run.size.pitch);
    let (middle, flank) = (0.5 * size.pitch_diameter(), 30f64.to_radians().tan());
    // A little beyond the surface that is cut, without reaching the turn
    // beside it.
    let beyond = 0.05 * pitch;
    let (floor, open, widens) = if run.internal {
        let bore = 0.5 * size.minor_internal();
        (0.5 * size.diameter, bore - beyond, -1.0)
    } else {
        let shank = 0.5 * size.diameter;
        let root = 0.5 * size.minor_external();
        (root - BELOW_THE_ROOT * pitch, shank + beyond, 1.0)
    };
    let half = |r: f64| 0.25 * pitch + widens * (r - middle) * flank;
    let way = (run.to - run.from).signum();
    let start = run.from - way * pitch;
    let past = if run.internal { 2.0 } else { 1.0 };
    let turns = run.length() / pitch + past;
    // Swept upwards whichever way it is counted: right-handed.
    let low = start.min(start + way * turns * pitch);
    let section = Outline::polygon(&[
        [floor, low - half(floor)],
        [open, low - half(open)],
        [open, low + half(open)],
        [floor, low + half(floor)],
    ]);
    swept_along(piece, section.region(), floor, turns, |t| low + pitch * t)
}
