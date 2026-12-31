// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces on all nodes at one time, and the energies they stand for.

use super::Way;
use crate::contact::STIFF;
use crate::limits;
use crate::record::middle;
use crate::rooms::Gone;
use crate::skin::Skin;
use crate::vec3::{add_to, dot};
use crate::{Ending, Peak};

impl Way<'_> {
    /// The forces on all nodes where they are now, and what the step that led
    /// here has cost.
    pub(super) fn forces(&mut self) -> Option<Ending> {
        self.force.fill([0.0; 3]);
        let step = self.last;
        let (bodies, state) = (&self.bodies, &mut self.state);
        let told = (self.inner).take(bodies, state, self.time, step, &mut self.force);
        self.energies.elastic = told.iter().map(|t| t.elastic).sum();
        self.energies.smoothing += told.iter().map(|t| t.smoothed).sum::<f64>();
        let told = (self.thin).take(bodies, state, self.time, &mut self.force);
        self.energies.elastic += told.elastic;
        let broken = limits::take_out(self.study, bodies, state);
        if let Some([body, element]) = broken.crushed.or(told.crushed) {
            return Some(Ending::Crushed(Peak {
                value: 0.0,
                body,
                element,
                at: middle(bodies, body, element),
            }));
        }
        if let Some(([body, element], [value, last])) = broken.beyond.or_else(|| self.thin.beyond())
        {
            let at = Peak {
                value,
                body,
                element,
                at: middle(bodies, body, element),
            };
            return Some(Ending::BeyondCurve { at, last });
        }
        if let Some(([body, element], fault)) = broken.silent {
            let at = Peak {
                value: 0.0,
                body,
                element,
                at: middle(bodies, body, element),
            };
            return Some(Ending::NoAnswer { at, fault });
        }
        if broken.count > 0 {
            self.without_broken(broken.energy);
        }
        let (bodies, state) = (&self.bodies, &mut self.state);
        let work = (self.loads).push(
            self.study,
            bodies,
            state,
            (self.time, step),
            &mut self.force,
        );
        self.energies.loads += work;
        let when = (self.time, step);
        match (self.rooms).push(self.study, bodies, state, when, &mut self.force) {
            Ok(work) => self.energies.loads += work,
            Err(Gone) => return Some(Ending::Unstable),
        }
        self.touch();
        let when = [self.time, step];
        let kept = (self.links).push(&self.bodies, &self.state, when, &mut self.force);
        self.energies.elastic += kept.given;
        // Like the springs of contacts they stand for something rigid.
        self.energies.contact += kept.rigid;
        self.energies.broken += kept.torn;
        let held = (self.layers).push(&self.bodies, &self.state, self.time, &mut self.force);
        self.energies.elastic += held.kept;
        self.energies.broken += held.torn;
        self.gather();
        None
    }

    /// Gives the forces on what goes along with others to those.
    fn gather(&mut self) {
        let (bodies, state) = (&self.bodies, &self.state);
        self.thin.bars.gather(bodies, state, &mut self.force);
        self.bound.gather(bodies, state, &mut self.force);
    }

    /// Goes on after elements broke that held `energy`, without what is
    /// counted at nodes.
    pub(super) fn without_broken(&mut self, energy: f64) {
        let (bodies, state) = (&self.bodies, &mut self.state);
        let gone = energy + self.inner.reshare(bodies, state);
        self.energies.broken += gone;
        self.energies.elastic -= gone;
        self.skin = Skin::new(bodies, state);
        self.contact.forget(bodies, &self.skin);
        self.wraps.forget(bodies, &self.skin);
    }

    /// Loads that jump now act with their new value from here on.
    pub(super) fn jump(&mut self) {
        let more = (self.loads).jump(self.study, &self.bodies, &self.state, self.time);
        let Some(mut more) = more else { return };
        let bars = &mut self.thin.bars;
        bars.gather(&self.bodies, &self.state, &mut more);
        (self.bound).gather(&self.bodies, &self.state, &mut more);
        let each = self.force.iter_mut().zip(more);
        each.for_each(|(f, more)| add_to(f, more, 1.0));
    }

    fn touch(&mut self) {
        let step = self.last;
        let hardness = STIFF / (self.first * self.first);
        let way = self.moved_last();
        let (bodies, state) = (&self.bodies, &self.state);
        self.contact.follow(bodies, state, &self.skin, way);
        let met = self.contact.push(
            bodies,
            state,
            &self.skin,
            hardness,
            (self.number, step),
            &mut self.force,
        );
        self.wraps.follow(bodies, state, way);
        let wrapped = self.wraps.push(
            bodies,
            state,
            (hardness, &mut self.contact.crowd),
            (self.number, step),
            &mut self.force,
        );
        self.energies.contact = met.kept + wrapped.kept;
        self.energies.friction += met.rubbed + wrapped.rubbed;
        self.depth = kangal_field::larger(self.depth.max(met.depth), wrapped.depth);
        let mut touches = self.energies.contact > 0.0;
        if !self.floors.is_empty() {
            touches = false;
        }
        let hard = (hardness, &self.contact.crowd[..]);
        for (floor, pressed) in self.floors.iter_mut().zip(&mut self.pressed) {
            let nodes = self.wraps.nodes();
            let met = floor.push(bodies, state, nodes, hard, step, &mut self.force);
            self.energies.contact += met.kept;
            self.energies.friction += met.rubbed;
            self.depth = self.depth.max(met.depth / self.smallest);
            *pressed = met.force;
            touches |= met.kept > 0.0;
        }
        if touches {
            self.touched = Some(self.time);
        }
    }

    /// How far the fastest node went in the last step.
    fn moved_last(&self) -> f64 {
        let most = self
            .state
            .v
            .iter()
            .map(|v| dot(*v, *v))
            .fold(0.0, kangal_field::larger);
        self.last * most.sqrt()
    }
}
