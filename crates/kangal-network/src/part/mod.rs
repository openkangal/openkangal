// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands between two nodes. Every part answers the same question:
//! with these pressures and temperatures at its ends and this flow, how far
//! is it from being in balance, and what does it do to the flow and to its
//! shaft?

mod cavity;
mod heater;
mod holes;
mod oil;
mod passage;
mod restriction;
mod seal;
mod stages;
mod turning;
mod wet;

pub use cavity::{Cavity, Swirl};
pub use heater::{Burning, Heater, Warmth};
pub use holes::{discharge, Holes};
pub use oil::{Geared, Metered};
pub use passage::{Passage, Wall};
pub(crate) use restriction::jet_force;
pub use restriction::{Edge, Pilot, Relief, Restriction};
pub use seal::{stretch_of_disc, Follow, Labyrinth, Leak};
pub(crate) use stages::ideal;
pub use stages::{Displacer, Expander};
pub use turning::{CompressorPart, PumpPart, TurbinePart};
pub(crate) use wet::stands;
pub use wet::TwoPhase;

use crate::curve::Curve;
use crate::substance::Substance;

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Passage(Passage),
    Restriction(Restriction),
    Labyrinth(Labyrinth),
    Pump(PumpPart),
    Compressor(CompressorPart),
    Turbine(TurbinePart),
    Heater(Heater),
    /// The room beside a disc, from its inner to its outer edge.
    Cavity(Cavity),
    /// Holes that turn.
    Holes(Holes),
    /// A compressor by the volume it sweeps.
    Displacer(Displacer),
    /// A steam turbine as nozzle and wheel.
    Expander(Expander),
    /// A pump or motor of oil hydraulics.
    Geared(Geared),
    /// A valve that keeps a flow.
    Metered(Metered),
}

/// What turns a machine.
#[derive(Clone, Debug, PartialEq)]
pub enum Turn {
    /// A shaft by its place, and the turns of the machine for one of it.
    Shaft { shaft: usize, ratio: f64 },
    /// Something outside the network, at a speed over time, rad/s.
    At(Curve),
}

/// The state around a part: at its first and its second node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ends {
    /// The fluid at each: gases can be mixed differently.
    pub of: [Substance; 2],
    pub p: [f64; 2],
    pub t: [f64; 2],
}

impl Ends {
    /// Pressure and temperature the flow comes from.
    pub fn from(&self, flow: f64) -> (f64, f64) {
        let i = usize::from(flow < 0.0);
        (self.p[i], self.t[i])
    }

    /// The fluid that flows.
    pub fn stream(&self, flow: f64) -> &Substance {
        &self.of[usize::from(flow < 0.0)]
    }

    /// The end with the higher pressure and the other one.
    pub fn downhill(&self) -> (usize, usize) {
        if self.p[0] >= self.p[1] {
            (0, 1)
        } else {
            (1, 0)
        }
    }

    pub fn density(&self, i: usize) -> f64 {
        self.of[i].density(self.p[i], self.t[i])
    }
}

/// What acts on a part besides its ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Acting {
    pub time: f64,
    /// Speed of the machine, rad/s.
    pub speed: f64,
    /// What its controller says, 0 to 1; 1 without one.
    pub signal: f64,
    /// The part of the stream that is the gas of its circuit and none that
    /// was mixed into it: what a flame can take.
    pub fresh: f64,
    /// Of a seal whose clearance follows the running state, m.
    pub gap: Option<f64>,
    /// Of turning holes: how fast the fluid turns, rad/s, at the ends that
    /// are the edge of a room beside a disc, whose pressure is that at the
    /// wall.
    pub rooms: [Option<f64>; 2],
    /// Where the spool that opens it is, -1 to 1.
    pub spool: f64,
    /// The pressure at the third node a valve listens to, Pa.
    pub pilot: f64,
}

impl Acting {
    /// Nothing acts: every other state is told from it.
    pub const QUIET: Acting = Acting {
        time: 0.0,
        speed: 0.0,
        signal: 1.0,
        fresh: 1.0,
        gap: None,
        rooms: [None; 2],
        spool: 0.0,
        pilot: 0.0,
    };
}

/// What a part says at a flow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Through {
    /// Zero when the flow fits the pressures. It falls when the flow grows.
    pub balance: f64,
    /// Zero when the second unknown of the part fits; only a compressor has
    /// one: the place on its map.
    pub second: f64,
    /// Into the stream, W.
    pub heat: f64,
    /// Mass that joins it, kg/s, such as fuel.
    pub added: f64,
    /// Of the gas a flame leaves, kg/s.
    pub made: f64,
    /// What the part takes from its shaft, N·m; negative when it drives.
    pub torque: f64,
    /// Fluid that goes to and fro between the ends besides the flow, kg/s.
    pub stirred: f64,
}

/// The fluid that is moved inside a pump, a fan or a compressor: a column
/// so many times as long as the root of its area. Assumed; it only decides
/// how quickly a flow breaks down or comes back.
const DUCT: f64 = 5.0;

/// Pressure balances are counted in bar.
pub(crate) const BAR: f64 = 1e5;

/// The root of `x` with its sign, straight within `still` of zero, where a
/// root would rise without a limit.
pub(crate) fn soft_root(x: f64, still: f64) -> f64 {
    x / (x * x + still * still).powf(0.25)
}

impl Part {
    /// `second` is the second unknown of the part.
    pub(crate) fn through(&self, at: &Ends, flow: f64, second: f64, act: &Acting) -> Through {
        let plain = Through {
            second: -second,
            ..Through::default()
        };
        match self {
            Part::Passage(p) => p.through(at, flow, 0.0, plain),
            Part::Restriction(r) => r.through(at, flow, act, plain),
            Part::Labyrinth(l) => l.through(at, flow, act, plain),
            Part::Pump(p) => p.through(at, flow, act, plain),
            Part::Compressor(c) => c.through(at, flow, second, act),
            Part::Turbine(t) => t.through(at, flow, act, plain),
            Part::Heater(h) => h.through(at, flow, act, plain),
            Part::Cavity(c) => c.through(at, flow, act, plain),
            Part::Holes(h) => h.through(at, flow, act, plain),
            Part::Displacer(d) => d.through(at, flow, act, plain),
            Part::Expander(e) => e.through(at, flow, act, plain),
            Part::Geared(g) => g.through(at, flow, act, plain),
            Part::Metered(m) => m.through(at, flow, act, plain),
        }
    }

    /// Length over area, 1/m: what the inertia of the fluid in it is.
    pub(crate) fn inertia(&self) -> f64 {
        match self {
            Part::Passage(p) => p.inertia(),
            Part::Heater(h) => h.passage.inertia(),
            Part::Pump(p) => DUCT / p.curve.throat().sqrt(),
            Part::Compressor(c) => DUCT / c.map.throat().sqrt(),
            _ => 0.0,
        }
    }

    /// The fluid in it, m³.
    pub(crate) fn volume(&self) -> f64 {
        match self {
            Part::Passage(p) => p.length * p.area,
            Part::Heater(h) => h.passage.length * h.passage.area,
            _ => 0.0,
        }
    }

    pub(crate) fn turn(&self) -> Option<&Turn> {
        match self {
            Part::Pump(p) => Some(&p.turn),
            Part::Compressor(c) => Some(&c.turn),
            Part::Turbine(t) => Some(&t.turn),
            Part::Cavity(c) => Some(&c.turn),
            Part::Holes(h) => Some(&h.turn),
            Part::Displacer(d) => Some(&d.turn),
            Part::Expander(e) => Some(&e.turn),
            Part::Geared(g) => Some(&g.turn),
            _ => None,
        }
    }

    /// What the clearance of a seal follows.
    pub(crate) fn follows(&self) -> Option<&Follow> {
        match self {
            Part::Labyrinth(l) => l.follows.as_ref(),
            _ => None,
        }
    }

    /// The gas its flame leaves.
    pub(crate) fn burning(&self) -> Option<Burning> {
        match self {
            Part::Heater(h) => h.burning(),
            _ => None,
        }
    }

    /// The channel in it.
    pub(crate) fn channel(&self) -> Option<&Passage> {
        match self {
            Part::Passage(p) => Some(p),
            Part::Heater(h) => Some(&h.passage),
            _ => None,
        }
    }

    /// The controller it obeys, by its place.
    pub(crate) fn control(&self) -> Option<usize> {
        match self {
            Part::Restriction(r) => r.control,
            Part::Heater(h) => h.control,
            Part::Metered(m) => m.control,
            _ => None,
        }
    }

    /// The spool that opens it, by its place among the movers.
    pub(crate) fn spool(&self) -> Option<usize> {
        match self {
            Part::Restriction(r) => r.edge.map(|e| e.spool),
            _ => None,
        }
    }

    /// The third node whose pressure acts on it.
    pub(crate) fn pilot(&self) -> Option<usize> {
        match self {
            Part::Restriction(Restriction {
                relief: Relief::By(p),
                ..
            }) => p.third,
            _ => None,
        }
    }

    /// Can a fluid that boils run through it?
    pub(crate) fn takes_boiling(&self) -> bool {
        match self {
            Part::Passage(_)
            | Part::Restriction(_)
            | Part::Pump(_)
            | Part::Displacer(_)
            | Part::Expander(_)
            | Part::Geared(_)
            | Part::Metered(_) => true,
            Part::Heater(h) => matches!(h.warmth, Warmth::Power(_)),
            _ => false,
        }
    }

    /// Everything in it that changes over time.
    pub(crate) fn courses(&self) -> Vec<&Curve> {
        let own = match self {
            Part::Restriction(r) => Some(&r.opening),
            Part::Heater(h) => Some(h.course()),
            Part::Metered(m) => Some(&m.opening),
            _ => None,
        };
        let turned = match self.turn() {
            Some(Turn::At(c)) => Some(c),
            _ => None,
        };
        own.into_iter().chain(turned).collect()
    }

    /// The name of the first value that cannot be.
    pub(crate) fn wrong(&self) -> Option<&'static str> {
        match self {
            Part::Passage(p) => p.wrong(),
            Part::Restriction(r) => r.wrong(),
            Part::Labyrinth(l) => l.wrong(),
            Part::Heater(h) => h.wrong(),
            Part::Cavity(c) => c.wrong(),
            Part::Holes(h) => h.wrong(),
            Part::Displacer(d) => d.wrong(),
            Part::Expander(e) => e.wrong(),
            Part::Geared(g) => g.wrong(),
            Part::Metered(m) => m.wrong(),
            Part::Pump(_) | Part::Compressor(_) | Part::Turbine(_) => None,
        }
    }
}

/// The first of `all` that is no number above zero.
pub(crate) fn not_above_zero(all: &[(&'static str, f64)]) -> Option<&'static str> {
    let wrong = |(_, v): &&(&str, f64)| !(v.is_finite() && *v > 0.0);
    all.iter().find(wrong).map(|(name, _)| *name)
}

/// The first of `all` that is no number or below zero.
pub(crate) fn below_zero(all: &[(&'static str, f64)]) -> Option<&'static str> {
    let wrong = |(_, v): &&(&str, f64)| !(v.is_finite() && *v >= 0.0);
    all.iter().find(wrong).map(|(name, _)| *name)
}
