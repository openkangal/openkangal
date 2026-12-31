// SPDX-License-Identifier: AGPL-3.0-or-later
//! Diameters a shop has a tool for: the steps of its drills, the tap drills
//! and the holes screws pass through.

use crate::shop::{Limit, Shop};
use kangal_standard::clearance::SCREWS;
use kangal_standard::thread::METRIC_COARSE;

/// Diameters closer than this are the same, mm.
const SAME: f64 = 1e-3;

/// The nearest diameter there is a tool for.
pub fn nearest(shop: &Shop, diameter: f64) -> f64 {
    let step = match diameter <= shop.get(Limit::DrillStepTo) {
        true => shop.get(Limit::DrillStep),
        false => shop.get(Limit::DrillStepLarge),
    };
    let stepped = ((diameter / step).round() * step).max(step);
    // 0.1 · 68 is not 6.8 to the last digit.
    let stepped = (stepped * 1e6).round() / 1e6;
    let taps = METRIC_COARSE.iter().map(|t| t.tap_drill());
    let passed = SCREWS.iter().flat_map(|s| s.clearance);
    taps.chain(passed).fold(stepped, |best, d| {
        match (d - diameter).abs() < (best - diameter).abs() - 1e-9 {
            true => d,
            false => best,
        }
    })
}

/// Is there a tool for it?
pub fn is_standard(shop: &Shop, diameter: f64) -> bool {
    (nearest(shop, diameter) - diameter).abs() < SAME
}
