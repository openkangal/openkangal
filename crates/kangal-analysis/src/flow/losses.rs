// SPDX-License-Identifier: AGPL-3.0-or-later
//! What beds of grains, plates with holes and honeycombs take of the pressure
//! (docs/design/flow-case.md, "Zones").

use glam::{DMat3, DVec3};

/// A bed of grains of the size `grain`, m, of which `open` is empty, takes
/// `mu a v + rho / 2 b v²` on each metre: `[a, b]` (S. Ergun, 1952). `v` is the
/// speed as if it were empty.
pub fn bed(grain: f64, open: f64) -> [f64; 2] {
    let full = 1.0 - open;
    [
        150.0 * full * full / (grain * grain * open.powi(3)),
        3.5 * full / (grain * open.powi(3)),
    ]
}

/// How many times the dynamic pressure before it a thin plate with sharp holes
/// takes, of which `open` is open: the flow narrows and widens again.
pub fn plate(open: f64) -> f64 {
    let full = 1.0 - open;
    (((0.5 * full).sqrt() + full) / open).powi(2)
}

/// A loss that is `across` times as large square to `along`.
pub(super) fn guided(own: f64, along: DVec3, across: f64) -> DMat3 {
    let n = along.normalize_or_zero();
    let way = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
    way * own + (DMat3::IDENTITY - way) * (own * across)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bed_and_a_plate_by_hand() {
        let [a, b] = bed(0.003, 0.4);
        assert!(
            (a - 9.375e7).abs() < 1.0 && (b - 10_937.5).abs() < 1e-6,
            "{a} {b}"
        );
        let loss = 0.1 * (1.8e-5 * a * 0.5 + 0.6 * b * 0.25);
        assert!((loss - 248.4375).abs() < 1e-6, "{loss}");
        for (open, times) in [(0.1, 246.75), (0.3, 18.54), (0.5, 4.0), (0.8, 0.416)] {
            assert!((plate(open) / times - 1.0).abs() < 2e-3, "{}", plate(open));
        }
    }

    #[test]
    fn a_honeycomb_holds_across() {
        let own = guided(2.0, DVec3::new(0.0, 3.0, 4.0), 100.0);
        let along = DVec3::new(0.0, 0.6, 0.8);
        assert!((own * along - along * 2.0).length() < 1e-12);
        let across = DVec3::new(0.0, -0.8, 0.6);
        assert!((own * across - across * 200.0).length() < 1e-9);
    }
}
