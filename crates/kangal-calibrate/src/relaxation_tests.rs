// SPDX-License-Identifier: AGPL-3.0-or-later
//! Series out of curves made with a known one.

use crate::relaxation::fit;

fn made(value: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    (0..=40)
        .map(|k| {
            let t = 0.1 * 10f64.powf(f64::from(k) / 10.0);
            [t, value(t)]
        })
        .collect()
}

#[test]
fn a_series_follows_a_law_of_its_kind_and_a_power_law() {
    let own = |t: f64| 2.0 * (0.4 + 0.35 * (-t / 1.0f64).exp() + 0.25 * (-t / 100.0).exp());
    let found = fit(&made(own), "held").unwrap();
    println!("{:?} off {:e}", found.law, found.mean_off);
    assert!(found.mean_off < 0.01, "{}", found.mean_off);
    assert!((found.law.at_once / 2.0 - 1.0).abs() < 0.05);
    let whole: f64 = found.law.branches.iter().map(|b| b[0]).sum();
    assert!(whole < 1.0 && (whole - 0.6).abs() < 0.05, "{whole}");
    // Plastics fall as a power of the time over many decades.
    let found = fit(&made(|t| 3.0 * t.powf(-0.05)), "power").unwrap();
    assert!(found.most_off < 0.02, "{}", found.most_off);
    assert!(found.law.branches.iter().all(|b| b[0] > 0.0));
}

#[test]
fn what_is_no_relaxation_is_refused() {
    assert!(fit(&made(|t| 1.0 + t), "rises").is_err());
    assert!(fit(&made(|_| -1.0), "below").is_err());
    assert!(fit(&[[1.0, 2.0], [1.1, 1.9]], "short").is_err());
}
