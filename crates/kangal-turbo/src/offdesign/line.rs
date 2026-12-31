// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of constant speed of a radial compressor from choking to surge.
//!
//! Surge is not something the mean line computes: it is told by a criterion.
//! With vanes behind the wheel it is the range of flow tested stages had by
//! the Mach number before their vanes (NASA TN D-7487, figure 2). Without
//! them, and wherever that comes first, it is the peak of the pressure ratio:
//! at less flow a rising line feeds every disturbance.

use super::compressor::Compressor;
use super::impeller::Stop;
use super::{diffuser, impeller, MapPoint};
use crate::sizing::{Gas, Total};
use std::f64::consts::PI;

/// What ends a line at its large flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChokeBy {
    /// The wheel is choked at its inlet.
    Wheel,
    /// The throat between the vanes behind it is.
    Diffuser,
    /// More flow would need more work than the wheel gives.
    NoWork,
}

/// The criterion that ends a line at its small flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurgeBy {
    /// The range vaned diffusers had in tests.
    DiffuserRange,
    /// The pressure ratio does not grow any more.
    PeakPressure,
}

/// A line of constant speed.
#[derive(Clone, Debug, PartialEq)]
pub struct CompressorLine {
    /// rad/s.
    pub speed: f64,
    /// From surge to choking.
    pub points: Vec<MapPoint>,
    pub choke_by: ChokeBy,
    pub surge_by: SurgeBy,
}

/// Flow at surge over that at choking by the Mach number before the vanes.
const RANGE: [[f64; 2]; 7] = [
    [0.385, 0.47],
    [0.5, 0.56],
    [0.6, 0.64],
    [0.7, 0.72],
    [0.8, 0.79],
    [0.9, 0.84],
    [1.0, 0.888],
];

/// Between the points of [`RANGE`]; before and behind them it goes on as at
/// the end, within what can be.
fn range(mach: f64) -> f64 {
    let last = RANGE.len() - 2;
    let i = RANGE[1..=last].iter().take_while(|p| p[0] < mach).count();
    let [a, b] = [RANGE[i], RANGE[i + 1]];
    let part = (mach - a[0]) / (b[0] - a[0]);
    (a[1] + part * (b[1] - a[1])).clamp(0.3, 0.95)
}

struct Point {
    at: MapPoint,
    mach: f64,
}

/// The stage at `flow` and `speed`.
fn point(c: &Compressor, gas: &Gas, inlet: Total, flow: f64, speed: f64) -> Result<Point, ChokeBy> {
    let wheel = impeller::through(c, gas, inlet, flow, speed).map_err(|s| match s {
        Stop::Inducer => ChokeBy::Wheel,
        Stop::NoWork => ChokeBy::NoWork,
    })?;
    let behind =
        diffuser::through(&c.diffuser, gas, &wheel, c.tip, flow).ok_or(ChokeBy::Diffuser)?;
    let gained = wheel.euler - wheel.inside - behind.lost;
    let ratio = (1.0 + gained / (gas.cp * inlet.t)).powf(1.0 / gas.exponent());
    // The ratio itself is looked at: a work too small to raise it is none.
    let raises = ratio > 1.0;
    if !raises {
        return Err(ChokeBy::NoWork);
    }
    Ok(Point {
        at: MapPoint {
            flow,
            ratio,
            efficiency: gained / (wheel.euler + wheel.around),
        },
        mach: behind.mach,
    })
}

impl Compressor {
    /// Pressure ratio and efficiency at `flow`, kg/s, and `speed`, rad/s;
    /// `None` where it is choked or gives no pressure. Surge is not looked
    /// at.
    pub fn at(&self, gas: &Gas, inlet: Total, flow: f64, speed: f64) -> Option<MapPoint> {
        point(self, gas, inlet, flow, speed).ok().map(|p| p.at)
    }
}

/// The line of `speed` with `count` points, at least two; `None` when the
/// wheel gives no pressure at any flow.
fn line(
    c: &Compressor,
    gas: &Gas,
    inlet: Total,
    speed: f64,
    count: usize,
) -> Option<CompressorLine> {
    const TRIES: u32 = 200;
    let open = super::choked(gas, inlet) * PI * (c.eye * c.eye - c.hub * c.hub);
    let step = open / f64::from(TRIES);
    let at = |flow: f64| point(c, gas, inlet, flow, speed);
    let first = (1..TRIES)
        .rev()
        .map(|k| f64::from(k) * step)
        .find(|flow| at(*flow).is_ok())?;
    let (mut choke, mut beyond) = (first, first + step);
    for _ in 0..50 {
        let mid = 0.5 * (choke + beyond);
        match at(mid) {
            Ok(_) => choke = mid,
            Err(_) => beyond = mid,
        }
    }
    let choke_by = at(beyond).err().unwrap_or(ChokeBy::Wheel);

    // The peak: down from choking until the pressure falls again.
    let fine = choke / 60.0;
    let mut peak = choke;
    let mut most = at(choke).ok()?.at.ratio;
    for k in 1..55 {
        let flow = choke - f64::from(k) * fine;
        match at(flow) {
            Ok(p) if p.at.ratio > most => (peak, most) = (flow, p.at.ratio),
            _ => break,
        }
    }
    let (mut surge, mut surge_by) = (peak, SurgeBy::PeakPressure);
    if c.diffuser.throat.is_some() {
        let mut flow = peak.max(0.7 * choke);
        for _ in 0..60 {
            let Ok(p) = at(flow) else { break };
            flow = 0.5 * (flow + choke * range(p.mach));
        }
        if flow > surge {
            (surge, surge_by) = (flow, SurgeBy::DiffuserRange);
        }
    }
    let surge = surge.min(0.98 * choke);
    let count = count.max(2);
    let points: Vec<MapPoint> = (0..count)
        .filter_map(|k| {
            let part = k as f64 / (count - 1) as f64;
            // So written the last one is the choking flow itself, not a hair more.
            at((1.0 - part) * surge + part * choke).ok().map(|p| p.at)
        })
        .collect();
    (points.len() > 1).then_some(CompressorLine {
        speed,
        points,
        choke_by,
        surge_by,
    })
}

/// The map at `speeds`, rad/s, each line with `count` points. A speed at
/// which the wheel gives no pressure has no line.
pub fn compressor_map(
    c: &Compressor,
    gas: &Gas,
    inlet: Total,
    speeds: &[f64],
    count: usize,
) -> Vec<CompressorLine> {
    let own = |s: &f64| line(c, gas, inlet, *s, count);
    speeds.iter().filter_map(own).collect()
}
