// SPDX-License-Identifier: AGPL-3.0-or-later
//! How near a place of the sheet is to necking, and where it wrinkles.
//!
//! Without a measured curve the limit follows from the hardening alone: with
//! `n` the true strain at which a pulled strip necks and `b` minor over major
//! strain, the major strain may reach `n / (1 + b)` for `b` up to 0 (Hill
//! 1952, a neck along the line that does not stretch) and
//! `2 n (1 + b + b²) / ((1 + b) (2 b² - b + 2))` above it (Swift 1952, the
//! largest force). Both hold for straight paths; both meet at `n` for `b = 0`,
//! so a measured limit at `b = 0` can stand in the place of `n`.

/// The largest major strain for a ratio of minor to major strain.
pub fn limit(n: f64, ratio: f64) -> f64 {
    let b = ratio.clamp(-0.9, 1.0);
    match b <= 0.0 {
        true => n / (1.0 + b),
        false => 2.0 * n * (1.0 + b + b * b) / ((1.0 + b) * (2.0 * b * b - b + 2.0)),
    }
}

/// How much of the limit is used: 1 necks.
pub fn used(n: f64, major: f64, minor: f64) -> f64 {
    match major > 0.0 && n > 0.0 {
        true => major / limit(n, minor / major),
        false => 0.0,
    }
}

/// `[minor, major]` of the limit, by rising minor strain.
pub fn curve(n: f64) -> Vec<[f64; 2]> {
    let ratios = (0..=30).map(|k| -0.6 + 1.6 * f64::from(k) / 30.0);
    ratios
        .map(|b| {
            let major = limit(n, b);
            [b * major, major]
        })
        .collect()
}

/// The minor strain below that of a strip that is only pulled: the sheet is
/// pressed there, and wrinkles unless a tool holds it. 0 elsewhere.
pub fn pressed(mean_r: f64, major: f64, minor: f64) -> f64 {
    let pulled = -mean_r / (1.0 + mean_r) * major.max(0.0);
    (pulled - minor).max(0.0)
}
