// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a network. Each part of it adds its terms to a few
//! rows, always the same ones, so that the change of the equations with an
//! unknown is found from the parts that unknown touches.
//!
//! The balance of energy of a node is written against its own enthalpy:
//! only what flows in counts, and an unbalanced mass on the way to the
//! solution does not look like heat.

use super::layout::{Layout, SPEED};
use crate::control::Sense;
use crate::model::{Network, Store};
use crate::part::{Acting, Ends, Part, Through, Turn, BAR};
use crate::substance::Substance;

/// Heat that leaks along a link when nothing flows, W/K: far below anything
/// that counts, but it says the temperature of a dead end.
const LEAK: f64 = 1e-5;
/// J/(kg K) by which such a leak goes with the heat content of a fluid that may boil.
const PLAIN_HEAT: f64 = 2000.0;
/// kg/s, far above every flow: what holds a room with both phases as it is.
const KEPT: f64 = 1e6;
/// The same for what is mixed into a gas, kg/s.
const SEEP: f64 = 1e-8;

/// What time does to the equations.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stage<'a> {
    /// Nothing changes any more; tanks are held as they are.
    Still,
    /// A step of a time made up to come to rest: from here, so long.
    Creep { from: &'a [f64], step: f64 },
    /// A real step: `lead` times what is stored, less `past`, over `step` is
    /// the rate of change.
    Step {
        lead: f64,
        past: &'a [f64],
        step: f64,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Now<'a> {
    pub time: f64,
    pub stage: Stage<'a>,
}

impl Now<'_> {
    /// How fast what is stored in row `row` grows when it is `stored` now.
    pub(super) fn rate(&self, row: usize, stored: f64) -> f64 {
        match self.stage {
            Stage::Step { lead, past, step } => (lead * stored - past[row]) / step,
            _ => 0.0,
        }
    }

    pub(super) fn is_step(&self) -> bool {
        matches!(self.stage, Stage::Step { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Element {
    Node(usize),
    Link(usize),
    Shaft(usize),
    Motor(usize),
    Control(usize),
    Exchanger(usize),
    Source(usize),
    Body(usize),
    Contact(usize),
    Mover(usize),
    Charge(usize),
}

pub(super) type Terms = Vec<(usize, f64)>;

pub(crate) struct System<'a> {
    pub net: &'a Network,
    pub at: Layout,
    pub(super) elements: Vec<Element>,
    /// The elements each unknown touches.
    pub(super) touched: Vec<Vec<usize>>,
    /// The fluid of the passages at each node, m³, when it gives.
    volumes: Vec<f64>,
    /// The shares of the guests in what comes in at each node.
    pub(super) brought: Vec<Vec<f64>>,
    /// The rods that have a room at each node, and which side of them.
    pub(super) rooms_of: Vec<Vec<(usize, usize)>>,
    /// The nodes of the circuit of each charge.
    pub(super) charged: Vec<Vec<usize>>,
    /// Half of every passage that ends at a node, m³.
    pub(super) pipes: Vec<f64>,
}

impl<'a> System<'a> {
    pub fn new(net: &'a Network) -> System<'a> {
        let at = Layout::of(net);
        let mut elements: Vec<Element> = (0..net.nodes.len()).map(Element::Node).collect();
        elements.extend((0..net.links.len()).map(Element::Link));
        elements.extend((0..net.shafts.len()).map(Element::Shaft));
        elements.extend((0..net.motors.len()).map(Element::Motor));
        elements.extend((0..net.controls.len()).map(Element::Control));
        elements.extend((0..net.exchangers.len()).map(Element::Exchanger));
        elements.extend((0..net.sources.len()).map(Element::Source));
        elements.extend((0..net.bodies.len()).map(Element::Body));
        elements.extend((0..net.contacts.len()).map(Element::Contact));
        elements.extend((0..net.movers.len()).map(Element::Mover));
        elements.extend((0..net.charges.len()).map(Element::Charge));
        let brought = (0..net.nodes.len())
            .map(|n| super::fluids::brought(net, &at, n))
            .collect();
        let mut pipes = vec![0.0; net.nodes.len()];
        for l in &net.links {
            pipes[l.from] += 0.5 * l.part.volume();
            pipes[l.to] += 0.5 * l.part.volume();
        }
        let volumes = match net.waves {
            true => pipes.clone(),
            false => vec![0.0; net.nodes.len()],
        };
        let mut rooms_of = vec![Vec::new(); net.nodes.len()];
        for (m, mover) in net.movers.iter().enumerate() {
            let rooms = mover.rod().map_or([None; 2], |r| r.rooms);
            for (side, n) in rooms.into_iter().enumerate() {
                if let Some(n) = n {
                    rooms_of[n].push((m, side));
                }
            }
        }
        let circuits = match net.charges.is_empty() {
            true => Vec::new(),
            false => crate::check::circuits(net),
        };
        let of_charge = |c: &crate::model::Charge| {
            let own = circuits.iter().find(|g| g.contains(&c.node));
            own.cloned().unwrap_or_default()
        };
        let charged = net.charges.iter().map(of_charge).collect();
        let mut system = System {
            net,
            touched: vec![Vec::new(); at.size],
            at,
            elements,
            volumes,
            brought,
            rooms_of,
            charged,
            pipes,
        };
        for (e, element) in system.elements.iter().enumerate() {
            for unknown in system.unknowns(*element) {
                system.touched[unknown].push(e);
            }
        }
        system
    }

    /// The unknowns the terms of `e` depend on, each once.
    pub(super) fn unknowns(&self, e: Element) -> Vec<usize> {
        let at = &self.at;
        let of_node = |n: usize| {
            let first = at.shares[n];
            let shares = first..first + self.guests(n).len();
            [n, at.nodes + n].into_iter().chain(shares)
        };
        let out = |c: usize| at.controls + 2 * c + 1;
        let mut all: Vec<usize> = match e {
            Element::Node(n) => {
                let rods = self.rooms_of[n].iter().map(|(m, _)| at.movers + 2 * m);
                of_node(n).chain(at.outside[n]).chain(rods).collect()
            }
            Element::Link(l) => {
                let link = &self.net.links[l];
                let ends = of_node(link.from).chain(of_node(link.to));
                let own = std::iter::once(at.flows + l).chain(at.seconds[l]);
                let turned = match link.part.turn() {
                    Some(Turn::Shaft { shaft, .. }) => Some(at.shafts + shaft),
                    _ => None,
                };
                let told = link.part.control().map(out);
                let follows = link.part.follows().into_iter().flat_map(|f| {
                    let bodies = [f.rotor, f.housing].into_iter().flatten();
                    let turned = f.shaft.map(|s| at.shafts + s);
                    let first = at.bodies;
                    bodies.map(move |b| first + b).chain(turned)
                });
                let rooms = self.rooms_at(l).into_iter().flat_map(|(room, _, _)| {
                    let link = &self.net.links[room];
                    let ends = of_node(link.from).chain(of_node(link.to));
                    let turned = match link.part.turn() {
                        Some(Turn::Shaft { shaft, .. }) => Some(at.shafts + shaft),
                        _ => None,
                    };
                    ends.chain([at.flows + room]).chain(turned)
                });
                let spool = link.part.spool().map(|m| at.movers + 2 * m);
                ends.chain(own)
                    .chain(spool)
                    .chain(link.part.pilot())
                    .chain(turned)
                    .chain(told)
                    .chain(follows)
                    .chain(rooms)
                    .collect()
            }
            Element::Shaft(s) => vec![at.shafts + s],
            Element::Motor(m) => {
                let motor = &self.net.motors[m];
                let told = motor.control.map(out);
                std::iter::once(at.shafts + motor.shaft)
                    .chain(told)
                    .collect()
            }
            Element::Control(c) => {
                let [sensed, also] = match self.net.controls[c].senses {
                    Sense::Pressure(n) => [n, n],
                    Sense::Temperature(n) if self.may_boil(n).is_none() => [at.nodes + n; 2],
                    Sense::Temperature(n) | Sense::AboveBoiling(n) => [n, at.nodes + n],
                    Sense::Flow(l) => [at.flows + l; 2],
                    Sense::Speed(s) => [at.shafts + s; 2],
                };
                vec![sensed, also, out(c) - 1, out(c)]
            }
            Element::Exchanger(e) => {
                let of_link = |l: usize| {
                    let link = &self.net.links[l];
                    let ends = of_node(link.from).chain(of_node(link.to));
                    ends.chain([at.flows + l]).collect::<Vec<_>>()
                };
                let [a, b] = self.net.exchangers[e].links;
                let metal = self.net.exchangers[e].body.map(|b| at.bodies + b);
                let both = of_link(a).into_iter().chain(of_link(b));
                both.chain(metal).collect()
            }
            Element::Source(s) => of_node(self.net.sources[s].node).collect(),
            Element::Body(b) => vec![at.bodies + b],
            Element::Contact(c) => self.of_contact(c),
            Element::Mover(m) => self.of_mover(m),
            Element::Charge(c) => {
                let nodes = self.charged(c).iter();
                nodes.flat_map(|n| [*n, at.nodes + n]).collect()
            }
        };
        all.sort_unstable();
        all.dedup();
        all
    }

    pub fn ends(&self, x: &[f64], link: usize) -> Ends {
        let l = &self.net.links[link];
        let both = [l.from, l.to];
        if self.may_boil(l.from).is_some() && self.may_boil(l.to).is_some() {
            let of = [0, 1].map(|end| self.drawn(x, link, end));
            let t = [0, 1].map(|end| of[end].real().map_or(0.0, |r| r.at.temperature));
            return Ends {
                p: both.map(|n| self.at.pressure(x, n)),
                of,
                t,
            };
        }
        Ends {
            of: both.map(|n| self.fluid(x, n)),
            p: both.map(|n| self.at.pressure(x, n)),
            t: both.map(|n| self.temperature(x, n)),
        }
    }

    /// How fast the machine of `link` turns, rad/s.
    pub(super) fn turned(&self, x: &[f64], link: usize, time: f64) -> f64 {
        match self.net.links[link].part.turn() {
            Some(Turn::Shaft { shaft, ratio }) => self.at.speed(x, *shaft) * ratio,
            Some(Turn::At(course)) => course.at(time),
            None => 0.0,
        }
    }

    pub fn acting(&self, x: &[f64], link: usize, time: f64) -> Acting {
        let l = &self.net.links[link];
        let part = &l.part;
        Acting {
            time,
            speed: self.turned(x, link, time),
            signal: self.at.signal(x, part.control()),
            fresh: {
                let back = self.at.flow(x, link) < 0.0;
                let comes = if back { l.to } else { l.from };
                1.0 - self.shares(x, comes).iter().sum::<f64>()
            },
            gap: self.gap(x, link).map(|(open, _)| open),
            rooms: self.rooms(x, link, time),
            spool: part.spool().map_or(0.0, |m| self.moves(x, m).0),
            pilot: part.pilot().map_or(0.0, |n| self.at.pressure(x, n)),
        }
    }

    /// The clearance of a seal that follows the running state, m, and what
    /// it would be without wear.
    pub fn gap(&self, x: &[f64], link: usize) -> Option<(f64, f64)> {
        let Part::Labyrinth(seal) = &self.net.links[link].part else {
            return None;
        };
        let f = seal.follows.as_ref()?;
        let warm = |b: Option<usize>| b.map_or(f.cold, |b| self.at.metal(x, b));
        let speed = f.shaft.map_or(0.0, |s| self.at.speed(x, s));
        let own = f.gap(seal.clearance, [warm(f.rotor), warm(f.housing)], speed);
        Some((f.open(own), own))
    }

    pub fn through(&self, x: &[f64], link: usize, time: f64) -> Through {
        let part = &self.net.links[link].part;
        let second = self.at.seconds[link].map_or(0.0, |s| x[s]);
        let act = self.acting(x, link, time);
        part.through(&self.ends(x, link), self.at.flow(x, link), second, &act)
    }

    fn enthalpy(&self, x: &[f64], node: usize) -> f64 {
        if self.may_boil(node).is_some() {
            return self.at.heat(x, node);
        }
        let fluid = self.fluid(x, node);
        fluid.enthalpy(self.at.pressure(x, node), self.temperature(x, node))
    }

    /// Mass and energy stored at a node.
    pub fn stored_at(&self, x: &[f64], node: usize) -> (f64, f64) {
        let n = &self.net.nodes[node];
        let fluid = self.fluid(x, node);
        let p = self.at.pressure(x, node);
        let t = match fluid.real() {
            Some(r) => r.at.temperature,
            None => self.at.plain_temperature(x, node),
        };
        let tank = n.store.mass(&fluid, self.net.ambient, p, t).unwrap_or(0.0);
        let room = self.volumes[node] + self.opened(x, node);
        let mass = tank + room * fluid.density(p, t);
        (mass, mass * fluid.energy(t))
    }

    /// Does the fluid in the passages at `node` give?
    pub(super) fn stores(&self, node: usize) -> bool {
        self.volumes[node] > 0.0
    }

    /// Everything stored, each in the row whose equation it belongs to.
    pub(super) fn stored(&self, x: &[f64]) -> Vec<f64> {
        let mut s = vec![0.0; self.at.size];
        for n in 0..self.at.nodes {
            (s[n], s[self.at.nodes + n]) = self.stored_at(x, n);
            for (k, share) in self.shares(x, n).iter().enumerate() {
                s[self.at.shares[n] + k] = s[n] * share;
            }
        }
        for (l, link) in self.net.links.iter().enumerate() {
            s[self.at.flows + l] = link.part.inertia() / BAR * self.at.flow(x, l);
        }
        for (k, shaft) in self.net.shafts.iter().enumerate() {
            s[self.at.shafts + k] = shaft.inertia * self.at.speed(x, k);
        }
        for (b, body) in self.net.bodies.iter().enumerate() {
            s[self.at.bodies + b] = body.holds(self.at.metal(x, b));
        }
        for (c, control) in self.net.controls.iter().enumerate() {
            let kept = self.at.controls + 2 * c;
            s[kept] = control.reset.unwrap_or(0.0) * x[kept];
        }
        self.stored_moving(x, &mut s);
        s
    }

    /// The unknowns that cannot jump because something is stored.
    pub(super) fn slow(&self) -> Vec<bool> {
        let mut slow = vec![false; self.at.size];
        for (n, node) in self.net.nodes.iter().enumerate() {
            let holds = !matches!(node.store, Store::None | Store::Held { .. });
            let own = holds || (self.volumes[n] > 0.0 && node.store == Store::None);
            (slow[n], slow[self.at.nodes + n]) = (own, own);
            for k in 0..self.guests(n).len() {
                slow[self.at.shares[n] + k] = own;
            }
        }
        for b in 0..self.net.bodies.len() {
            slow[self.at.bodies + b] = true;
        }
        for (l, link) in self.net.links.iter().enumerate() {
            slow[self.at.flows + l] = link.part.inertia() > 0.0;
        }
        for (k, shaft) in self.net.shafts.iter().enumerate() {
            slow[self.at.shafts + k] = shaft.held.is_none();
        }
        for (c, control) in self.net.controls.iter().enumerate() {
            slow[self.at.controls + 2 * c] = control.reset.is_some();
        }
        slow[self.at.movers..].fill(true);
        slow
    }

    /// What the made-up time of [`Stage::Creep`] stores for one of each
    /// unknown.
    pub(super) fn made_up(&self) -> Vec<f64> {
        // As if about this much flowed, kg/s.
        const FLOW: f64 = 0.1;
        let mut d = vec![0.0; self.at.size];
        for n in 0..self.at.nodes {
            d[n] = FLOW;
            d[self.at.nodes + n] = match self.may_boil(n) {
                Some(_) => FLOW * super::layout::HEAT,
                None => FLOW * 1000.0 * super::layout::TEMPERATURE,
            };
            for k in 0..self.guests(n).len() {
                d[self.at.shares[n] + k] = FLOW;
            }
        }
        for (b, body) in self.net.bodies.iter().enumerate() {
            let heat = body.holds(body.start) - body.holds(body.start - 1.0);
            d[self.at.bodies + b] = heat * super::layout::TEMPERATURE;
        }
        for (l, link) in self.net.links.iter().enumerate() {
            let by_pressure = matches!(
                link.part,
                Part::Passage(_)
                    | Part::Heater(_)
                    | Part::Pump(_)
                    | Part::Compressor(_)
                    | Part::Cavity(_)
            );
            d[self.at.flows + l] = if by_pressure { 1.0 / FLOW } else { 0.0 };
        }
        for (k, shaft) in self.net.shafts.iter().enumerate() {
            let free = shaft.held.is_none();
            d[self.at.shafts + k] = if free { shaft.inertia * SPEED } else { 0.0 };
        }
        for (c, control) in self.net.controls.iter().enumerate() {
            d[self.at.controls + 2 * c] = control.reset.unwrap_or(0.0);
        }
        d
    }

    /// The terms of `e`, in rows that do not depend on `x`.
    pub(super) fn terms(&self, e: Element, x: &[f64], now: &Now, out: &mut Terms) {
        out.clear();
        match e {
            Element::Node(n) => self.of_node(n, x, now, out),
            Element::Link(l) => self.of_link(l, x, now, out),
            Element::Shaft(s) => {
                let shaft = &self.net.shafts[s];
                let (row, speed) = (self.at.shafts + s, self.at.speed(x, s));
                out.push(match &shaft.held {
                    Some(course) => (row, (course.at(now.time) - speed) / SPEED),
                    None => {
                        let gains = now.rate(row, shaft.inertia * speed);
                        (row, -gains - shaft.rubs(speed))
                    }
                });
            }
            Element::Motor(m) => {
                let motor = &self.net.motors[m];
                if self.net.shafts[motor.shaft].held.is_none() {
                    let speed = self.at.speed(x, motor.shaft);
                    let signal = self.at.signal(x, motor.control);
                    let torque = motor.drives(now.time, speed, signal);
                    out.push((self.at.shafts + motor.shaft, torque));
                }
            }
            Element::Control(c) => self.of_control(c, x, now, out),
            Element::Exchanger(e) => {
                let [from, into] = self.exchanged(e, x);
                let links = self.net.exchangers[e].links;
                for (l, heat) in links.into_iter().zip([-from, into]) {
                    self.warm_behind(l, x, heat, out);
                }
                if let Some(b) = self.net.exchangers[e].body {
                    out.push((self.at.bodies + b, from - into));
                }
            }
            Element::Source(s) => {
                let source = &self.net.sources[s];
                let flow = source.flow.at(now.time);
                let n = source.node;
                let fluid = match source.guest {
                    Some(g) => Substance::Gas(self.net.guests[g].gas),
                    None => self.net.fluids[self.net.nodes[n].fluid],
                };
                let brought = fluid.enthalpy(self.at.pressure(x, n), source.temperature);
                out.push((n, flow));
                for (k, g) in self.guests(n).iter().enumerate() {
                    let row = self.at.shares[n] + k;
                    let is_it = if source.guest == Some(*g) { 1.0 } else { 0.0 };
                    out.push((row, flow.max(0.0) * (is_it - x[row])));
                }
                let warms = flow.max(0.0) * (brought - self.enthalpy(x, n));
                out.push((self.at.nodes + n, warms));
            }
            Element::Body(b) => self.body_terms(b, x, now, out),
            Element::Contact(c) => self.contact_terms(c, x, now.time, out),
            Element::Mover(m) => self.mover_terms(m, x, now, out),
            Element::Charge(c) => self.charge_terms(c, x, now, out),
        }
    }

    /// W out of the first stream of exchanger `e` and into the second.
    pub fn exchanged(&self, e: usize, x: &[f64]) -> [f64; 2] {
        let exchanger = &self.net.exchangers[e];
        let stream = |l: usize| {
            let (ends, flow) = (self.ends(x, l), self.at.flow(x, l));
            let (_, t) = ends.from(flow);
            (t, flow.abs() * ends.stream(flow).cp(t))
        };
        let flows = exchanger.links.map(|l| self.at.flow(x, l));
        let boils = |l: usize| self.may_boil(self.net.links[l].from).is_some();
        if exchanger.links.iter().any(|l| boils(*l)) {
            let ends = exchanger.links.map(|l| self.ends(x, l));
            let of = [0, 1].map(|i| crate::exchange::Side {
                of: *ends[i].stream(flows[i]),
                t: ends[i].from(flows[i]).1,
                flow: flows[i].abs(),
            });
            let whole = exchanger.conductance_at(flows);
            return [crate::exchange::along(&of, whole, exchanger.arrangement); 2];
        }
        let [a, b] = exchanger.links.map(stream);
        match exchanger.body {
            Some(m) => {
                let metal = self.at.metal(x, m);
                exchanger.heat_past([a.0, b.0], [a.1, b.1], flows, metal)
            }
            None => [exchanger.heat([a.0, b.0], [a.1, b.1], flows); 2],
        }
    }

    /// Heat into the stream of link `l`: it arrives where the link ends.
    pub(super) fn warm_behind(&self, l: usize, x: &[f64], heat: f64, out: &mut Terms) {
        let link = &self.net.links[l];
        let forward = self.at.flow(x, l) >= 0.0;
        let part = |there: bool| if there { heat } else { 0.0 };
        out.push((self.at.nodes + link.from, part(!forward)));
        out.push((self.at.nodes + link.to, part(forward)));
    }

    fn of_node(&self, n: usize, x: &[f64], now: &Now, out: &mut Terms) {
        let node = &self.net.nodes[n];
        let (row, warm) = (n, self.at.nodes + n);
        let (mass, energy) = self.stored_at(x, n);
        let (more, warmer) = (now.rate(row, mass), now.rate(warm, energy));
        let own = self.enthalpy(x, n);
        let shares = self.shares(x, n);
        // Of each guest: what is stored grows by it.
        for (k, y) in shares.iter().enumerate() {
            let row = self.at.shares[n] + k;
            out.push((row, y * more - now.rate(row, mass * y)));
        }
        let Some(outside) = self.at.outside[n] else {
            out.push((row, -more));
            out.push((warm, own * more - warmer));
            return;
        };
        let comes = x[outside];
        let held = match &node.store {
            Store::Held {
                pressure,
                temperature,
            } => Some((pressure.at(now.time), temperature.at(now.time))),
            _ if now.is_step() => None,
            _ => self.starts(n),
        };
        let Some((p, t)) = held else {
            // A tank left to itself: nothing comes from outside.
            out.push((row, comes - more));
            out.push((warm, own * more - warmer));
            out.push((outside, -comes));
            return;
        };
        let here = self.at.pressure(x, n);
        out.push((row, comes - more));
        let from = self.brought(n);
        for (k, (there, y)) in from.iter().zip(shares).enumerate() {
            out.push((self.at.shares[n] + k, (comes.max(0.0) + SEEP) * (there - y)));
        }
        let there = self.brings(n, here, t);
        let brings = comes.max(0.0) * (there - own);
        let leaks = match self.may_boil(n) {
            Some(_) => LEAK * (there - own) / PLAIN_HEAT,
            None => LEAK * (t - self.temperature(x, n)),
        };
        out.push((warm, brings + leaks + own * more - warmer));
        // A room with both phases may give off one of them alone, which nothing would make
        // up for: while the network settles it stays as it is, as tanks do.
        let kept = !now.is_step() && node.vapour.is_some() && self.charge_at(n).is_none();
        if kept && matches!(node.store, Store::Filled { .. }) {
            out.push((warm, KEPT * (there - own)));
        }
        // A charge says the pressure instead: see `charge_terms`.
        if now.is_step() || self.charge_at(n).is_none() {
            out.push((outside, (p - here) / BAR));
        }
    }

    fn of_link(&self, l: usize, x: &[f64], now: &Now, out: &mut Terms) {
        let link = &self.net.links[l];
        let flow = self.at.flow(x, l);
        let does = self.through(x, l, now.time);
        let row = self.at.flows + l;
        let gains = now.rate(row, link.part.inertia() / BAR * flow);
        out.push((row, does.balance - gains));
        if let Some(second) = self.at.seconds[l] {
            out.push((second, does.second));
        }
        let (a, b) = (link.from, link.to);
        out.push((a, -flow));
        out.push((b, flow + does.added));
        // Only the end the flow arrives at notices what it brings.
        let [own_a, own_b] = [a, b].map(|n| self.enthalpy(x, n));
        // What leaves a room with both phases may be one of them alone.
        let takes = |end: usize, own: f64| match link.draws[end] {
            crate::model::Draw::Mixed => own,
            _ => self.drawn(x, l, end).real().map_or(own, |r| r.at.enthalpy),
        };
        let (ha, hb) = (takes(0, own_a), takes(1, own_b));
        let (warm_a, warm_b) = (self.at.nodes + a, self.at.nodes + b);
        let stirred = does.stirred;
        // What is stirred to and fro takes the heat of the part to both.
        let there = match stirred > 0.0 {
            true => 0.5 + 0.5 * flow / (flow.abs() + stirred),
            false => f64::from(u8::from(flow >= 0.0)),
        };
        let arrives = [
            flow.min(0.0) * (own_a - hb) - flow.max(0.0) * (ha - own_a) + (1.0 - there) * does.heat,
            flow.max(0.0) * (ha - own_b) + flow.min(0.0) * (hb - own_b) + there * does.heat,
        ];
        let falls = match self.may_boil(a) {
            Some(_) => (own_a - own_b) / PLAIN_HEAT,
            None => self.temperature(x, a) - self.temperature(x, b),
        };
        let carries = match stirred > 0.0 {
            true => {
                let warm = self.temperature(x, a).max(self.temperature(x, b));
                stirred * self.fluid(x, a).cp(warm)
            }
            false => 0.0,
        };
        let leaks = (LEAK + carries) * falls;
        if stirred > 0.0 {
            self.stir_outside([a, b], x, now, [stirred, carries], out);
        }
        out.push((warm_a, arrives[0] - leaks));
        // What joins comes with the enthalpy everything is counted from.
        out.push((warm_b, arrives[1] + leaks - does.added * own_b));
        let made = link.part.burning();
        let (ya, yb) = (self.shares(x, a), self.shares(x, b));
        for (k, g) in self.guests(a).iter().enumerate() {
            let step = ya[k] - yb[k];
            let own = if made.is_some_and(|m| m.guest == *g) {
                does.made
            } else {
                0.0
            };
            let seeps = (SEEP + stirred) * step;
            let to_a = -flow.min(0.0) * -step - seeps;
            let to_b = flow.max(0.0) * step + seeps + own - does.added * yb[k];
            out.push((self.at.shares[a] + k, to_a));
            out.push((self.at.shares[b] + k, to_b));
        }
        if let Some(Turn::Shaft { shaft, ratio }) = link.part.turn() {
            let s = &self.net.shafts[*shaft];
            if s.held.is_none() {
                out.push((
                    self.at.shafts + shaft,
                    -on_shaft(does.torque, *ratio, s.passed),
                ));
            }
        }
    }

    /// What is stirred to an open end mixes with what is there outside:
    /// `stirred` kg/s that take `carries` W for a kelvin.
    fn stir_outside(
        &self,
        ends: [usize; 2],
        x: &[f64],
        now: &Now,
        [stirred, carries]: [f64; 2],
        out: &mut Terms,
    ) {
        for n in ends {
            let there = match &self.net.nodes[n].store {
                Store::Held { temperature, .. } => Some(temperature.at(now.time)),
                _ if now.is_step() => None,
                _ => self.starts(n).map(|s| s.1),
            };
            let Some(t) = there else { continue };
            let own = self.temperature(x, n);
            out.push((self.at.nodes + n, carries * (t - own)));
            let shares = self.brought(n).iter().zip(self.shares(x, n));
            for (k, (there, y)) in shares.enumerate() {
                out.push((self.at.shares[n] + k, stirred * (there - y)));
            }
        }
    }

    fn of_control(&self, c: usize, x: &[f64], now: &Now, out: &mut Terms) {
        let control = &self.net.controls[c];
        let kept = self.at.controls + 2 * c;
        let output = kept + 1;
        let value = self.sensed(c, x);
        let wanted = control.wanted(now.time, value, x[kept]);
        out.push((output, wanted.clamp(0.0, 1.0) - x[output]));
        out.push(match control.reset {
            // Where the output is at its limit the kept part goes there too
            // instead of running away.
            Some(reset) => {
                let error = wanted - x[kept];
                let grows = error + (x[output] - wanted);
                (kept, grows - now.rate(kept, reset * x[kept]))
            }
            None => (kept, 0.5 - x[kept]),
        });
    }

    pub fn sensed(&self, c: usize, x: &[f64]) -> f64 {
        match self.net.controls[c].senses {
            Sense::Pressure(n) => self.at.pressure(x, n),
            Sense::Temperature(n) => self.temperature(x, n),
            Sense::AboveBoiling(n) => {
                let fluid = self.fluid(x, n);
                fluid.real().map_or(0.0, |r| r.at.above_boiling())
            }
            Sense::Flow(l) => self.at.flow(x, l),
            Sense::Speed(s) => self.at.speed(x, s),
        }
    }
}

/// The torque a machine takes, as its shaft notices it: through a gear, and
/// less what is lost when it drives.
pub(crate) fn on_shaft(torque: f64, ratio: f64, passed: f64) -> f64 {
    torque * ratio * if torque < 0.0 { passed } else { 1.0 }
}
