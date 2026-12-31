// SPDX-License-Identifier: AGPL-3.0-or-later
//! S-N curves: cycles to failure over stress (docs/design/material-data.md).
//!
//! Between two points the curve is straight on logarithmic scales of both
//! axes. Between two temperatures the stress of the same life is linear.

use super::{blend, check_curves, neighbours, segment, CurveAt};
use crate::error::DataError;
use crate::table::line;
use crate::unit::{Dimension, Unit};
use crate::value::Quality;
use serde::{Deserialize, Serialize};

/// What the stress of the curve measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StressMeasure {
    /// Half of the difference between the highest and the lowest stress.
    Amplitude,
    /// The whole difference.
    Range,
}

/// What holds for stresses below the last point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterLast {
    /// Not known: asking is an error.
    #[default]
    Refuse,
    /// The last point is an endurance limit: no failure below it.
    Endless,
    /// The last slope goes on; no stress is endless.
    Extrapolate,
}

/// The answer of a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Life {
    Cycles(f64),
    Endless,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnCurves {
    pub stress: StressMeasure,
    /// Lowest over highest stress of the tests (-1: fully reversed). `None`:
    /// the curve holds for any, as for welded details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stress_ratio: Option<f64>,
    /// The unit of the stresses.
    pub unit: Unit,
    pub after_last: AfterLast,
    /// Points `[cycles, stress]`, cycles rising.
    pub curves: Vec<CurveAt>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The stress at `cycles`, which lies within the points.
fn stress_of(points: &[[f64; 2]], cycles: f64) -> f64 {
    let (a, b) = segment(points, cycles);
    line((a[0].ln(), a[1].ln()), (b[0].ln(), b[1].ln()), cycles.ln()).exp()
}

impl SnCurves {
    pub fn check(&self) -> Result<(), DataError> {
        if self.unit.dimension() != Dimension::Stress {
            return Err(DataError::WrongUnit {
                unit: self.unit,
                needed: Dimension::Stress,
            });
        }
        if let Some(r) = self.stress_ratio {
            if !(r.is_finite() && r < 1.0) {
                return Err(DataError::BadArgument(r));
            }
        }
        check_curves(&self.curves, 2)?;
        for c in &self.curves {
            if let Some(v) = c.points.iter().flatten().find(|v| **v <= 0.0) {
                return Err(DataError::NotPositive(*v));
            }
            if c.points.windows(2).any(|w| w[1][1] > w[0][1]) {
                return Err(DataError::StressRises);
            }
        }
        Ok(())
    }

    /// The points `[cycles, stress amplitude in MPa]` at `t` kelvin.
    pub fn amplitudes_at(&self, t: f64) -> Result<Vec<[f64; 2]>, DataError> {
        self.check()?;
        let (a, b, w) = neighbours(&self.curves, t)?;
        let mut points = if a == b {
            self.curves[a].points.clone()
        } else {
            blend(&self.curves[a].points, &self.curves[b].points, w, stress_of)?
        };
        let half = match self.stress {
            StressMeasure::Amplitude => 1.0,
            StressMeasure::Range => 0.5,
        };
        for p in &mut points {
            p[1] = self.unit.to_interface(p[1]) * half;
        }
        Ok(points)
    }

    /// The life under a stress amplitude of `amplitude` MPa at `t` kelvin, at
    /// the stress ratio of the curve. Above the first point it is refused.
    pub fn life_at(&self, t: f64, amplitude: f64) -> Result<Life, DataError> {
        if !(amplitude.is_finite() && amplitude >= 0.0) {
            return Err(DataError::BadArgument(amplitude));
        }
        let p = self.amplitudes_at(t)?;
        let last = p.len() - 1;
        if amplitude > p[0][1] * (1.0 + 1e-12) {
            return Err(DataError::AboveCurve {
                stress: amplitude,
                highest: p[0][1],
            });
        }
        let on = |a: [f64; 2], b: [f64; 2]| {
            let x = line(
                (a[1].ln(), a[0].ln()),
                (b[1].ln(), b[0].ln()),
                amplitude.ln(),
            );
            // More cycles than there are numbers for.
            Some(x.exp())
                .filter(|n| n.is_finite())
                .map_or(Life::Endless, Life::Cycles)
        };
        if amplitude < p[last][1] {
            return match self.after_last {
                AfterLast::Endless => Ok(Life::Endless),
                // A level last segment has no slope that could go on.
                AfterLast::Extrapolate if p[last - 1][1] > p[last][1] => {
                    Ok(on(p[last - 1], p[last]))
                }
                _ => Err(DataError::BelowCurve {
                    stress: amplitude,
                    lowest: p[last][1],
                }),
            };
        }
        // The first point at or below the stress: on a level part that is its
        // start, the shorter life.
        let i = p.iter().position(|q| q[1] <= amplitude).unwrap_or(last);
        if i == 0 || p[i][1] == amplitude {
            return Ok(Life::Cycles(p[i][0]));
        }
        Ok(on(p[i - 1], p[i]))
    }
}
