// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves of a material: fatigue life, hardening and magnetisation, each for one or several
//! temperatures (docs/design/material-data.md).

mod creep;
mod fatigue;
mod hardening;
mod magnetic;

pub use creep::{CreepRupture, MasterCurve, RuptureTests};
pub use fatigue::{AfterLast, Life, SnCurves, StressMeasure};
pub use hardening::{AfterEnd, Hardening, StrainMeasure, StrainPart, StressStrain};
pub use magnetic::{FluxPart, Magnetization};

use crate::error::DataError;
use crate::table::check_temperature;
use serde::{Deserialize, Serialize};

/// Points `[x, y]` of a curve at one temperature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveAt {
    /// Kelvin. A single curve without a temperature holds at every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    pub points: Vec<[f64; 2]>,
}

impl CurveAt {
    pub fn any(points: &[[f64; 2]]) -> CurveAt {
        CurveAt {
            temperature: None,
            points: points.to_vec(),
        }
    }

    pub fn at(temperature: f64, points: &[[f64; 2]]) -> CurveAt {
        CurveAt {
            temperature: Some(temperature),
            points: points.to_vec(),
        }
    }
}

/// Points finite, at least `least` a curve, x rising; temperatures one each and rising.
fn check_curves(curves: &[CurveAt], least: usize) -> Result<(), DataError> {
    if curves.is_empty() {
        return Err(DataError::TooFewPoints);
    }
    for c in curves {
        if c.points.len() < least {
            return Err(DataError::TooFewPoints);
        }
        if c.points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(DataError::NotANumber);
        }
        if c.points.windows(2).any(|w| w[1][0] <= w[0][0]) {
            return Err(DataError::CurveNotRising);
        }
        if let Some(t) = c.temperature {
            check_temperature(t)?;
        }
    }
    let temperatures: Vec<f64> = curves.iter().filter_map(|c| c.temperature).collect();
    if curves.len() > 1
        && (temperatures.len() < curves.len() || temperatures.windows(2).any(|w| w[1] <= w[0]))
    {
        return Err(DataError::CurveTemperatures);
    }
    Ok(())
}

/// The curves next to `t` and the share of the second. Refused outside the
/// temperatures given.
fn neighbours(curves: &[CurveAt], t: f64) -> Result<(usize, usize, f64), DataError> {
    check_temperature(t)?;
    if curves.len() == 1 && curves[0].temperature.is_none() {
        return Ok((0, 0, 0.0));
    }
    let k: Vec<f64> = curves.iter().filter_map(|c| c.temperature).collect();
    if k.len() < curves.len() || k.is_empty() {
        return Err(DataError::CurveTemperatures);
    }
    let last = k.len() - 1;
    let tolerance = 1e-6;
    if t < k[0] - tolerance || t > k[last] + tolerance {
        return Err(DataError::OutsideTable {
            at: t,
            min: k[0],
            max: k[last],
        });
    }
    let i = k.partition_point(|&x| x <= t).saturating_sub(1);
    if i == last || t <= k[i] {
        return Ok((i, i, 0.0));
    }
    Ok((i, i + 1, (t - k[i]) / (k[i + 1] - k[i])))
}

/// The curve between `a` and `b` at the share `w` of `b`: y is linear between
/// the two curves at the same x, over the x both have. `sample` reads a curve.
fn blend(
    a: &[[f64; 2]],
    b: &[[f64; 2]],
    w: f64,
    sample: fn(&[[f64; 2]], f64) -> f64,
) -> Result<Vec<[f64; 2]>, DataError> {
    let lo = a[0][0].max(b[0][0]);
    let hi = a[a.len() - 1][0].min(b[b.len() - 1][0]);
    if lo >= hi {
        return Err(DataError::CurvesDoNotOverlap);
    }
    let mut xs: Vec<f64> = a
        .iter()
        .chain(b)
        .map(|p| p[0])
        .filter(|x| (lo..=hi).contains(x))
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    Ok(xs
        .into_iter()
        .map(|x| [x, (1.0 - w) * sample(a, x) + w * sample(b, x)])
        .collect())
}

/// The segment of `points` that holds `x`, which lies within them.
fn segment(points: &[[f64; 2]], x: f64) -> ([f64; 2], [f64; 2]) {
    let i = points
        .partition_point(|p| p[0] <= x)
        .clamp(1, points.len() - 1);
    (points[i - 1], points[i])
}
