// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map of a turbine: flow and work by the pressure ratio, for lines of
//! constant speed. The work is kept as the torque of a kilogram, which stays
//! finite when the wheel stands still.

use super::{between, check, Corrected, MadeAt, MapError, Point, SpeedLine};
use crate::substance::Substance;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Kept {
    ratio: f64,
    flow: f64,
    /// Work over speed, J s/kg.
    torque: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TurbineMap {
    made: MadeAt,
    speeds: Vec<f64>,
    /// By rising ratio.
    lines: Vec<Vec<Kept>>,
    /// Its best efficiency.
    best: f64,
    /// Its losses fall with this power of the Reynolds number.
    power: f64,
}

/// What the machine does at the state the map was made at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub flow: f64,
    /// Of one kilogram a second, N·m.
    pub torque: f64,
}

impl TurbineMap {
    pub fn new(mut lines: Vec<SpeedLine>, made: MadeAt) -> Result<TurbineMap, MapError> {
        check(&mut lines)?;
        let kept = |l: &mut SpeedLine| -> Result<Vec<Kept>, MapError> {
            (l.points).sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
            l.points.dedup_by(|b, a| b.ratio <= a.ratio);
            // Nothing can be drawn from a ratio of one.
            l.points.retain(|p| p.ratio > 1.0 + 1e-6);
            if l.points.len() < 2 {
                return Err(MapError::TooFew);
            }
            let of = |p: &Point| {
                let ideal = made.cp * made.t * (1.0 - p.ratio.powf(-made.exponent()));
                Kept {
                    ratio: p.ratio,
                    flow: p.flow,
                    torque: ideal * p.efficiency / l.speed,
                }
            };
            Ok(l.points.iter().map(of).collect())
        };
        let all = lines.iter().flat_map(|l| &l.points);
        let best = all.map(|p| p.efficiency).fold(0.0, kangal_field::larger);
        let kept: Vec<_> = lines.iter_mut().map(kept).collect::<Result<_, _>>()?;
        Ok(TurbineMap {
            speeds: lines.iter().map(|l| l.speed).collect(),
            lines: kept,
            made,
            best,
            power: 0.0,
        })
    }

    /// Lets what the machine loses fall with this power of the Reynolds
    /// number, against that of the state the map was made at. Only for a map
    /// that says the real state: one for standard air was measured in another.
    pub fn thinner_loses(self, power: f64) -> TurbineMap {
        TurbineMap { power, ..self }
    }

    /// The work in this gas over that of the map at the same corrected point:
    /// what is missing to the best efficiency grows as the losses do.
    pub(crate) fn work_left(&self, of: &Substance, p: f64, t: f64) -> f64 {
        if self.power == 0.0 {
            return 1.0;
        }
        // Density times speed over viscosity.
        let carried = self.made.corrected(of, p, t, 0.0).flows;
        let reynolds = carried * of.viscosity(self.made.t) / of.viscosity(t);
        let more = reynolds.clamp(1e-2, 1e2).powf(-self.power) - 1.0;
        (1.0 - (1.0 - self.best) / self.best * more).max(0.0)
    }

    pub fn corrected(&self, of: &Substance, p: f64, t: f64, speed: f64) -> Corrected {
        self.made.corrected(of, p, t, speed)
    }

    /// One line at `ratio`, below one for flow that runs back.
    fn on(&self, line: usize, ratio: f64) -> Place {
        let l = &self.lines[line];
        let (first, last) = (l[0], l[l.len() - 1]);
        if ratio <= first.ratio {
            // Down to no flow at no difference, as through a hole.
            let part = (ratio - 1.0) / (first.ratio - 1.0);
            return Place {
                flow: first.flow * crate::part::soft_root(part, 1e-3),
                torque: first.torque * part.max(0.0),
            };
        }
        if ratio >= last.ratio {
            return Place {
                flow: last.flow,
                torque: last.torque,
            };
        }
        let i = l.partition_point(|k| k.ratio < ratio);
        let (a, b) = (l[i - 1], l[i]);
        let q = (ratio - a.ratio) / (b.ratio - a.ratio);
        Place {
            flow: a.flow + (b.flow - a.flow) * q,
            torque: a.torque + (b.torque - a.torque) * q,
        }
    }

    /// At the corrected `speed`. Below the slowest line the torque of that
    /// line stays; above the fastest it goes on falling as between the last
    /// two.
    pub fn at(&self, speed: f64, ratio: f64) -> Place {
        let (a, b, part) = between(&self.speeds, speed);
        let first = self.on(a, ratio);
        let n = self.speeds.len();
        if a == b {
            let beyond = speed - self.speeds[a];
            if a + 1 < n || n < 2 || beyond <= 0.0 {
                return first;
            }
            let before = self.on(n - 2, ratio);
            let falls = (first.torque - before.torque) / (self.speeds[a] - self.speeds[n - 2]);
            return Place {
                torque: first.torque + falls.min(0.0) * beyond,
                ..first
            };
        }
        let second = self.on(b, ratio);
        Place {
            flow: first.flow + (second.flow - first.flow) * part,
            torque: first.torque + (second.torque - first.torque) * part,
        }
    }

    /// The largest ratio and flow of the fastest line.
    pub fn limit(&self) -> (f64, f64) {
        let last = self.lines.last().and_then(|l| l.last());
        last.map_or((1.0, 0.0), |k| (k.ratio, k.flow))
    }
}
