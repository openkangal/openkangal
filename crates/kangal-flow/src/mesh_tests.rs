// SPDX-License-Identifier: AGPL-3.0-or-later
use super::blocks;
use crate::Place;
use glam::DVec3;
use std::f64::consts::TAU;

#[test]
fn a_bent_block_is_closed_and_has_its_volume() {
    // A ring from radius 1 to 2, 0.5 high.
    let ring = |p: DVec3| {
        let (r, a) = (1.0 + p.x, TAU * p.y);
        DVec3::new(r * a.cos(), r * a.sin(), 0.5 * p.z)
    };
    let m = blocks([10, 200, 2], [false, true, false], ring);
    assert!(m.is_sound());
    assert!(m.worst_gap() < 1e-13);
    let volume: f64 = m.volume.iter().sum();
    assert!((volume / (0.5 * TAU * 1.5) - 1.0).abs() < 2e-4, "{volume}");
    assert_eq!(m.places(), [0, 1, 4, 5].map(Place::Side));
    // Across the seam the ring closes by itself.
    for f in &m.faces {
        let gap = m.centre[f.to as usize] - m.centre[f.from as usize] - f.step();
        assert!(gap.length() < 1e-12);
    }
}
