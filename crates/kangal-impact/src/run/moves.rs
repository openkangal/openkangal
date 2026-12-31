// SPDX-License-Identifier: AGPL-3.0-or-later
//! Speeds and places over one step.

use super::Way;
use crate::energy;
use crate::vec3::{add_to, dot, scale};

impl Way<'_> {
    /// Lets the forces act for `time`, a half of `step`, which begins or ends now.
    pub(super) fn kick(&mut self, time: f64, step: [f64; 2]) {
        if time <= 0.0 {
            return;
        }
        for (push, now) in self.pushes.floors.iter_mut().zip(&self.pressed) {
            add_to(push, *now, time);
        }
        let gravity = self.study.gravity;
        let each = self.state.v.iter_mut().zip(&self.force);
        for ((v, f), m) in each.zip(&self.bodies.inertia) {
            if *m > 0.0 {
                add_to(v, *f, time / m);
                add_to(v, gravity, time);
            }
        }
        // The supports take back what pushes against them.
        let mass = &self.bodies.inertia;
        let (push, work) = (self.bound).hold(
            &self.study.curves,
            (self.time, step),
            mass,
            &mut self.state.v,
        );
        add_to(&mut self.pushes.held, push, 1.0);
        self.energies.loads += work;
        for own in &mut self.rigid {
            let holds = (&self.study.curves[..], (self.time, step));
            let (push, work) = own.kick((time, gravity), &self.force, holds, &mut self.state.v);
            add_to(&mut self.pushes.held, push, 1.0);
            self.energies.loads += work;
        }
        self.thin.bars.kick(&self.bodies, &mut self.state, time);
        self.follow();
    }

    /// Lets go along what is bound to others.
    fn follow(&mut self) {
        self.bound.follow(&self.bodies, &mut self.state);
        self.thin.bars.follow(&self.bodies, &mut self.state);
    }

    /// Lets everything move for a step.
    pub(super) fn drift(&mut self) {
        let step = self.step;
        if self.study.settings.damping > 0.0 {
            let kept = (-self.study.settings.damping * step).exp();
            let before = energy::kinetic(&self.bodies, &self.state);
            let all = self.state.v.iter_mut().chain(&mut self.state.turning);
            all.for_each(|v| *v = scale(*v, kept));
            self.rigid.iter_mut().for_each(|r| r.slow(kept));
            self.energies.damping += before * (1.0 - kept * kept);
        }
        for own in &mut self.rigid {
            own.drift(step, &self.bodies.places, &mut self.state);
        }
        if !self.rigid.is_empty() {
            // What is bonded to them goes where they went.
            self.follow();
        }
        let mut work = 0.0;
        let gravity = self.study.gravity;
        let mass = self.bodies.inertia.iter().zip(&self.bodies.led);
        let each = self.state.u.iter_mut().zip(&self.state.v);
        for ((u, v), (m, led)) in each.zip(mass) {
            // Rigid bodies are there already.
            if *led == 0.0 {
                add_to(u, *v, step);
            }
            work += (m + led) * dot(gravity, *v);
        }
        self.bound.place(&self.bodies, &mut self.state, step);
        self.thin.bars.drift(&self.bodies, &mut self.state, step);
        self.energies.loads += step * work;
        self.last = step;
        self.time = self.landing.take().unwrap_or(self.time + step);
        self.number += 1;
        self.since += 1;
        self.moved += step * self.spread();
    }
}
