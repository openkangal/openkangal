// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of constant speed of a turbine stage.

use super::turbine::Turbine;
use super::MapPoint;
use crate::sizing::{Gas, Total};

/// A line of constant speed.
#[derive(Clone, Debug, PartialEq)]
pub struct TurbineLine {
    /// rad/s.
    pub speed: f64,
    /// By rising pressure ratio, from where the wheel begins to give work.
    pub points: Vec<MapPoint>,
    /// The flow at which a row chokes, when one does in the map.
    pub choke: Option<f64>,
}

/// The lines at `speeds`, rad/s, for ratios of total to static pressure up
/// to `most`; each with up to `count` points. A speed at which the wheel
/// never gives work has none.
pub fn turbine_map(
    t: &Turbine,
    gas: &Gas,
    inlet: Total,
    speeds: &[f64],
    most: f64,
    count: usize,
) -> Vec<TurbineLine> {
    let line = |speed: &f64| {
        let mut points: Vec<MapPoint> = Vec::new();
        let mut choke = None;
        for k in 1..=count {
            // Closer together where the flow still changes.
            let part = (k as f64 / count as f64).powf(1.5);
            let p = inlet.p / (1.0 + part * (most - 1.0));
            let e = t.expansion(gas, inlet, *speed, p);
            let rises = points.last().is_none_or(|q| e.ratio > q.ratio);
            if e.work <= 0.0 || !rises {
                continue;
            }
            if e.choked && choke.is_none() {
                choke = Some(e.flow);
            }
            points.push(MapPoint {
                flow: e.flow,
                ratio: e.ratio,
                efficiency: e.efficiency,
            });
        }
        (points.len() > 1).then_some(TurbineLine {
            speed: *speed,
            points,
            choke,
        })
    };
    speeds.iter().filter_map(line).collect()
}
