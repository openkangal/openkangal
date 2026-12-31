// SPDX-License-Identifier: AGPL-3.0-or-later
//! A peak followed at its place, with values whose end is known.

use super::*;

fn steps(of: impl Fn(f64) -> f64) -> [[f64; 2]; 3] {
    [1.0, 0.5, 0.25].map(|h| [h, of(h)])
}

/// The edge of a hole in a wide plate: three times the stress far away.
#[test]
fn a_peak_that_converges_has_a_value_with_a_band() {
    let hole = steps(|h| 300.0 - 40.0 * h * h);
    for endless in [false, true] {
        let Peak::Settled { value, band } = judge_peak(&hole, endless) else {
            panic!("{:?}", judge_peak(&hole, endless));
        };
        assert!((value - 300.0).abs() < 1e-6 && band > 0.0 && band < 10.0);
    }
}

/// The inner corner of 270 degrees: the stress goes with the distance to the
/// power of -0.4555 (Williams, 1952).
#[test]
fn a_sharp_corner_has_no_value() {
    let corner = steps(|h| 100.0 * h.powf(-0.4555));
    assert_eq!(judge_peak(&corner, true), Peak::Endless);
    // A logarithm grows by even steps, here by 2 percent only.
    let slow = steps(|h| 100.0 - 3.0 * h.ln());
    assert_eq!(judge_peak(&slow, true), Peak::Endless);
}

/// A coarse mesh around a hole rises evenly for three steps: without a
/// corner it is the mesh that is wrong, not the part.
#[test]
fn a_coarse_mesh_is_not_called_endless() {
    let coarse = [[8.0, 200.0], [4.0, 240.0], [2.0, 285.0]];
    assert_eq!(judge_peak(&coarse, false), Peak::Changing);
}

#[test]
fn too_little_to_tell_is_said() {
    assert_eq!(judge_peak(&[[1.0, 5.0], [0.5, 5.0]], true), Peak::Unknown);
    let alike = [[1.0, 5.0], [0.98, 5.0], [0.97, 5.0]];
    assert_eq!(judge_peak(&alike, true), Peak::Unknown);
    let broken = [[1.0, 5.0], [0.5, f64::NAN], [0.25, 5.0]];
    assert_eq!(judge_peak(&broken, true), Peak::Unknown);
    // Falls and is not yet still.
    let falls = steps(|h| 100.0 + 50.0 * h);
    assert_eq!(judge_peak(&falls, true), Peak::Changing);
}
