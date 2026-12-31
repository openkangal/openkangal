// SPDX-License-Identifier: AGPL-3.0-or-later
//! The peaks of a response curve and how wide they are.

use crate::Complex;

/// A resonance as it shows in a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    /// Hz.
    pub frequency: f64,
    pub amplitude: f64,
    /// Radians, against the load.
    pub phase: f64,
    /// Between the places on both sides where the amplitude has fallen to
    /// `1 / sqrt(2)`, Hz; `None` when it does not fall so far before the next
    /// peak or the end. Over twice the frequency it is the damping ratio.
    pub width: Option<f64>,
}

/// The peaks inside the range, the highest first.
pub fn peaks(frequencies: &[f64], curve: &[Complex]) -> Vec<Peak> {
    let height: Vec<f64> = curve.iter().map(|c| c.amplitude()).collect();
    let is_peak = |i: &usize| height[*i] > height[i - 1] && height[*i] >= height[i + 1];
    let last = height.len().saturating_sub(1);
    let mut out: Vec<Peak> = (1..last)
        .filter(is_peak)
        .map(|i| {
            let left = fallen(frequencies, &height, i, (0..i).rev());
            let right = fallen(frequencies, &height, i, i + 1..height.len());
            Peak {
                frequency: frequencies[i],
                amplitude: height[i],
                phase: curve[i].phase(),
                width: left.zip(right).map(|(l, r)| r - l),
            }
        })
        .collect();
    out.sort_by(|a, b| b.amplitude.total_cmp(&a.amplitude));
    out
}

/// Where the curve has fallen to the half power of the peak `top`, on the way
/// through `path`.
fn fallen(
    frequencies: &[f64],
    height: &[f64],
    top: usize,
    path: impl Iterator<Item = usize>,
) -> Option<f64> {
    let limit = height[top] * std::f64::consts::FRAC_1_SQRT_2;
    let mut before = top;
    for i in path {
        if height[i] > height[top] {
            return None;
        }
        if height[i] <= limit {
            let part = (height[before] - limit) / (height[before] - height[i]);
            return Some(frequencies[before] + part * (frequencies[i] - frequencies[before]));
        }
        before = i;
    }
    None
}
