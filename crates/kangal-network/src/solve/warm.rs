// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the metal: what warms a body, W, and the same out of the
//! streams that do.

use super::system::{Now, System, Terms};
use crate::body::{into_stream, shone, Film, With};
use crate::part::Part;

/// Holds a body no heat reaches at its temperature, W/K: no more than says
/// that, since it is there for all settled ones.
const HOLDS: f64 = 1e-8;

impl System<'_> {
    /// The unknowns contact `c` depends on.
    pub(super) fn of_contact(&self, c: usize) -> Vec<usize> {
        let contact = &self.net.contacts[c];
        let mut all = vec![self.at.bodies + contact.body];
        match contact.with {
            With::Stream { link, .. } => {
                all.extend(self.unknowns(super::system::Element::Link(link)));
            }
            With::Room { node, .. } => all.extend([node, self.at.nodes + node]),
            With::Body { other, .. } => all.push(self.at.bodies + other),
            With::Outside { .. } => {}
        }
        all
    }

    /// W/K between a wall of `area` and the stream of `link`.
    fn conductance(
        &self,
        link: usize,
        area: f64,
        film: &Film,
        wall: f64,
        x: &[f64],
        time: f64,
    ) -> f64 {
        let flow = self.at.flow(x, link);
        let part = &self.net.links[link].part;
        match film {
            Film::Even(h) => h * area,
            Film::WithFlow {
                transfer,
                flow: at,
                power,
            } => transfer * area * (flow.abs() / at).powf(*power),
            Film::Channel => {
                let own = part
                    .channel()
                    .map(|p| p.film(&self.ends(x, link), flow, wall));
                own.unwrap_or(0.0) * area
            }
            Film::Disc | Film::Wall => match part {
                Part::Cavity(c) => {
                    let speed = self.acting(x, link, time).speed;
                    let films = c.swirl(&self.ends(x, link), flow, speed).films;
                    films[usize::from(*film == Film::Wall)]
                }
                _ => 0.0,
            },
        }
    }

    /// W out of the body of contact `c`.
    pub fn given_off(&self, c: usize, x: &[f64], time: f64) -> f64 {
        let contact = &self.net.contacts[c];
        let own = self.at.metal(x, contact.body);
        match &contact.with {
            With::Stream { link, area, film } => {
                let conductance = self.conductance(*link, *area, film, own, x, time);
                let (ends, flow) = (self.ends(x, *link), self.at.flow(x, *link));
                let (_, t) = ends.from(flow);
                let carried = flow.abs() * ends.stream(flow).takes(t, own);
                into_stream(conductance, carried, own, t)
            }
            With::Room { node, conductance } => conductance * (own - self.temperature(x, *node)),
            With::Body {
                other,
                conductance,
                shines,
            } => {
                let there = self.at.metal(x, *other);
                conductance * (own - there) + shone(*shines, own, there)
            }
            With::Outside {
                temperature,
                conductance,
                shines,
            } => {
                let there = temperature.at(time);
                conductance * (own - there) + shone(*shines, own, there)
            }
        }
    }

    pub(super) fn contact_terms(&self, c: usize, x: &[f64], time: f64, out: &mut Terms) {
        let contact = &self.net.contacts[c];
        let heat = self.given_off(c, x, time);
        out.push((self.at.bodies + contact.body, -heat));
        match contact.with {
            With::Stream { link, .. } => self.warm_behind(link, x, heat, out),
            With::Room { node, .. } => out.push((self.at.nodes + node, heat)),
            With::Body { other, .. } => out.push((self.at.bodies + other, heat)),
            With::Outside { .. } => {}
        }
    }

    pub(super) fn body_terms(&self, b: usize, x: &[f64], now: &Now, out: &mut Terms) {
        let body = &self.net.bodies[b];
        let (row, t) = (self.at.bodies + b, self.at.metal(x, b));
        // Settled, a body nothing touches stays as it is.
        let leaks = match now.is_step() {
            true => 0.0,
            false => HOLDS * (body.start - t),
        };
        let gains = now.rate(row, body.holds(t));
        out.push((row, body.made.at(now.time) + leaks - gains));
    }
}
