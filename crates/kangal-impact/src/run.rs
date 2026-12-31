// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way through the time: forces, speeds, places, step after step
//! (central differences in the form of Verlet). Design:
//! `docs/design/impact.md`, "Steps".
//!
//! * `check.rs`: what a study must have.
//! * `begin.rs`: everything made ready.
//! * `forces.rs`, `moves.rs`: one step.
//! * `pace.rs`: how long it is.

mod begin;
mod check;
mod forces;
mod moves;
mod pace;

use crate::bodies::{Bodies, State};
use crate::bond::Bound;
use crate::contact::Contact;
use crate::floor::Ground;
use crate::glue::Layers;
use crate::inner::Inner;
use crate::link::Links;
use crate::loads::Loads;
use crate::record::{most, Pushes, Record};
use crate::rigid::Rigid;
use crate::rooms::Rooms;
use crate::skin::Skin;
use crate::step::Steps;
use crate::thin::Thin;
use crate::through::through;
use crate::vec3::V3;
use crate::wall_contact::WallContact;
use crate::{energy, End, Ending, Energies, ImpactError, Outcome, Progress, Study, Watch};
use check::check;

/// Follows a study to its end. `Err` only for one that cannot begin.
pub fn run(study: &Study, watch: &mut Watch) -> Result<Outcome, ImpactError> {
    check(study)?;
    follow(study, watch)
}

/// [`run`] without its checks.
fn follow(study: &Study, watch: &mut Watch) -> Result<Outcome, ImpactError> {
    let mut way = Way::new(study)?;
    let ending = way.go(watch);
    (way.record).frame((&way.bodies, &way.thin), &way.state, way.time);
    let (most, largest) = most(&way.bodies, &way.thin, &way.state);
    let through = through(study, &way.bodies, &way.record.frames);
    Ok(Outcome {
        ending,
        sheared: way.record.sheared,
        history: way.record.history,
        frames: way.record.frames,
        most,
        largest,
        steps: way.number,
        step: way.range,
        short: way.short,
        added: way.added,
        depth: way.depth,
        bonded: way.bound.bonded,
        links: way.links.most,
        layers: way.layers.told(),
        rooms: way.rooms.most(),
        through,
    })
}

struct Way<'a> {
    study: &'a Study,
    bodies: Bodies,
    thin: Thin,
    state: State,
    bound: Bound,
    rigid: Vec<Rigid>,
    /// The mass each body got for longer steps, as a part of its own.
    added: Vec<f64>,
    /// The times at which a table has a point, still to come, falling.
    corners: Vec<f64>,
    /// The step in hand ends at one of them.
    landing: Option<f64>,
    inner: Inner,
    steps: Steps,
    skin: Skin,
    contact: Contact,
    /// Of walls and bars with each other and with solids.
    wraps: WallContact,
    floors: Vec<Ground>,
    loads: Loads,
    rooms: Rooms,
    links: Links,
    layers: Layers,
    record: Record<'a>,
    energies: Energies,
    pushes: Pushes,
    /// The force of every floor now.
    pressed: Vec<V3>,
    force: Vec<V3>,
    time: f64,
    number: usize,
    /// The step that led here; 0 at the start.
    last: f64,
    /// The step in use, and what it was at the start.
    step: f64,
    first: f64,
    /// The longest the elements allow now.
    whole: f64,
    /// Steps since the stable one was worked out, and how far the nodes of an
    /// element moved against each other, as a part of its size.
    since: usize,
    moved: f64,
    /// The length of the smallest element.
    smallest: f64,
    range: [f64; 2],
    /// Elements taken out for their step.
    short: usize,
    depth: f64,
    /// When something touched last.
    touched: Option<f64>,
}

impl Way<'_> {
    fn go(&mut self, watch: &mut Watch) -> Ending {
        let settings = &self.study.settings;
        let end = settings.end.most();
        let every = |count: usize| end / count.max(1) as f64;
        let (mut point, mut frame) = (0usize, 0usize);
        loop {
            if self.number % 16 == 0 && (watch.stopped)() {
                return Ending::Stopped;
            }
            if let Some(ending) = self.forces() {
                return ending;
            }
            self.kick(0.5 * self.last, [self.time - self.last, self.time]);
            if self.number == 0 {
                self.energies.start = energy::kinetic(&self.bodies, &self.state)
                    + self.energies.elastic
                    + self.energies.contact;
            }
            let over = self.is_over();
            if self.time >= point as f64 * every(settings.samples) * (1.0 - 1e-12) || over.is_some()
            {
                while point as f64 * every(settings.samples) <= self.time {
                    point += 1;
                }
                let (time, energies) = (self.time, self.energies);
                let told = (self.record).point(
                    (&self.bodies, &self.thin),
                    &self.state,
                    time,
                    energies,
                    &mut self.pushes,
                    self.rooms.now(),
                );
                if !told.energies.found().is_finite() {
                    return Ending::Unstable;
                }
                let progress = Progress {
                    time,
                    end,
                    steps: self.number,
                    step: self.step,
                };
                if !(watch.progress)(&progress) {
                    return Ending::Stopped;
                }
            }
            if let Some(ending) = over {
                return ending;
            }
            if settings.frames > 0 && self.time >= frame as f64 * every(settings.frames) {
                (self.record).frame((&self.bodies, &self.thin), &self.state, self.time);
                while frame as f64 * every(settings.frames) <= self.time {
                    frame += 1;
                }
            }
            if let Some(ending) = self.choose_step(end) {
                return ending;
            }
            self.jump();
            let to = self.landing.unwrap_or(self.time + self.step);
            self.kick(0.5 * self.step, [self.time, to]);
            self.drift();
        }
    }

    fn is_over(&self) -> Option<Ending> {
        let end = self.study.settings.end;
        if self.time >= end.most() * (1.0 - 1e-12) {
            return Some(Ending::Complete);
        }
        match (end, self.touched) {
            (End::Left { after, .. }, Some(last)) if self.time - last > after => Some(Ending::Left),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
