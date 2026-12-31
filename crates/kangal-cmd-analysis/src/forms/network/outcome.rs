// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a network does, as the numbers and tables of the study. The tables
//! are of the last moment; what changes on the way is in the charts.

use super::asked::{Asked, MPA};
use crate::analysis::{good, FormCell, FormValues, Weight, NETWORK};
use kangal_network::outcome::Warning;
use kangal_network::{How, Moment, Outcome};

pub(super) struct Found<'a> {
    pub asked: &'a Asked,
    pub ran: &'a Outcome,
}

fn none() -> FormCell {
    FormCell::from("-".to_owned())
}

fn cell(v: Option<f64>) -> FormCell {
    v.map_or_else(none, FormCell::from)
}

/// The one of `all` that is farthest from zero, with its sign.
fn largest(all: impl Iterator<Item = f64>) -> Option<f64> {
    all.max_by(|a, b| a.abs().total_cmp(&b.abs()))
}

pub(super) fn highest(all: impl Iterator<Item = f64>) -> Option<f64> {
    all.max_by(f64::total_cmp)
}

pub(super) fn lowest(all: impl Iterator<Item = f64>) -> Option<f64> {
    all.min_by(f64::total_cmp)
}

impl<'a> Found<'a> {
    pub(super) fn last(&self) -> Option<&'a Moment> {
        self.ran.moments.last()
    }

    pub fn is_course(&self) -> bool {
        self.ran.moments.len() > 1
    }

    /// The nodes the user gave numbers to, with their names.
    pub fn points(&self) -> impl Iterator<Item = (usize, &'a str)> + 'a {
        let nodes = &self.asked.net.nodes;
        let places = &self.asked.places;
        // A room with both phases has two points and is shown once.
        let once = places.nodes.iter();
        let once = once.filter(move |(p, _)| places.draw(**p) != kangal_network::Draw::Vapour);
        once.map(move |(_, n)| (*n, nodes[*n].name.as_str()))
    }

    /// `of` every moment, one after the other.
    pub fn over<T: 'a>(&self, of: impl Fn(&'a Moment) -> T + 'a) -> impl Iterator<Item = T> + 'a {
        self.ran.moments.iter().map(of)
    }

    fn point_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let row = |(n, name): (usize, &str)| {
            let now = &last.nodes[n];
            let pressures = || self.over(move |m| m.nodes[n].pressure / MPA);
            let open = self.asked.net.nodes[n].store != kangal_network::Store::None;
            vec![
                FormCell::from(name.to_owned()),
                FormCell::from(now.pressure / MPA),
                FormCell::from(now.temperature),
                cell(open.then_some(now.outside)),
                cell(lowest(pressures())),
                cell(highest(pressures())),
                cell(highest(self.over(move |m| m.nodes[n].temperature))),
            ]
        };
        self.points().map(row).collect()
    }

    fn flow_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let links = &self.asked.net.links;
        let row = |c: &super::asked::Shown| {
            let own = &last.links[c.first..=c.last];
            let (first, end) = (&own[0], &own[own.len() - 1]);
            let at = |n: usize| last.nodes[n].pressure / MPA;
            let remark = match own.iter().any(|l| l.choked) {
                true => FormCell::from("choked".to_owned()),
                false => none(),
            };
            vec![
                FormCell::from(c.name.clone()),
                FormCell::from(first.mass),
                FormCell::from(at(links[c.first].from) - at(links[c.last].to)),
                cell(end.speed.map(|v| 1000.0 * v)),
                cell(end.reynolds),
                FormCell::from(own.iter().map(|l| l.heat).sum::<f64>()),
                cell(end.jet),
                remark,
            ]
        };
        self.asked.shown.iter().map(row).collect()
    }

    fn machine_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let links = self.asked.net.links.iter().zip(&last.links);
        let row = |(link, now): (&kangal_network::Link, &kangal_network::Flow)| {
            let m = now.machine?;
            // The gap past the piston of a cylinder.
            if matches!(&link.part, kangal_network::Part::Geared(g) if g.volume <= 0.0) {
                return None;
            }
            // A disc in its room is braked; it has no ratio or efficiency.
            let working = m.thrust.is_none();
            Some(vec![
                FormCell::from(link.name.clone()),
                FormCell::from(turns(m.speed)),
                FormCell::from(m.torque),
                FormCell::from(m.power()),
                cell(working.then_some(m.ratio)),
                cell((working && m.efficiency > 0.0).then_some(m.efficiency)),
                cell(m.margin),
                cell(m.thrust),
            ])
        };
        links.filter_map(row).collect()
    }

    fn shaft_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let shafts = self.asked.net.shafts.iter().zip(&last.shafts);
        let row = |(shaft, now): (&kangal_network::Shaft, &kangal_network::Turning)| {
            vec![
                FormCell::from(shaft.name.clone()),
                FormCell::from(now.turns()),
                FormCell::from(now.driven),
                FormCell::from(now.braked),
                cell(shaft.held.is_some().then(|| now.wanted())),
                FormCell::from(now.thrust),
            ]
        };
        shafts.map(row).collect()
    }

    fn exchanger_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let all = self.asked.net.exchangers.iter().zip(&last.exchangers);
        all.map(|(e, heat)| vec![FormCell::from(e.name.clone()), FormCell::from(*heat)])
            .collect()
    }

    /// Of the exchangers whose heat follows their flows: what they pass at
    /// the end, and at the flows their films were typed for.
    fn film_rows(&self) -> Vec<Vec<FormCell>> {
        let Some(last) = self.last() else {
            return Vec::new();
        };
        let all = self.asked.net.exchangers.iter();
        all.filter_map(|e| {
            let now = e.links.map(|l| last.links[l].mass);
            Some(vec![
                FormCell::from(e.name.clone()),
                FormCell::from(e.conductance_at(now)),
                FormCell::from(e.conductance_at(e.films?.flows)),
            ])
        })
        .collect()
    }

    /// The numbers over all moments.
    fn with_numbers(&self, mut out: FormValues) -> FormValues {
        let moments = || self.ran.moments.iter();
        let nodes = || moments().flat_map(|m| &m.nodes);
        let machines = || moments().flat_map(|m| m.links.iter().filter_map(|l| l.machine));
        let taken = |m: &Moment| -> f64 {
            let own = m.links.iter().filter_map(|l| l.machine);
            own.map(|w| w.power().max(0.0)).sum()
        };
        let mut put = |id: &str, v: Option<f64>| {
            if let Some(v) = v {
                out = std::mem::take(&mut out).number(id, v);
            }
        };
        put(
            "largest_pressure",
            highest(nodes().map(|n| n.pressure / MPA)),
        );
        put("lowest_pressure", lowest(nodes().map(|n| n.pressure / MPA)));
        put("hottest", highest(nodes().map(|n| n.temperature)));
        put("coldest", lowest(nodes().map(|n| n.temperature)));
        let flows = moments().flat_map(|m| &m.links);
        put("largest_flow", largest(flows.map(|l| l.mass)).map(f64::abs));
        if machines().next().is_some() {
            put("power_taken", highest(moments().map(taken)));
        }
        let speeds = moments().flat_map(|m| &m.shafts).map(|s| s.turns());
        put("largest_speed", highest(speeds));
        // While a wheel hardly turns its margin says nothing.
        let margins = machines().filter(|m| m.ratio > 1.05);
        put("surge_margin", lowest(margins.filter_map(|m| m.margin)));
        let pushed = self.has_thrust();
        let thrusts = moments().flat_map(|m| &m.shafts).map(|s| s.thrust);
        put("axial_thrust", largest(thrusts).filter(|_| pushed));
        put(
            "hottest_metal",
            highest(moments().flat_map(|m| m.bodies.iter().copied())),
        );
        let gaps = moments().flat_map(|m| m.links.iter().filter_map(|l| l.gap));
        put("smallest_gap", lowest(gaps).map(|g| 1000.0 * g));
        put("fastest_rod", self.fastest_rod());
        out
    }

    /// Does anything of the network push a shaft along its axis?
    pub fn has_thrust(&self) -> bool {
        let shafts = self.ran.moments.iter().flat_map(|m| &m.shafts);
        shafts.into_iter().any(|s| s.thrust != 0.0)
    }

    pub fn values(&self) -> FormValues {
        let mut out = self.with_numbers(FormValues::of(&NETWORK));
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        let tables = [
            ("points", self.point_rows()),
            ("boiling", self.boiling_rows()),
            ("rods", self.rod_rows()),
            ("flows", self.flow_rows()),
            ("machines", self.machine_rows()),
            ("shafts", self.shaft_rows()),
            ("exchangers", self.exchanger_rows()),
            ("exchanger_films", self.film_rows()),
            ("metal", self.metal_rows()),
            ("heat_paths", self.path_rows()),
            ("gases", self.gas_rows()),
            ("clearances", self.gap_rows()),
        ];
        for (id, rows) in tables.into_iter().filter(|t| !t.1.is_empty()) {
            out = out.table(id, rows);
        }
        for (id, lines) in self.charts() {
            out = out.chart(id, lines);
        }
        out
    }

    /// The verdict, the gravest first.
    fn said(&self) -> Vec<(Weight, String)> {
        let when = |time: f64| match self.is_course() {
            true => format!(" from {time:.4} s on"),
            false => String::new(),
        };
        let mut out = Vec::new();
        for w in self.ran.warnings(&self.asked.net) {
            out.push(match w {
                Warning::Surge { part, time } => (
                    Weight::Critical,
                    format!("{part} runs beyond its surge line{}", when(time)),
                ),
                Warning::Boils { node, time } => (
                    Weight::Critical,
                    format!("the liquid boils at {node}{}", when(time)),
                ),
                Warning::PumpsVapour { part, time } => (
                    Weight::Critical,
                    format!("{part} gets vapour with its liquid{}", when(time)),
                ),
                Warning::PressesLiquid { part, time } => (
                    Weight::Critical,
                    format!("{part} gets drops of liquid with its vapour{}", when(time)),
                ),
                Warning::AtEnd { part, time } => (
                    Weight::Warning,
                    format!("{part} comes to the end of its stroke{}", when(time)),
                ),
                Warning::Backwards { part, time } => (
                    Weight::Warning,
                    format!("{part} is run through backwards{}", when(time)),
                ),
                Warning::ShortOfAir { part, time } => (
                    Weight::Warning,
                    format!(
                        "some of the fuel of {part} finds no air to burn with{}",
                        when(time)
                    ),
                ),
                Warning::Rubs { part, time } => (
                    Weight::Critical,
                    format!(
                        "rotor and housing touch in {part}{}: its clearance is worn to what is left at least",
                        when(time)
                    ),
                ),
                Warning::Unheated { part, time } => (
                    Weight::Warning,
                    format!(
                        "too little flows through {part} to take its heat{}",
                        when(time)
                    ),
                ),
            });
        }
        if let Some(first) = self.ran.without.first() {
            out.push((
                Weight::Warning,
                format!(
                    "no steady state was found at {} of {} moments, the first at {first:.4} s",
                    self.ran.without.len(),
                    self.ran.without.len() + self.ran.moments.len()
                ),
            ));
        }
        if out.is_empty() {
            let text = match self.asked.run.how {
                How::Settled => "the network comes to rest within what its machines can do",
                How::Slowly => "a steady state was found at every moment",
                How::OverTime(_) => "the network was followed to the end",
            };
            out.push(match self.is_still() {
                true => good("what flows, turns or warms", 0.0, text),
                false => (Weight::Good, text.to_owned()),
            });
        }
        out
    }

    /// Does nothing flow, turn, slide or pass heat at any moment?
    fn is_still(&self) -> bool {
        /// kg/s: what the solver leaves over where nothing flows.
        const REST: f64 = 1e-12;
        self.ran.moments.iter().all(|m| {
            m.links.iter().all(|l| l.mass.abs() < REST)
                && m.shafts.iter().all(|s| s.turns() == 0.0)
                && (m.contacts.iter().chain(&m.exchangers)).all(|w| *w == 0.0)
                && m.movers.is_empty()
        })
    }

    pub fn notes(&self) -> Vec<String> {
        let mut out = self.asked.notes.clone();
        let burns = (self.asked.net.guests.iter()).any(|g| g.name.starts_with("burnt"));
        let nodes = self.ran.moments.iter().flat_map(|m| &m.nodes);
        // From here on a part of the gas falls apart and takes up heat.
        if burns && nodes.map(|n| n.temperature).fold(0.0, kangal_field::larger) > 1900.0 {
            out.push(
                "above some 1900 K burnt gas falls apart, which is not looked at: these temperatures are a little too high"
                    .to_owned(),
            );
        }
        if self.has_wet() {
            out.push(
                "the friction of liquid and vapour together is known to some 40 %: try another law for it, and pipes of more pieces"
                    .to_owned(),
            );
        }
        if self.fastest_rod().is_some() && !self.is_course() {
            out.push(
                "in a steady state cylinders are held where they start: look at them over time"
                    .to_owned(),
            );
        }
        if self.ran.steps > 0 {
            out.push(format!("{} steps in time", self.ran.steps));
        }
        out
    }
}

pub(super) fn turns(speed: f64) -> f64 {
    speed * 30.0 / std::f64::consts::PI
}
