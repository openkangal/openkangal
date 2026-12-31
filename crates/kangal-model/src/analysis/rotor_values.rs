// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a rotor case as the document keeps them
//! (docs/design/study-kinds.md, "Rotors"). Speeds in turns per minute.

use super::Speeds;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RotorValues {
    /// By rising speed.
    pub criticals: Vec<CriticalValue>,
    /// The motions over the speed: each point a speed and a frequency (Hz).
    pub lines: Vec<Vec<[f64; 2]>>,
    /// From this speed on a motion grows by itself; absent: none does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_up_to: Option<f64>,
    /// What is left of the equations over their parts, the largest of all.
    pub remainder: f64,
    /// Of a line that twists. `criticals` and `lines` are then of its twisting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twist: Option<TwistValues>,
    /// The critical speeds for bearings of other stiffnesses, the same all
    /// round and without damping: a line for each motion with points of
    /// stiffness (N/mm) and speed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map: Vec<Vec<[f64; 2]>>,
}

/// What to think of a critical speed where the rotor runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judged {
    /// As far as wished.
    Far,
    /// Closer than that, but its peak is low.
    Flat,
    Near,
    /// Nothing that is known drives it.
    Idle,
}

/// How a shaft line twists.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TwistValues {
    /// Hz, rising.
    pub frequencies: Vec<f64>,
    /// How many times a turn it is driven, rising.
    pub orders: Vec<f64>,
    /// How far the torque swings in the shaft and in front of each disc of
    /// the machines; none when no torque drives it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub torques: Vec<TorqueSwing>,
}

/// The torque at one place of a shaft line, to each side of its mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TorqueSwing {
    pub name: String,
    /// N·m at the running speed; absent: that is not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<f64>,
    /// N·m, the most up to the highest speed.
    pub most: f64,
    /// The speed it comes at, 1/min.
    pub at: f64,
    /// The largest shear stress that goes with it in the plain shaft, MPa;
    /// absent for what is no shaft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shear: Option<f64>,
    /// N·m over the speed, 1/min.
    pub over_speed: Vec<[f64; 2]>,
}

/// A speed at which unbalance meets a motion of the rotor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CriticalValue {
    pub speed: f64,
    /// 1: a circle with the turning, -1: against it; between them a flat
    /// ellipse.
    pub sense: f64,
    /// Of the critical damping.
    pub damping: f64,
    /// How many times a turn that comes which meets the motion.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub order: f64,
}

fn once() -> f64 {
    1.0
}

fn is_once(order: &f64) -> bool {
    *order == 1.0
}

impl CriticalValue {
    /// How many times as high as at rest the swing gets there, by one mass on
    /// a spring; `None` without damping: it has no end.
    pub fn peak(&self) -> Option<f64> {
        (self.damping > 0.0).then(|| 0.5 / self.damping)
    }

    /// How far it is from the speeds the rotor runs `from` and `to`, as a part
    /// of the nearer one; 0 between them, above zero when it is higher.
    pub fn away(&self, [from, to]: [f64; 2]) -> f64 {
        if self.speed < from {
            (self.speed - from) / from
        } else if self.speed > to {
            (self.speed - to) / to
        } else {
            0.0
        }
    }

    /// Unbalance comes once a turn and goes with it: it does not feed a circle against it.
    pub fn is_driven(&self) -> bool {
        self.order == 1.0 && self.sense > -0.99
    }
}

impl RotorValues {
    /// The critical speeds that shake it: those unbalance drives, and all of
    /// a line that twists, for its torques are what was asked for.
    pub fn driven(&self) -> impl Iterator<Item = &CriticalValue> {
        let twists = self.twist.is_some();
        self.criticals
            .iter()
            .filter(move |c| twists || c.is_driven())
    }

    /// The first speed at which it is shaken.
    pub fn first(&self) -> Option<f64> {
        self.driven().next().map(|c| c.speed)
    }

    /// The driven critical speed nearest to where the rotor `runs`, and how
    /// far it is, as a part of the running speed.
    pub fn nearest(&self, runs: [f64; 2]) -> Option<(f64, f64)> {
        self.driven()
            .filter(|_| runs[0] > 0.0)
            .map(|c| (c.speed, c.away(runs).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// What to think of `c`, one of its critical speeds; `None`: it is not said
    /// where the rotor runs or how far off that should be.
    pub fn judged(&self, c: &CriticalValue, of: &Speeds) -> Option<Judged> {
        if !(of.running > 0.0 && of.apart > 0.0) {
            return None;
        }
        let low = |p: f64| p <= of.harmless;
        Some(
            if !(self.twist.is_some() || c.is_driven() || c.order != 1.0) {
                Judged::Idle
            } else if c.away(of.runs()).abs() >= of.apart {
                Judged::Far
            } else if c.peak().is_some_and(low) {
                Judged::Flat
            } else {
                Judged::Near
            },
        )
    }

    /// The stiffnesses of the bearings in the map that keep every critical
    /// speed as far as wished from where the rotor runs, rising; `None`: it
    /// has no map, or nothing is wished.
    pub fn clear(&self, of: &Speeds) -> Option<Vec<[f64; 2]>> {
        let line = self.map.first()?;
        let (first, last) = (line.first()?[0], line.last()?[0]);
        if !(of.running > 0.0 && of.apart > 0.0) {
            return None;
        }
        let [from, to] = of.runs();
        let [low, high] = [from * (1.0 - of.apart), to * (1.0 + of.apart)];
        let mut shut: Vec<[f64; 2]> = (self.map.iter())
            .filter_map(|line| {
                // The speeds rise with the stiffness.
                let (start, end) = (line.first()?[1], line.last()?[1]);
                (start < high && end > low).then(|| [reaching(line, low), reaching(line, high)])
            })
            .collect();
        shut.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        let (mut out, mut at) = (Vec::new(), first);
        for [from, to] in shut {
            if from > at {
                out.push([at, from]);
            }
            at = at.max(to);
        }
        if at < last {
            out.push([at, last]);
        }
        Some(out)
    }
}

/// The stiffness at which a rising line of the map reaches `speed`, straight
/// between its points in a diagram with logarithmic axes; its ends when it
/// starts above or ends below.
fn reaching(line: &[[f64; 2]], speed: f64) -> f64 {
    let next = line.partition_point(|p| p[1] < speed);
    let (Some(a), Some(b)) = (next.checked_sub(1).map(|i| line[i]), line.get(next)) else {
        return line[next.min(line.len() - 1)][0];
    };
    let part = (speed / a[1]).ln() / (b[1] / a[1]).ln();
    a[0] * (b[0] / a[0]).powf(part)
}

#[cfg(test)]
#[path = "rotor_values_tests.rs"]
mod tests;
