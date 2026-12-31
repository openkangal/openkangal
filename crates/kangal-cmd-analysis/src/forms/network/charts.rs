// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curves of a network: its courses over time, and where its machines
//! run on their maps.

use super::asked::MPA;
use super::machines::{Drawn, Shape};
use super::outcome::{turns, Found};
use super::pumps::Banded;
use crate::analysis::Line;
use kangal_network::map::{Corrected, SpeedLine};
use kangal_network::{Moment, Part};

/// A chart has the lines with the largest values, so many at most.
const MOST_LINES: usize = 24;
/// m/s².
const GRAVITY: f64 = 9.806_65;
/// Points of the curve of a pump.
const POINTS: u32 = 30;

fn fewer(mut lines: Vec<Line>) -> Vec<Line> {
    let size = |l: &Line| l.1.iter().fold(0.0f64, |m, p| m.max(p[1].abs()));
    let mut sizes: Vec<f64> = lines.iter().map(size).collect();
    sizes.sort_by(|a, b| b.total_cmp(a));
    if let Some(&least) = sizes.get(MOST_LINES - 1) {
        lines.retain(|l| size(l) >= least);
        lines.truncate(MOST_LINES);
    }
    lines
}

/// The lines of a map, named by their speeds, and the surge line of a
/// compressor.
fn map_lines(of: &str, lines: &[SpeedLine], surge: bool) -> Vec<Line> {
    let named = |l: &SpeedLine| {
        let points = l.points.iter().map(|p| [p.flow, p.ratio]).collect();
        (format!("{of}, {:.0} 1/min", turns(l.speed)), points)
    };
    let mut out: Vec<Line> = lines.iter().map(named).collect();
    if surge {
        let first = |l: &SpeedLine| {
            let mut points = l.points.iter();
            let start = points.next()?;
            let least = points.fold(start, |a, b| if b.flow < a.flow { b } else { a });
            Some([least.flow, least.ratio])
        };
        let mut line: Vec<[f64; 2]> = lines.iter().filter_map(first).collect();
        line.sort_by(|a, b| a[0].total_cmp(&b[0]));
        out.push((format!("{of}, surge"), line));
    }
    out
}

impl Found<'_> {
    fn course(&self, of: impl Fn(&Moment) -> f64) -> Vec<[f64; 2]> {
        self.ran.moments.iter().map(|m| [m.time, of(m)]).collect()
    }

    /// Where the machine `d` runs: each moment with its flow and ratio at the
    /// state its map is made for.
    fn runs(&self, d: &Drawn) -> Line {
        let link = &self.asked.net.links[d.link];
        let seen = |m: &Moment| -> Option<[f64; 2]> {
            let (own, before) = (&m.links[d.link], &m.nodes[link.from]);
            let machine = own.machine?;
            let (p, t) = (before.pressure, before.temperature);
            let gas = self.asked.net.fluid_at(link.from, m);
            let at: Corrected = match &link.part {
                Part::Compressor(c) => c.map.corrected(&gas, p, t, machine.speed),
                Part::Turbine(c) => c.map.corrected(&gas, p, t, machine.speed),
                _ => return None,
            };
            Some([own.mass / at.flows, machine.ratio])
        };
        let points = self.ran.moments.iter().filter_map(seen).collect();
        (format!("{} runs here", d.name), points)
    }

    /// Head over volume flow at the speed of the last moment.
    fn pump_lines(&self, d: &Drawn, band: &[Banded]) -> Vec<Line> {
        let link = &self.asked.net.links[d.link];
        let (Part::Pump(pump), Some(last)) = (&link.part, self.ran.moments.last()) else {
            return Vec::new();
        };
        let Some(machine) = last.links[d.link].machine else {
            return Vec::new();
        };
        let widest = pump.curve.widest(machine.speed);
        let on_curve = |k: u32| {
            let flow = widest * f64::from(k) / f64::from(POINTS);
            let head = pump.curve.at(flow, machine.speed).gained / GRAVITY;
            [3600.0 * flow, head]
        };
        let fluid = &self.asked.net.fluids[self.asked.net.nodes[link.from].fluid];
        let runs = |m: &Moment| {
            let (a, b) = (&m.nodes[link.from], &m.nodes[link.to]);
            let rho = fluid.density(a.pressure, a.temperature);
            let head = (b.pressure - a.pressure) / (rho * GRAVITY);
            [3600.0 * m.links[d.link].mass / rho, head]
        };
        let name = format!("{}, {:.0} 1/min", d.name, turns(machine.speed));
        let mut out = vec![
            (name, (0..=POINTS).map(on_curve).collect()),
            (
                format!("{} runs here", d.name),
                self.ran.moments.iter().map(runs).collect(),
            ),
        ];
        // Flows go with the speed, heads with its square.
        let edge = |i: usize| {
            let at = |b: &Banded| {
                let n = machine.speed / b.speed;
                [3600.0 * n * b.flow, n * n * b.between[i] / GRAVITY]
            };
            band.iter().map(at).collect::<Vec<_>>()
        };
        if !band.is_empty() {
            out.push((format!("{}, at least", d.name), edge(0)));
            out.push((format!("{}, at most", d.name), edge(1)));
        }
        out
    }

    fn maps(&self) -> [(&'static str, Vec<Line>); 3] {
        let (mut compressors, mut turbines, mut pumps) = (Vec::new(), Vec::new(), Vec::new());
        for d in &self.asked.drawn {
            match &d.curve {
                Shape::Compressor(lines) => {
                    compressors.extend(map_lines(&d.name, lines, true));
                    compressors.push(self.runs(d));
                }
                Shape::Turbine(lines) => {
                    turbines.extend(map_lines(&d.name, lines, false));
                    turbines.push(self.runs(d));
                }
                Shape::Pump(band) => pumps.extend(self.pump_lines(d, band)),
            }
        }
        [
            ("compressor_map", compressors),
            ("turbine_map", turbines),
            ("pump_curve", pumps),
        ]
    }

    /// Every curve there is, by the names of the form.
    pub fn charts(&self) -> Vec<(&'static str, Vec<Line>)> {
        let mut out: Vec<(&'static str, Vec<Line>)> = self.maps().into();
        if self.is_course() {
            let net = &self.asked.net;
            let point = |of: fn(&kangal_network::Place) -> f64| -> Vec<Line> {
                let line =
                    |(n, name): (usize, &str)| (name.to_owned(), self.course(|m| of(&m.nodes[n])));
                self.points().map(line).collect()
            };
            out.push(("pressure", point(|p| p.pressure / MPA)));
            out.push(("temperature", point(|p| p.temperature)));
            out.extend(self.moving_charts());
            let metal = |(b, own): (usize, &kangal_network::Body)| {
                (own.name.clone(), self.course(|m| m.bodies[b]))
            };
            out.push(("metal", net.bodies.iter().enumerate().map(metal).collect()));
            let gap = |(l, link): (usize, &kangal_network::Link)| {
                let first = self.ran.moments.first()?;
                first.links[l].gap?;
                let own = self.course(|m| 1000.0 * m.links[l].gap.unwrap_or(0.0));
                Some((link.name.clone(), own))
            };
            let gaps = net.links.iter().enumerate().filter_map(gap);
            out.push(("gap", gaps.collect()));
            let flows = self.asked.shown.iter();
            let flow =
                |c: &super::asked::Shown| (c.name.clone(), self.course(|m| m.links[c.first].mass));
            out.push(("flow", flows.map(flow).collect()));
            let shaft = |of: fn(&kangal_network::Turning) -> f64| -> Vec<Line> {
                let line = |(k, s): (usize, &kangal_network::Shaft)| {
                    (s.name.clone(), self.course(|m| of(&m.shafts[k])))
                };
                net.shafts.iter().enumerate().map(line).collect()
            };
            out.push(("speed", shaft(|s| s.turns())));
            if self.has_thrust() {
                out.push(("thrust", shaft(|s| s.thrust)));
            }
            let machine = |of: fn(&kangal_network::Machine) -> Option<f64>| -> Vec<Line> {
                let line = |(l, link): (usize, &kangal_network::Link)| {
                    let own = self.ran.moments.iter().filter_map(|m| {
                        let v = m.links[l].machine.as_ref().and_then(of)?;
                        Some([m.time, v])
                    });
                    let points: Vec<[f64; 2]> = own.collect();
                    (!points.is_empty()).then(|| (link.name.clone(), points))
                };
                net.links.iter().enumerate().filter_map(line).collect()
            };
            out.push(("power", machine(|m| Some(m.power()))));
            // While a wheel hardly turns its margin says nothing.
            out.push(("margin", machine(|m| m.margin.filter(|_| m.ratio > 1.05))));
            let control = |(c, own): (usize, &kangal_network::Control)| {
                (own.name.clone(), self.course(|m| m.controls[c]))
            };
            let controls = net.controls.iter().enumerate();
            out.push(("control", controls.map(control).collect()));
        }
        out.retain(|c| !c.1.is_empty());
        // The lines of a map belong together: only courses are thinned out.
        for (id, lines) in &mut out {
            if !matches!(*id, "compressor_map" | "turbine_map" | "pump_curve") {
                *lines = fewer(std::mem::take(lines));
            }
        }
        out
    }
}
