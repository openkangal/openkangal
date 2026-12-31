// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a network is made of. Everything refers to nodes, links, shafts and
//! controllers by their place in these lists.

use crate::body::{Body, Contact, With};
use crate::control::Control;
use crate::curve::Curve;
use crate::exchange::Exchanger;
use crate::mixed::{Guest, Share};
use crate::mover::Mover;
use crate::part::{Part, Passage};
use crate::shaft::{Face, Motor, Shaft, Stream};
use crate::substance::Substance;

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    /// The fluids of its circuits.
    pub fluids: Vec<Substance>,
    /// Gases mixed into them, and where they come in.
    pub guests: Vec<Guest>,
    pub shares: Vec<Share>,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub shafts: Vec<Shaft>,
    pub motors: Vec<Motor>,
    pub controls: Vec<Control>,
    pub exchangers: Vec<Exchanger>,
    pub sources: Vec<Source>,
    pub faces: Vec<Face>,
    pub streams: Vec<Stream>,
    /// Metal that holds heat, and what it is warmed and cooled by.
    pub bodies: Vec<Body>,
    pub contacts: Vec<Contact>,
    /// Rods of cylinders and spools of valves.
    pub movers: Vec<Mover>,
    /// What closed circuits are filled with.
    pub charges: Vec<Charge>,
    /// Pressure around the network, Pa.
    pub ambient: f64,
    /// Does the fluid in the passages give under pressure? Its waves are
    /// then followed over time, which takes many short steps.
    pub waves: bool,
}

/// Where parts meet: one pressure and one temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    /// By its place in the fluids.
    pub fluid: usize,
    pub store: Store,
    /// Of a fluid that boils where the store says a pressure: the part of the mass that is
    /// vapour, 0 to 1. It then has its boiling temperature, whatever temperature is told.
    pub vapour: Option<f64>,
}

/// What a closed circuit holds. Settled, the pressure of the tank `node` becomes what this
/// mass gives it, instead of the one it starts with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    pub node: usize,
    /// kg in all tanks and passages of the circuit.
    pub mass: f64,
}

/// What a component takes out of a room that holds liquid and vapour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Draw {
    /// Both, as they are in it.
    #[default]
    Mixed,
    /// From below the level.
    Liquid,
    /// From above it.
    Vapour,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Store {
    /// A mere joint.
    None,
    /// An open end: the pressure is held, and what comes in has this
    /// temperature.
    Held { pressure: Curve, temperature: Curve },
    /// A room full of the fluid, m³, with its pressure and temperature at
    /// the start.
    Filled {
        volume: f64,
        pressure: f64,
        temperature: f64,
    },
    /// A liquid under a cushion of gas, such as an accumulator.
    Cushion {
        /// Of liquid and gas together, m³.
        volume: f64,
        /// Pressure of the gas when no liquid is in, Pa.
        filled_to: f64,
        /// Of the gas while it is pressed: 1 slowly, 1.4 quickly.
        exponent: f64,
        pressure: f64,
        temperature: f64,
    },
    /// An open tank: its surface, m², and the level over the joint, m.
    Surface {
        area: f64,
        level: f64,
        temperature: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub part: Part,
    /// What it takes at its two ends, where both phases stand apart.
    pub draws: [Draw; 2],
}

/// Mass that is put into a node, or taken from it, whatever the pressure.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    pub node: usize,
    /// kg/s over time; negative takes out.
    pub flow: Curve,
    /// K of what is put in.
    pub temperature: f64,
    /// The guest it is; none: the fluid of the circuit.
    pub guest: Option<usize>,
}

impl Network {
    pub fn new(fluid: Substance) -> Network {
        Network {
            fluids: vec![fluid],
            guests: Vec::new(),
            shares: Vec::new(),
            nodes: Vec::new(),
            links: Vec::new(),
            shafts: Vec::new(),
            motors: Vec::new(),
            controls: Vec::new(),
            exchangers: Vec::new(),
            sources: Vec::new(),
            faces: Vec::new(),
            streams: Vec::new(),
            bodies: Vec::new(),
            contacts: Vec::new(),
            movers: Vec::new(),
            charges: Vec::new(),
            ambient: 101_325.0,
            waves: false,
        }
    }

    /// Adds a node of the first fluid and says its place.
    pub fn node(&mut self, name: &str, store: Store) -> usize {
        self.nodes.push(Node {
            name: name.to_owned(),
            fluid: 0,
            store,
            vapour: None,
        });
        self.nodes.len() - 1
    }

    /// Adds an open end at a constant pressure and temperature.
    pub fn open_end(&mut self, name: &str, pressure: f64, temperature: f64) -> usize {
        self.node(
            name,
            Store::Held {
                pressure: Curve::constant(pressure),
                temperature: Curve::constant(temperature),
            },
        )
    }

    pub fn joint(&mut self, name: &str) -> usize {
        self.node(name, Store::None)
    }

    /// Says what end `end` (0 or 1) of `link` takes out of a room with both
    /// phases.
    pub fn draws(&mut self, link: usize, end: usize, what: Draw) {
        self.links[link].draws[end] = what;
    }

    /// Adds a link and says its place.
    pub fn link(&mut self, name: &str, from: usize, to: usize, part: Part) -> usize {
        self.links.push(Link {
            name: name.to_owned(),
            from,
            to,
            part,
            draws: [Draw::Mixed; 2],
        });
        self.links.len() - 1
    }

    /// Adds a passage as `pieces` one behind the other, so that waves can
    /// run along it, and says the place of the first piece.
    pub fn passage(
        &mut self,
        name: &str,
        from: usize,
        to: usize,
        passage: &Passage,
        pieces: usize,
    ) -> usize {
        let pieces = pieces.max(1);
        let n = pieces as f64;
        let part = Passage {
            length: passage.length / n,
            loss: passage.loss / n,
            rise: passage.rise / n,
            ..passage.clone()
        };
        let first = self.links.len();
        let fluid = self.nodes[from].fluid;
        let mut at = from;
        for k in 1..=pieces {
            let next = if k == pieces {
                to
            } else {
                let i = self.joint(&format!("{name} {k}/{pieces}"));
                self.nodes[i].fluid = fluid;
                i
            };
            let own = match pieces {
                1 => name.to_owned(),
                _ => format!("{name} {k}/{pieces}"),
            };
            self.link(&own, at, next, Part::Passage(part.clone()));
            at = next;
        }
        first
    }

    /// Everything that changes over time.
    pub(crate) fn courses(&self) -> Vec<&Curve> {
        let mut all = Vec::new();
        for n in &self.nodes {
            if let Store::Held {
                pressure,
                temperature,
            } = &n.store
            {
                all.extend([pressure, temperature]);
            }
        }
        all.extend(self.links.iter().flat_map(|l| l.part.courses()));
        all.extend(self.shafts.iter().filter_map(|s| s.held.as_ref()));
        all.extend(self.motors.iter().map(|m| &m.course));
        all.extend(self.controls.iter().map(|c| &c.target));
        all.extend(self.sources.iter().map(|s| &s.flow));
        all.extend(self.bodies.iter().map(|b| &b.made));
        all.extend(self.movers.iter().filter_map(|m| m.course()));
        all.extend(self.contacts.iter().filter_map(|c| match &c.with {
            With::Outside { temperature, .. } => Some(temperature),
            _ => None,
        }));
        all
    }
}

impl Store {
    /// Pressure and temperature at the start; none of a mere joint.
    pub(crate) fn start(&self, fluid: &Substance, ambient: f64) -> Option<(f64, f64)> {
        match self {
            Store::None => None,
            Store::Held {
                pressure,
                temperature,
            } => Some((pressure.at(0.0), temperature.at(0.0))),
            Store::Filled {
                pressure,
                temperature,
                ..
            }
            | Store::Cushion {
                pressure,
                temperature,
                ..
            } => Some((*pressure, *temperature)),
            Store::Surface {
                level, temperature, ..
            } => {
                let rho = fluid.density(ambient, *temperature);
                Some((ambient + rho * GRAVITY * level, *temperature))
            }
        }
    }

    /// The mass in it at pressure `p` and temperature `t`, kg; `None` for
    /// one that is held or holds nothing.
    pub(crate) fn mass(&self, fluid: &Substance, ambient: f64, p: f64, t: f64) -> Option<f64> {
        match self {
            Store::None | Store::Held { .. } => None,
            Store::Filled { volume, .. } => Some(volume * fluid.density(p, t)),
            Store::Cushion {
                volume,
                filled_to,
                exponent,
                ..
            } => {
                // Below its filling pressure the gas has all the room; a
                // little is left to give so that a pressure is found.
                let gas = if p > *filled_to {
                    (filled_to / p).powf(1.0 / exponent)
                } else {
                    1.0 + 1e-3 * (filled_to / p - 1.0)
                };
                Some(volume * (1.0 - gas) * fluid.density(p, t))
            }
            Store::Surface { area, .. } => Some(area * (p - ambient) / GRAVITY),
        }
    }
}

pub(crate) const GRAVITY: f64 = 9.806_65;
