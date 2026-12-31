// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the fluid at a node is: that of its circuit with the gases that are
//! mixed into it there.

use super::layout::{Layout, HEAT, TEMPERATURE};
use super::system::System;
use crate::model::{Draw, Network};
use crate::real::Real;
use crate::substance::Substance;

impl System<'_> {
    /// The guests that can be at a node, by their places.
    pub(super) fn guests(&self, node: usize) -> &[usize] {
        &self.at.guests[self.net.nodes[node].fluid]
    }

    /// The shares of its guests at a node.
    pub fn shares<'x>(&self, x: &'x [f64], node: usize) -> &'x [f64] {
        let first = self.at.shares[node];
        &x[first..first + self.guests(node).len()]
    }

    /// The fluid of a node with `shares` of its guests in it.
    pub(super) fn mixed(&self, node: usize, shares: &[f64]) -> Substance {
        let own = self.net.fluids[self.net.nodes[node].fluid];
        match own {
            Substance::Gas(g) if !shares.is_empty() => {
                let guests = self.guests(node).iter().map(|i| self.net.guests[*i].gas);
                Substance::Gas(g.with(guests.zip(shares.iter().copied())))
            }
            _ => own,
        }
    }

    /// The fluid at a node as it is there.
    pub fn fluid(&self, x: &[f64], node: usize) -> Substance {
        match self.may_boil(node) {
            Some(real) => {
                Substance::Real(real.with(self.at.pressure(x, node), self.at.heat(x, node)))
            }
            None => self.mixed(node, self.shares(x, node)),
        }
    }

    /// The fluid of the circuit of `node`, when it is one that may boil.
    pub(super) fn may_boil(&self, node: usize) -> Option<&Real> {
        self.net.fluids[self.net.nodes[node].fluid].real()
    }

    pub fn temperature(&self, x: &[f64], node: usize) -> f64 {
        match self.may_boil(node) {
            Some(real) => {
                let (p, h) = (self.at.pressure(x, node), self.at.heat(x, node));
                real.with(p, h).at.temperature
            }
            None => self.at.plain_temperature(x, node),
        }
    }

    /// What end `end` of `link` takes out of its node: all of it, or one phase.
    pub(super) fn drawn(&self, x: &[f64], link: usize, end: usize) -> Substance {
        let l = &self.net.links[link];
        let fluid = self.fluid(x, [l.from, l.to][end]);
        let part = match l.draws[end] {
            Draw::Mixed => return fluid,
            Draw::Liquid => 0.0,
            Draw::Vapour => 1.0,
        };
        match fluid.real() {
            Some(r) if r.at.is_wet() => Substance::Real(Real {
                at: r.fluid().boiling(r.at.pressure, part),
            }),
            _ => fluid,
        }
    }

    /// The heat content of what comes to `node` with the pressure and temperature told
    /// there, J/kg.
    pub(super) fn brings(&self, node: usize, p: f64, t: f64) -> f64 {
        match (self.may_boil(node), self.net.nodes[node].vapour) {
            (Some(real), Some(x)) => real.fluid().boiling(p, x).enthalpy,
            _ => self.mixed(node, self.brought(node)).enthalpy(p, t),
        }
    }

    /// The second unknown of `node` in the state told there.
    pub(super) fn second_unknown(&self, node: usize, p: f64, t: f64) -> f64 {
        match self.may_boil(node) {
            Some(_) => 1.0 + self.brings(node, p, t) / HEAT,
            None => t / TEMPERATURE,
        }
    }

    /// The shares of all guests of the network at a node.
    pub fn all_shares(&self, x: &[f64], node: usize) -> Vec<f64> {
        let mut all = vec![0.0; self.net.guests.len()];
        for (g, y) in self.guests(node).iter().zip(self.shares(x, node)) {
            all[*g] = *y;
        }
        all
    }

    /// What a node starts with: pressure and temperature.
    pub(super) fn starts(&self, node: usize) -> Option<(f64, f64)> {
        let fluid = self.mixed(node, &self.brought[node]);
        (self.net.nodes[node].store).start(&fluid, self.net.ambient)
    }

    pub(super) fn brought(&self, node: usize) -> &[f64] {
        &self.brought[node]
    }
}

/// The shares of its guests in what comes in at `node`.
pub(super) fn brought(net: &Network, at: &Layout, node: usize) -> Vec<f64> {
    let own = |g: &usize| {
        let mut all = net.shares.iter();
        let here = all.find(|s| s.node == node && s.guest == *g);
        here.map_or(0.0, |s| s.part)
    };
    at.guests[net.nodes[node].fluid].iter().map(own).collect()
}
