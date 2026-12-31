// SPDX-License-Identifier: AGPL-3.0-or-later
//! The formulas a user would check a result with by hand, each with its
//! source, for a single place with known stresses (MPa, K, hours).

/// Safety against endless life of a cycle after Goodman's line:
/// `1 / n = a / limit + m / tensile`; a mean in compression counts as none.
/// Source: J. Goodman, Mechanics Applied to Engineering (1899).
pub fn goodman_safety(amplitude: f64, mean: f64, limit: f64, tensile: f64) -> f64 {
    1.0 / (amplitude / limit + mean.max(0.0) / tensile)
}

/// Cycles to failure of a reversed stress on a line of slope `k` through
/// `limit` at `knee` cycles: `knee (limit / a)^k`. Source: O. H. Basquin,
/// Proc. ASTM 10 (1910).
pub fn basquin_cycles(amplitude: f64, limit: f64, knee: f64, k: f64) -> f64 {
    knee * (limit / amplitude).powf(k)
}

/// Repeats until the damage sum of blocks is 1, each block with its cycles in
/// a repeat and its cycles to failure. Source: M. A. Miner, J. Appl. Mech. 12
/// (1945).
pub fn miner_repeats(blocks: &[(f64, f64)]) -> f64 {
    1.0 / blocks.iter().map(|(n, failure)| n / failure).sum::<f64>()
}

/// Hours to creep rupture from the parameter `P = T (C + lg t)` at the
/// stress. Source: F. R. Larson, J. Miller, Trans. ASME 74 (1952).
pub fn rupture_hours(parameter: f64, temperature: f64, constant: f64) -> f64 {
    10f64.powf(parameter / temperature - constant)
}

/// Repeats until the shares of the rupture time add up to 1, each stage with
/// its hours in a repeat and its hours to rupture. Source: E. L. Robinson,
/// Trans. ASME 74 (1952).
pub fn robinson_repeats(stages: &[(f64, f64)]) -> f64 {
    miner_repeats(stages)
}
