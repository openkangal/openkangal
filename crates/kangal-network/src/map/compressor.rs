// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map of a compressor.
//!
//! A line of constant speed is flat at small flows and steep at large ones,
//! so neither the flow nor the pressure can be the coordinate along it: it
//! is the place on the line, 1 at its surge end and 0 at its choke end.
//! Flow over speed and the works over the square of the speed hardly change
//! from line to line and are what is interpolated.
//!
//! Beyond both ends the map goes on, so that a start from standstill and a
//! moment behind surge can be followed: a standing wheel is a hole; behind
//! choking the pressure falls steeply; past surge the flow fades with a
//! somewhat lower pressure. That last part is an assumption, not a
//! prediction of surging.

use super::{between, check, Corrected, MadeAt, MapError, Point, SpeedLine};
use crate::substance::Substance;

/// Points a line is kept with.
const KEPT: usize = 25;
/// The pressure left on the branch with no flow over that at surge.
const STALLED: f64 = 0.7;
/// How steeply the pressure falls behind the choke end at the highest
/// speed: by this much of it for the square of the flow's growth.
const STEEP: f64 = 200.0;
/// A wheel at rest passes what a hole does that would choke at the largest
/// flow of the map; the speed of sound times this, squared, over two is
/// its loss at that flow.
const HOLE: f64 = 0.58;
/// Little slopes that keep the place definite where nothing turns.
const SLOPE: [f64; 2] = [1e-4, 1e-5];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Similar {
    /// Flow over speed.
    flow: f64,
    /// Work without losses and real work over the square of the speed.
    ideal: f64,
    work: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompressorMap {
    made: MadeAt,
    speeds: Vec<f64>,
    /// From surge to choking, [`KEPT`] for each speed.
    lines: Vec<Vec<Similar>>,
}

/// What the machine does at a place of the map, at the state it was made
/// at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub flow: f64,
    pub ratio: f64,
    /// J/kg.
    pub work: f64,
}

impl CompressorMap {
    pub fn new(mut lines: Vec<SpeedLine>, made: MadeAt) -> Result<CompressorMap, MapError> {
        check(&mut lines)?;
        for l in &mut lines {
            // From surge on; on a steep end the one with more pressure first.
            (l.points)
                .sort_by(|a, b| (a.flow.total_cmp(&b.flow)).then(b.ratio.total_cmp(&a.ratio)));
        }
        let similar = |l: &SpeedLine| {
            let of = |p: Point| {
                let ideal = made.cp * made.t * (p.ratio.powf(made.exponent()) - 1.0);
                let square = l.speed * l.speed;
                Similar {
                    flow: p.flow / l.speed,
                    ideal: ideal / square,
                    work: ideal / p.efficiency / square,
                }
            };
            even(&l.points).into_iter().map(of).collect()
        };
        Ok(CompressorMap {
            speeds: lines.iter().map(|l| l.speed).collect(),
            lines: lines.iter().map(similar).collect(),
            made,
        })
    }

    pub fn corrected(&self, of: &Substance, p: f64, t: f64, speed: f64) -> Corrected {
        self.made.corrected(of, p, t, speed)
    }

    /// A speed so slow that it counts as rest, rad/s.
    pub(crate) fn crawl(&self) -> f64 {
        1e-3 * self.fastest()
    }

    /// Its area where the gas goes in, m²: what lets the largest flow of
    /// the map pass at half the speed of sound.
    pub(crate) fn throat(&self) -> f64 {
        let made = &self.made;
        let r = made.cp * made.exponent();
        let sound = (made.gamma * r * made.t).sqrt();
        self.largest_flow() / (made.p / (r * made.t) * 0.5 * sound)
    }

    fn fastest(&self) -> f64 {
        self.speeds.last().copied().unwrap_or(1.0)
    }

    fn largest_flow(&self) -> f64 {
        let last = self.lines.last().and_then(|l| l.last());
        last.map_or(1.0, |s| s.flow * self.fastest())
    }

    fn similar(&self, speed: f64, along: f64) -> Similar {
        let (a, b, part) = between(&self.speeds, speed);
        let y = (1.0 - along).clamp(0.0, 1.0) * (KEPT - 1) as f64;
        let i = (y as usize).min(KEPT - 2);
        let q = y - i as f64;
        let on = |line: usize, pick: fn(&Similar) -> f64| {
            let l = &self.lines[line];
            pick(&l[i]) * (1.0 - q) + pick(&l[i + 1]) * q
        };
        let mixed = |pick: fn(&Similar) -> f64| on(a, pick) * (1.0 - part) + on(b, pick) * part;
        Similar {
            flow: mixed(|s| s.flow),
            ideal: mixed(|s| s.ideal),
            work: mixed(|s| s.work),
        }
    }

    /// At the corrected `speed` and the place `along` the line: 1 at surge,
    /// 0 at choking, further out beyond the ends.
    pub fn at(&self, speed: f64, along: f64) -> Place {
        let speed = speed.max(0.0);
        let s = self.similar(speed, along);
        let most = self.largest_flow();
        let sound = ((self.made.gamma - 1.0) * self.made.cp * self.made.t).sqrt();
        // Loss of the standing wheel by the square of the flow.
        let hole = 0.5 * (sound * HOLE / most).powi(2);
        let (mut flow, mut ideal) = (s.flow * speed, s.ideal * speed * speed);
        if along < 0.0 {
            let more = -along * most;
            let end = flow;
            flow += more;
            ideal -= hole * (flow * flow - end * end) + hole * 1e-3 * most * more;
            let faster = speed / self.fastest();
            ideal -= STEEP * faster * faster * s.ideal * (more / s.flow).powi(2);
        } else if along > 1.0 {
            let gone = (along - 1.0).min(1.0);
            flow *= 1.0 - gone;
            ideal *= 1.0 - (1.0 - STALLED) * gone;
            if along > 2.0 {
                let back = (along - 2.0) * most;
                flow -= back;
                ideal += hole * back * (back + 1e-3 * most);
            }
        }
        flow -= SLOPE[0] * most * along;
        ideal += SLOPE[1] * sound * sound * along;
        let hot = 1.0 + ideal / (self.made.cp * self.made.t);
        Place {
            flow,
            ratio: ratio_of(hot, self.made.exponent()),
            work: s.work * speed * speed,
        }
    }

    /// The surge margin at the corrected `speed` and the place `along`:
    /// pressure ratio over flow at surge against the same here, less one.
    /// Below zero the machine runs beyond the surge line.
    pub fn surge_margin(&self, speed: f64, along: f64) -> f64 {
        let (here, surge) = (self.at(speed, along), self.at(speed, 1.0));
        if here.flow <= 0.0 || surge.flow <= 0.0 {
            return 1.0 - along;
        }
        surge.ratio / surge.flow / (here.ratio / here.flow) - 1.0
    }
}

/// The pressure ratio by the temperature ratio of an ideal machine. Far
/// below one, where only a search for the solution comes to, it goes on
/// straight: with a floor the search would lose its way.
fn ratio_of(hot: f64, exponent: f64) -> f64 {
    const LEAST: f64 = 0.5;
    let up = 1.0 / exponent;
    if hot > LEAST {
        return hot.powf(up);
    }
    LEAST.powf(up) * (1.0 + up * (hot / LEAST - 1.0))
}

/// [`KEPT`] points evenly along the line through `points`, whose lengths are
/// counted over its extent in either direction.
fn even(points: &[Point]) -> Vec<Point> {
    let extent = |pick: fn(&Point) -> f64| {
        let all = points.iter().map(pick);
        let (lo, hi) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (hi - lo).max(1e-12)
    };
    let (wide, high) = (extent(|p| p.flow), extent(|p| p.ratio));
    let mut lengths = vec![0.0];
    for w in points.windows(2) {
        let step = ((w[1].flow - w[0].flow) / wide).hypot((w[1].ratio - w[0].ratio) / high);
        lengths.push(lengths[lengths.len() - 1] + step);
    }
    let all = lengths[lengths.len() - 1];
    let at = |k: usize| {
        let want = all * k as f64 / (KEPT - 1) as f64;
        let i = (lengths.partition_point(|l| *l < want)).clamp(1, points.len() - 1);
        let span = (lengths[i] - lengths[i - 1]).max(1e-300);
        let q = ((want - lengths[i - 1]) / span).clamp(0.0, 1.0);
        let (a, b) = (points[i - 1], points[i]);
        let mix = |a: f64, b: f64| a + (b - a) * q;
        Point {
            flow: mix(a.flow, b.flow),
            ratio: mix(a.ratio, b.ratio),
            efficiency: mix(a.efficiency, b.efficiency),
        }
    };
    (0..KEPT).map(at).collect()
}
