// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conductors in which a slope of the temperature drives a current and a current
//! carries heat (Seebeck, Peltier and Thomson): `j = -s (grad V + a grad T)`, and
//! beside conduction the heat flow `a T j`. The heat made is `-j . grad V`, which
//! holds the Joule and the Thomson heat. Design: `docs/design/heat.md`, "Coolers
//! and generators by current".

use crate::curve::Curve;
use crate::element::Element;
use crate::system::System;
use crate::vec3::{add, dot, times};

/// K; the integral of the Seebeck value is counted from here.
const FROM: f64 = 273.15;
/// mW in a W.
const MILLI: f64 = 1000.0;

/// The voltage the temperatures `warm` stand for at each freedom, V: its slope
/// is `a grad T`. `seebeck`: of each body, V/K.
pub(super) fn rise(system: &System, seebeck: &[Option<Curve>], warm: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; warm.len()];
    for (b, own) in seebeck.iter().enumerate() {
        let Some(own) = own else { continue };
        for n in system.offsets[b]..system.offsets[b + 1] {
            out[n] = own.integral(FROM, warm[n]);
        }
    }
    out
}

impl System<'_> {
    /// The current (A) that the slope of `rise` drives into each freedom.
    pub(super) fn driven(&self, rise: &[f64], warm: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        for (b, body) in self.model.bodies.iter().enumerate() {
            let law = &body.material.conductivity;
            for (e, _, conn) in body.mesh.elements() {
                let element = Element::of(&body.mesh, e);
                let nodes = conn.iter().map(|n| *n as usize + self.offsets[b]);
                for (l, w) in law.rule_of(&element) {
                    let Some(p) = element.at(l) else { continue };
                    let (mut slope, mut t) = ([0.0; 3], 0.0);
                    for (a, n) in nodes.clone().enumerate() {
                        add(&mut slope, rise[n], p.gradient[a]);
                        t += p.n[a] * warm[n];
                    }
                    let current = times(&law.tensor(t, element.place(l)), slope);
                    for (a, n) in nodes.clone().enumerate() {
                        out[n] -= w * p.volume * dot(current, p.gradient[a]);
                    }
                }
            }
        }
        out
    }

    /// The heat (mW) at each freedom with the potential `volts`: what the
    /// current makes, and what it brings along.
    pub(super) fn carried(
        &self,
        seebeck: &[Option<Curve>],
        volts: &[f64],
        rise: &[f64],
        warm: &[f64],
    ) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        let whole: Vec<f64> = volts.iter().zip(rise).map(|(v, r)| v + r).collect();
        for (b, body) in self.model.bodies.iter().enumerate() {
            let law = &body.material.conductivity;
            for (e, _, conn) in body.mesh.elements() {
                let element = Element::of(&body.mesh, e);
                let nodes = conn.iter().map(|n| *n as usize + self.offsets[b]);
                // Heat times a shape function has a degree more than the
                // equations of the potential. Where fewer points do for these,
                // both rules give an element the same heat in all.
                let rule = match &element {
                    Element::Tet(t) if t.ty.is_parabolic() => t.product_rule(),
                    other => law.rule_of(other),
                };
                for (l, w) in rule {
                    let Some(p) = element.at(l) else { continue };
                    let (mut slope, mut all, mut t) = ([0.0; 3], [0.0; 3], 0.0);
                    for (a, n) in nodes.clone().enumerate() {
                        add(&mut slope, volts[n], p.gradient[a]);
                        add(&mut all, whole[n], p.gradient[a]);
                        t += p.n[a] * warm[n];
                    }
                    // Against the current.
                    let back = times(&law.tensor(t, element.place(l)), all);
                    let part = MILLI * w * p.volume;
                    let made = part * dot(back, slope);
                    let brought = part * t * seebeck[b].as_ref().map_or(0.0, |s| s.at(t));
                    for (a, n) in nodes.clone().enumerate() {
                        out[n] += made * p.n[a] - brought * dot(back, p.gradient[a]);
                    }
                }
            }
        }
        for c in &self.contacts {
            c.each_power(self.model, &self.clusters, volts, warm, |n, power| {
                out[n as usize] += MILLI * power;
            });
        }
        out
    }
}
