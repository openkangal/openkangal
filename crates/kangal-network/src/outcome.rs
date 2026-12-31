// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a network does at the moments kept, read from its unknowns, and
//! what is to be watched.

use crate::model::Network;
use crate::mover::Moved;
use crate::part::{Ends, Part, Turn};
use crate::solve::{on_shaft, System};
use std::f64::consts::PI;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// One of a settled network, else by rising time.
    pub moments: Vec<Moment>,
    /// Moments at which no steady state was found.
    pub without: Vec<f64>,
    /// Steps in time.
    pub steps: usize,
}

/// Everything at one moment; the lists are those of the network.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    /// s.
    pub time: f64,
    pub nodes: Vec<Place>,
    pub links: Vec<Flow>,
    pub shafts: Vec<Turning>,
    /// Outputs, 0 to 1.
    pub controls: Vec<f64>,
    /// W from the first to the second stream.
    pub exchangers: Vec<f64>,
    /// K of every body, and W every contact takes out of its body.
    pub bodies: Vec<f64>,
    pub contacts: Vec<f64>,
    /// At every node the share of every guest, 0 to 1.
    pub shares: Vec<Vec<f64>>,
    /// Of every rod and spool.
    pub movers: Vec<Moved>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// Pa.
    pub pressure: f64,
    /// K.
    pub temperature: f64,
    /// What comes in at an open end, kg/s.
    pub outside: f64,
    /// kg.
    pub mass: f64,
    /// A liquid boils there that is taken for one that does not.
    pub boils: bool,
    /// J/kg, and the part of the mass that is vapour, of a fluid that may boil.
    pub enthalpy: f64,
    pub vapour: Option<f64>,
    /// K above its boiling point.
    pub above: Option<f64>,
    /// Such a fluid is beyond what is known of it.
    pub unknown: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    /// kg/s, from the first end to the second.
    pub mass: f64,
    /// Heat into the stream, work of a machine included, W.
    pub heat: f64,
    /// kg/s that joins it, such as fuel.
    pub added: f64,
    /// Mean speed, m/s, and Reynolds number in a passage.
    pub speed: Option<f64>,
    pub reynolds: Option<f64>,
    /// N: the push of the jet of a hole or nozzle.
    pub jet: Option<f64>,
    /// The speed of sound is reached.
    pub choked: bool,
    /// Clearance of a seal that follows the running state, m; what it would
    /// be if it could not wear.
    pub gap: Option<f64>,
    pub without_wear: Option<f64>,
    /// The part of the fuel of a burner that finds air.
    pub fed: Option<f64>,
    pub machine: Option<Machine>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Machine {
    /// rad/s.
    pub speed: f64,
    /// N·m it takes; negative when it drives.
    pub torque: f64,
    /// Pressure behind over before of what drives the flow, before over
    /// behind of a turbine.
    pub ratio: f64,
    /// 0 when it is not doing its work.
    pub efficiency: f64,
    /// Surge margin of a compressor.
    pub margin: Option<f64>,
    /// N on its disc, of the room beside one.
    pub thrust: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turning {
    /// rad/s.
    pub speed: f64,
    /// N·m of all that drives it, and of all that brakes it.
    pub driven: f64,
    pub braked: f64,
    /// N along the axis from the faces and discs on it: what its bearing
    /// has to carry.
    pub thrust: f64,
}

/// Something to be told about a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    /// A compressor runs beyond its surge line.
    Surge { part: String, time: f64 },
    /// A liquid boils.
    Boils { node: String, time: f64 },
    /// A pump, fan or compressor is run through backwards.
    Backwards { part: String, time: f64 },
    /// A heater had not enough flow to take its heat.
    Unheated { part: String, time: f64 },
    /// Some of the fuel finds no air to burn with.
    ShortOfAir { part: String, time: f64 },
    /// A pump gets vapour with its liquid.
    PumpsVapour { part: String, time: f64 },
    /// A compressor gets drops with its vapour.
    PressesLiquid { part: String, time: f64 },
    /// A rod comes to the end of its stroke.
    AtEnd { part: String, time: f64 },
    /// Rotor and housing touch.
    Rubs { part: String, time: f64 },
}

fn machine(s: &System, x: &[f64], l: usize, time: f64, mass: f64, torque: f64) -> Option<Machine> {
    let part = &s.net.links[l].part;
    part.turn()?;
    let act = s.acting(x, l, time);
    let ends = s.ends(x, l);
    let ratio = ends.p[1] / ends.p[0];
    let power = torque * act.speed;
    let done = |ideal: f64, real: f64| {
        let sound = ideal > 0.0 && real > 0.0;
        if sound {
            (ideal / real).min(1.0)
        } else {
            0.0
        }
    };
    let of = &ends.of[0];
    let gamma = of.gamma(ends.t[0]);
    let exponent = (gamma - 1.0) / gamma;
    let hot = of.cp(ends.t[0]) * ends.t[0];
    let plain = Machine {
        speed: act.speed,
        torque,
        ratio,
        ..Machine::default()
    };
    Some(match part {
        Part::Pump(_) => {
            let gained = (ends.p[1] - ends.p[0]) / ends.density(0) * mass;
            Machine {
                efficiency: done(gained, power),
                ..plain
            }
        }
        Part::Compressor(c) => {
            let ideal = hot * (ratio.powf(exponent) - 1.0) * mass;
            let speed = c.map.corrected(of, ends.p[0], ends.t[0], act.speed).speed;
            let along = s.at.seconds[l].map_or(0.0, |i| x[i]);
            Machine {
                efficiency: done(ideal, power),
                margin: Some(c.map.surge_margin(speed, along)),
                ..plain
            }
        }
        Part::Turbine(_) => {
            let ideal = hot * (1.0 - ratio.powf(exponent)) * mass;
            Machine {
                ratio: 1.0 / ratio,
                efficiency: done(-power, ideal),
                ..plain
            }
        }
        Part::Displacer(_) => Machine {
            efficiency: done(crate::part::ideal(&ends) * mass, power),
            ..plain
        },
        Part::Expander(_) => Machine {
            ratio: 1.0 / ratio,
            efficiency: done(-power, -crate::part::ideal(&ends) * mass),
            ..plain
        },
        Part::Geared(_) => {
            // A pump by what the pressure gains, a motor by what it gives.
            let gained = (ends.p[1] - ends.p[0]) / ends.density(0) * mass;
            let efficiency = match power >= 0.0 {
                true => done(gained, power),
                false => done(-power, -gained),
            };
            Machine {
                efficiency,
                ..plain
            }
        }
        Part::Cavity(c) => {
            let swirl = c.swirl(&ends, mass, act.speed);
            Machine {
                thrust: Some(c.thrust(&ends, &swirl, s.net.ambient)),
                ..plain
            }
        }
        _ => plain,
    })
}

fn flow(s: &System, x: &[f64], l: usize, time: f64) -> Flow {
    let part = &s.net.links[l].part;
    let mass = s.at.flow(x, l);
    let does = s.through(x, l, time);
    let ends = s.ends(x, l);
    let mut out = Flow {
        mass,
        heat: does.heat,
        added: does.added,
        machine: machine(s, x, l, time, mass, does.torque),
        ..Flow::default()
    };
    let passage = match part {
        Part::Passage(p) => Some(p),
        Part::Heater(h) => Some(&h.passage),
        _ => None,
    };
    if let Some(p) = passage {
        // At the end with the lower pressure, where a gas is fastest.
        let end = usize::from(ends.p[1] < ends.p[0]);
        let speed = mass / (ends.density(end) * p.area);
        out.speed = Some(speed);
        out.reynolds = Some(p.reynolds(&ends, mass));
        out.choked = ends.of[end].is_gas() && speed.abs() > 0.95 * sound(&ends, end)
            || p.is_choked(&ends, mass);
    }
    match part {
        Part::Restriction(r) => {
            let (force, choked) = crate::part::jet_force(&ends, mass, r.jet);
            (out.jet, out.choked) = (Some(force), choked);
        }
        Part::Labyrinth(seal) => {
            let gap = s.gap(x, l);
            (out.gap, out.without_wear) = (gap.map(|g| g.0), gap.map(|g| g.1));
            out.choked = seal.at(out.gap).leak(&ends).1;
        }
        Part::Heater(h) if h.burning().is_some() => {
            let act = s.acting(x, l, time);
            let (_, fuel) = h.wanted(&act);
            out.fed = Some(h.fed(mass, fuel, act.fresh));
        }
        Part::Turbine(t) => {
            // On the flat end of its map.
            let ratio = ends.p[0] / ends.p[1];
            out.choked = ratio >= t.map.limit().0;
        }
        _ => {}
    }
    out
}

/// Speed of sound at one end; the velocity there is that of the total state,
/// a little too low.
fn sound(ends: &Ends, i: usize) -> f64 {
    match &ends.of[i] {
        crate::Substance::Gas(g) => (g.gamma(ends.t[i]) * g.r * ends.t[i]).sqrt(),
        crate::Substance::Liquid(_) | crate::Substance::Real(_) => f64::INFINITY,
    }
}

fn turning(s: &System, x: &[f64], links: &[Flow], k: usize, time: f64) -> Turning {
    let net = s.net;
    let shaft = &net.shafts[k];
    let speed = s.at.speed(x, k);
    let mut out = Turning {
        speed,
        ..Turning::default()
    };
    let mut add = |drives: f64| {
        if drives >= 0.0 {
            out.driven += drives;
        } else {
            out.braked -= drives;
        }
    };
    add(-shaft.rubs(speed));
    let mut thrust = 0.0;
    for (link, flow) in net.links.iter().zip(links) {
        let (Some(Turn::Shaft { shaft: at, ratio }), Some(m)) = (link.part.turn(), &flow.machine)
        else {
            continue;
        };
        if *at == k {
            add(-on_shaft(m.torque, *ratio, shaft.passed));
            thrust += m.thrust.unwrap_or(0.0);
        }
    }
    for m in net.motors.iter().filter(|m| m.shaft == k) {
        add(m.drives(time, speed, s.at.signal(x, m.control)));
    }
    for f in net.faces.iter().filter(|f| f.shaft == k) {
        thrust += f.push(f.nodes.map(|n| s.at.pressure(x, n)), net.ambient);
    }
    for f in net.streams.iter().filter(|f| f.shaft == k) {
        let (p, t) = (s.at.pressure(x, f.node), s.temperature(x, f.node));
        thrust += f.push(&s.fluid(x, f.node), p, t, links[f.link].mass, net.ambient);
    }
    out.thrust = thrust;
    out
}

/// The network at `time`.
pub(crate) fn read(s: &System, x: &[f64], time: f64) -> Moment {
    let net = s.net;
    let node = |n: usize| {
        let (pressure, temperature) = (s.at.pressure(x, n), s.temperature(x, n));
        let fluid = s.fluid(x, n);
        Place {
            pressure,
            temperature,
            outside: s.at.outside[n].map_or(0.0, |o| x[o]),
            mass: s.stored_at(x, n).0,
            boils: fluid
                .boils_below(temperature)
                .is_some_and(|least| pressure < least),
            enthalpy: fluid.enthalpy(pressure, temperature),
            vapour: fluid.real().map(|r| r.at.vapour),
            above: fluid.real().map(|r| r.at.above_boiling()),
            unknown: fluid.real().is_some_and(|r| !r.at.inside),
        }
    };
    let links: Vec<Flow> = (0..net.links.len()).map(|l| flow(s, x, l, time)).collect();
    Moment {
        time,
        nodes: (0..net.nodes.len()).map(node).collect(),
        shafts: (0..net.shafts.len())
            .map(|k| turning(s, x, &links, k, time))
            .collect(),
        links,
        controls: (0..net.controls.len())
            .map(|c| s.at.signal(x, Some(c)))
            .collect(),
        exchangers: (0..net.exchangers.len())
            .map(|e| s.exchanged(e, x)[1])
            .collect(),
        bodies: (0..net.bodies.len()).map(|b| s.at.metal(x, b)).collect(),
        contacts: (0..net.contacts.len())
            .map(|c| s.given_off(c, x, time))
            .collect(),
        shares: (0..net.nodes.len()).map(|n| s.all_shares(x, n)).collect(),
        movers: (0..net.movers.len()).map(|m| s.moved(x, m)).collect(),
    }
}

impl Machine {
    /// W it takes; negative when it drives.
    pub fn power(&self) -> f64 {
        self.torque * self.speed
    }
}

impl Turning {
    /// W that something outside has to bring to keep the speed; negative is
    /// what the shaft gives.
    pub fn wanted(&self) -> f64 {
        (self.braked - self.driven) * self.speed
    }

    /// Turns in a minute.
    pub fn turns(&self) -> f64 {
        self.speed * 30.0 / PI
    }
}

impl Outcome {
    /// What is to be told, each once with the time it first happens.
    pub fn warnings(&self, net: &Network) -> Vec<Warning> {
        let first = |holds: &dyn Fn(&Moment) -> bool| {
            self.moments.iter().find(|m| holds(m)).map(|m| m.time)
        };
        let mut out = Vec::new();
        for (l, link) in net.links.iter().enumerate() {
            let part = || link.name.clone();
            let beyond = |m: &Moment| {
                let machine = m.links[l].machine;
                // A wheel that hardly turns has no surge line to speak of.
                machine.is_some_and(|w| w.margin.is_some_and(|v| v < 0.0) && w.ratio > 1.05)
            };
            if let Some(time) = first(&beyond) {
                out.push(Warning::Surge { part: part(), time });
            }
            let drives = matches!(link.part, Part::Pump(_) | Part::Compressor(_));
            let back = |m: &Moment| m.links[l].mass < -1e-6;
            if let Some(time) = first(&back).filter(|_| drives) {
                out.push(Warning::Backwards { part: part(), time });
            }
            // More than a trace of the other phase in what a machine draws.
            let gets = |m: &Moment, wrong: fn(f64) -> bool| {
                let x = m.nodes[link.from].vapour.filter(|_| m.links[l].mass > 1e-6);
                let drawn = match link.draws[0] {
                    crate::Draw::Mixed => x,
                    crate::Draw::Liquid => x.map(|x| if x < 1.0 { 0.0 } else { x }),
                    crate::Draw::Vapour => x.map(|x| if x > 0.0 { 1.0 } else { x }),
                };
                drawn.is_some_and(wrong)
            };
            if matches!(link.part, Part::Pump(_) | Part::Geared(_)) {
                if let Some(time) = first(&|m| gets(m, |x| x > 1e-3)) {
                    out.push(Warning::PumpsVapour { part: part(), time });
                }
            }
            if matches!(link.part, Part::Displacer(_)) {
                if let Some(time) = first(&|m| gets(m, |x| x < 0.999)) {
                    out.push(Warning::PressesLiquid { part: part(), time });
                }
            }
            if let Part::Heater(h) = &link.part {
                let cold = |m: &Moment| {
                    let signal = h.control.map_or(1.0, |c| m.controls[c]);
                    let act = crate::part::Acting {
                        time: m.time,
                        signal,
                        ..crate::part::Acting::QUIET
                    };
                    let (wanted, _) = h.wanted(&act);
                    let wanted = wanted * m.links[l].fed.unwrap_or(1.0);
                    // The wall may give or take some as well.
                    h.passage.wall.is_none() && wanted > 1.01 * m.links[l].heat.max(0.0) + 1.0
                };
                if let Some(time) = first(&cold) {
                    out.push(Warning::Unheated { part: part(), time });
                }
                let short = |m: &Moment| m.links[l].fed.is_some_and(|f| f < 0.999);
                if let Some(time) = first(&short) {
                    out.push(Warning::ShortOfAir { part: part(), time });
                }
            }
        }
        for (l, link) in net.links.iter().enumerate() {
            let Some(least) = link.part.follows().map(|f| f.least) else {
                continue;
            };
            let touches = |m: &Moment| m.links[l].without_wear.is_some_and(|g| g < least);
            if let Some(time) = first(&touches) {
                let part = link.name.clone();
                out.push(Warning::Rubs { part, time });
            }
        }
        for (i, mover) in net.movers.iter().enumerate() {
            if mover.rod().is_none() {
                continue;
            }
            // Where it starts it may well stand at one.
            let begins = self.moments.first().is_some_and(|m| m.movers[i].at_end);
            let mut left = !begins;
            let comes = self.moments.iter().find(|m| {
                left |= !m.movers[i].at_end;
                left && m.movers[i].at_end
            });
            if let Some(m) = comes {
                let (part, time) = (mover.name.clone(), m.time);
                out.push(Warning::AtEnd { part, time });
            }
        }
        for (n, node) in net.nodes.iter().enumerate() {
            if let Some(time) = first(&|m| m.nodes[n].boils) {
                let node = node.name.clone();
                out.push(Warning::Boils { node, time });
            }
        }
        out
    }
}

impl Network {
    /// The fluid at `node` as it was at a moment of its outcome.
    pub fn fluid_at(&self, node: usize, m: &Moment) -> crate::Substance {
        let own = self.fluids[self.nodes[node].fluid];
        match own {
            crate::Substance::Gas(g) if !self.guests.is_empty() => {
                let guests = self.guests.iter().map(|i| i.gas);
                crate::Substance::Gas(g.with(guests.zip(m.shares[node].iter().copied())))
            }
            crate::Substance::Real(r) => {
                let at = &m.nodes[node];
                crate::Substance::Real(r.with(at.pressure, at.enthalpy))
            }
            _ => own,
        }
    }
}
