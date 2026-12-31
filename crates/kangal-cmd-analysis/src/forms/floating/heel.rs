// SPDX-License-Identifier: AGPL-3.0-or-later
//! The arm over the heel to both sides, and what is read from it.

use super::aboard::Aboard;
use crate::analysis::Settings;
use kangal_analysis::AnalysisError;
use kangal_float::{Arm, Heeling};

/// The two sides are alike when their arms are to this part of the largest.
const ALIKE: f64 = 1e-6;

/// The curve to one side; angles count from upright, rad, above 0.
pub(super) struct Side {
    pub arms: Vec<Arm>,
    /// The largest arm, mm, and the angle there.
    pub largest: [f64; 2],
    /// The angle past that from which it goes on turning over.
    pub gone: Option<f64>,
    /// Below the curve from upright to the angle asked for, mm rad; none when the curve ends
    /// before.
    pub area: Option<f64>,
    /// By place to keep dry: the angle at which it goes under.
    pub wet: Vec<Option<f64>>,
    /// The rounds found no place for the angles after the last one.
    pub ends_early: bool,
}

/// The heels asked for, rad.
fn heels(s: &Settings) -> Vec<f64> {
    let (most, step) = (s.get("most"), s.get("step"));
    let count = (most / step - 1e-9).ceil().max(1.0) as usize;
    (0..=count).map(|i| (step * i as f64).min(most)).collect()
}

/// The area below the arms up to `to`; `None` when they end before.
fn area(arms: &[Arm], to: f64, sign: f64) -> Option<f64> {
    let mut sum = 0.0;
    for w in arms.windows(2) {
        let [a, b] = [w[0], w[1]].map(|a| [a.heel.abs(), sign * a.arm]);
        if b[0] >= to - 1e-12 {
            let part = (to - a[0]) / (b[0] - a[0]);
            let there = a[1] + (b[1] - a[1]) * part;
            return Some(sum + 0.5 * (a[1] + there) * (to - a[0]));
        }
        sum += 0.5 * (a[1] + b[1]) * (b[0] - a[0]);
    }
    None
}

fn side(
    aboard: &Aboard,
    of: &Heeling,
    s: &Settings,
    sign: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Side, AnalysisError> {
    let mut arms: Vec<Arm> = Vec::new();
    let mut ends_early = false;
    for heel in heels(s) {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let trim = arms.last().map_or(0.0, |a| a.trim);
        match of.at(sign * heel, trim) {
            Ok(arm) => arms.push(arm),
            Err(e) if arms.is_empty() => return Err(super::told(e)),
            Err(_) => {
                ends_early = true;
                break;
            }
        }
    }
    let back = |a: &Arm| sign * a.arm;
    let most = (0..arms.len()).max_by(|a, b| back(&arms[*a]).total_cmp(&back(&arms[*b])));
    let most = most.unwrap_or(0);
    // Between two arms, by the angle.
    let turns = |i: usize, f: &dyn Fn(&Arm) -> f64| -> Option<f64> {
        let (mut low, mut high) = (arms[i - 1], arms[i]);
        if sign < 0.0 {
            (low, high) = (high, low);
        }
        Some(of.between(&low, &high, f).ok()?.heel.abs())
    };
    let gone = match back(&arms[most]) > 0.0 {
        true => (most + 1..arms.len())
            .find(|i| back(&arms[*i]) <= 0.0)
            .and_then(|i| turns(i, &|a| a.arm)),
        false => None,
    };
    let wet = (aboard.dry.iter())
        .map(|d| {
            let depth = |a: &Arm| d.depth(|p| a.depth(p));
            let first = arms.iter().position(|a| depth(a) > 0.0)?;
            match first {
                0 => Some(0.0),
                i => turns(i, &depth),
            }
        })
        .collect();
    Ok(Side {
        largest: [back(&arms[most]), arms[most].heel.abs()],
        gone,
        area: area(&arms, s.get("area_to"), sign),
        wet,
        arms,
        ends_early,
    })
}

/// The curve to one side when both are alike, else to both.
pub(super) fn sides(
    aboard: &Aboard,
    s: &Settings,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Side>, AnalysisError> {
    let of = Heeling {
        craft: &aboard.craft,
        up: aboard.up,
        along: aboard.along,
        trims: s.is_on("trims"),
    };
    let one = side(aboard, &of, s, 1.0, stopped)?;
    let other = side(aboard, &of, s, -1.0, stopped)?;
    let size = kangal_field::largest(one.arms.iter().map(|a| a.arm.abs()));
    let pairs = one.arms.iter().zip(&other.arms);
    let off = kangal_field::largest(pairs.map(|(a, b)| (a.arm + b.arm).abs()));
    let same_wet = one.wet.iter().zip(&other.wet).all(|(a, b)| match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < ALIKE,
        (a, b) => a == b,
    });
    let alike = off <= ALIKE * size && one.arms.len() == other.arms.len() && same_wet;
    Ok(match alike {
        true => vec![one],
        false => vec![one, other],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn the_area_ends_at_the_angle_asked_for() {
        let arm = |heel: f64, arm: f64| Arm {
            heel,
            trim: 0.0,
            arm,
            up: DVec3::Z,
            level: 0.0,
        };
        let line = [arm(0.0, 0.0), arm(0.5, 1.0), arm(1.0, 2.0)];
        assert!((area(&line, 0.75, 1.0).unwrap() - 0.5625).abs() < 1e-12);
        assert!((area(&line, 1.0, 1.0).unwrap() - 1.0).abs() < 1e-12);
        assert!(area(&line, 1.1, 1.0).is_none());
        let other = [arm(0.0, 0.0), arm(-0.5, -1.0)];
        assert!((area(&other, 0.5, -1.0).unwrap() - 0.25).abs() < 1e-12);
    }
}
