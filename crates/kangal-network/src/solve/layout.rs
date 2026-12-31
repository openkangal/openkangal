// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where each unknown stands. An equation has the place of the unknown it
//! mostly decides: the balance of mass that of a pressure, the balance of
//! energy that of a temperature, the balance of a part that of its flow.

use crate::model::{Network, Store};
use crate::part::Part;

/// What one of an unknown means: bar, 300 K, kg/s, 1000 rad/s. All of them
/// are then near one.
pub(super) const PRESSURE: f64 = 1e5;
pub(super) const TEMPERATURE: f64 = 300.0;
pub(super) const SPEED: f64 = 1000.0;
/// Heat content of a fluid that may boil, J/kg: such a node has it as its second unknown,
/// counted from one below zero, so that no value a fluid can have lies near zero.
pub(super) const HEAT: f64 = 1e6;

#[derive(Clone, Debug)]
pub(crate) struct Layout {
    pub nodes: usize,
    /// The flow from outside into a node that is held or stores something.
    pub outside: Vec<Option<usize>>,
    /// The flow of the first link; the others follow.
    pub flows: usize,
    /// The place on the map of a compressor.
    pub seconds: Vec<Option<usize>>,
    pub shafts: usize,
    /// Two for each controller: what it keeps and its output.
    pub controls: usize,
    /// The temperature of the first body; the others follow.
    pub bodies: usize,
    /// The first share of a guest at each node; those of its circuit follow
    /// in their order.
    pub shares: Vec<usize>,
    /// The guests of each fluid, by their places.
    pub guests: Vec<Vec<usize>>,
    /// Place and speed of each mover, one after the other.
    pub movers: usize,
    pub size: usize,
}

impl Layout {
    pub(super) fn of(net: &Network) -> Layout {
        let nodes = net.nodes.len();
        let mut next = 2 * nodes;
        let mut place = |wanted: bool| {
            wanted.then(|| {
                next += 1;
                next - 1
            })
        };
        let outside = net.nodes.iter().map(|n| place(n.store != Store::None));
        let outside: Vec<_> = outside.collect();
        let is_compressor = |p: &Part| matches!(p, Part::Compressor(_));
        let seconds = net.links.iter().map(|l| place(is_compressor(&l.part)));
        let seconds: Vec<_> = seconds.collect();
        let flows = next;
        let shafts = flows + net.links.len();
        let controls = shafts + net.shafts.len();
        let bodies = controls + 2 * net.controls.len();
        let of_fluid = |f: usize| {
            let own = net.guests.iter().enumerate();
            own.filter(|(_, g)| g.fluid == f).map(|(i, _)| i).collect()
        };
        let guests: Vec<Vec<usize>> = (0..net.fluids.len()).map(of_fluid).collect();
        let mut size = bodies + net.bodies.len();
        let own = net.nodes.iter().map(|n| {
            size += guests[n.fluid].len();
            size - guests[n.fluid].len()
        });
        let shares = own.collect();
        let movers = size;
        size += 2 * net.movers.len();
        Layout {
            nodes,
            outside,
            flows,
            seconds,
            shafts,
            controls,
            bodies,
            shares,
            guests,
            movers,
            size,
        }
    }

    pub fn heat(&self, x: &[f64], node: usize) -> f64 {
        (x[self.nodes + node] - 1.0) * HEAT
    }

    pub fn pressure(&self, x: &[f64], node: usize) -> f64 {
        x[node] * PRESSURE
    }

    /// Not of a fluid that may boil: see `System::temperature`.
    pub(super) fn plain_temperature(&self, x: &[f64], node: usize) -> f64 {
        x[self.nodes + node] * TEMPERATURE
    }

    /// K of a body.
    pub fn metal(&self, x: &[f64], body: usize) -> f64 {
        x[self.bodies + body] * TEMPERATURE
    }

    pub fn speed(&self, x: &[f64], shaft: usize) -> f64 {
        x[self.shafts + shaft] * SPEED
    }

    pub fn flow(&self, x: &[f64], link: usize) -> f64 {
        x[self.flows + link]
    }

    /// The output of a controller; 1 without one.
    pub fn signal(&self, x: &[f64], control: Option<usize>) -> f64 {
        control.map_or(1.0, |c| x[self.controls + 2 * c + 1])
    }

    /// The part whose unknown stands at `place`, in words.
    pub(super) fn name(&self, net: &Network, place: usize) -> String {
        if place < 2 * self.nodes {
            return net.nodes[place % self.nodes].name.clone();
        }
        if let Some(n) = self.outside.iter().position(|o| *o == Some(place)) {
            return net.nodes[n].name.clone();
        }
        if let Some(l) = self.seconds.iter().position(|o| *o == Some(place)) {
            return net.links[l].name.clone();
        }
        if place < self.shafts {
            return net.links[place - self.flows].name.clone();
        }
        if place < self.controls {
            return net.shafts[place - self.shafts].name.clone();
        }
        if place < self.bodies {
            return net.controls[(place - self.controls) / 2].name.clone();
        }
        if place >= self.movers {
            return net.movers[(place - self.movers) / 2].name.clone();
        }
        if let Some(b) = net.bodies.get(place - self.bodies) {
            return b.name.clone();
        }
        // The last node whose shares begin at or before it and has some.
        let has = |n: &usize| !self.guests[net.nodes[*n].fluid].is_empty();
        let all = (0..self.nodes).filter(|n| has(n) && self.shares[*n] <= place);
        all.last()
            .map_or_else(String::new, |n| net.nodes[n].name.clone())
    }
}
