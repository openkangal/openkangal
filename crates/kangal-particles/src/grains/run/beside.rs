// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a run does beside moving the grains: heat, bonds, blows and water
//! (docs/design/bulk-grains-in-depth.md).

use super::super::state::Body;
use super::super::{blows, paths, waters, Broken, Grain, Sample, Settings, Study, Warm};
use super::Run;
use crate::error::ParticleError;

/// The heat of a heap at rest is told so often after its grains were followed.
const LATER: usize = 40;
/// A blow of less than this part of its strength does not weaken a grain.
const FELT: f64 = 1e-3;

impl Run<'_> {
    pub(super) fn warm_up(&mut self, warm: &Warm) {
        for b in &mut self.bodies {
            let holds = b.mass * warm.capacity[self.study.kinds[b.kind as usize].stuff];
            b.temperature += std::mem::take(&mut b.heat) / holds;
        }
    }

    /// What the bonds do; those that snap are gone.
    pub(super) fn bend(&mut self) {
        let bodies = &mut self.bodies;
        let before = self.ties.len();
        self.ties.retain(|t| {
            let at = t
                .grains
                .map(|id| bodies.binary_search_by_key(&id, |b| b.id));
            let [Ok(i), Ok(j)] = at else {
                return false;
            };
            let Some(pulls) = t.pulls(&bodies[i], &bodies[j]) else {
                return false;
            };
            for (k, own) in [i, j].into_iter().zip(pulls) {
                bodies[k].force += own.force;
                bodies[k].moment += own.moment;
            }
            true
        });
        let snapped = before - self.ties.len();
        self.out.snapped += snapped;
        // They meet like any others from now on.
        self.has_snapped |= snapped > 0;
    }

    /// Counts the blows that ended, says which grains broke, and shares out
    /// the water.
    pub(super) fn strike(&mut self, time: f64) {
        let mut ended = std::mem::take(&mut self.ended);
        ended.clear();
        self.contacts.ended(&self.parts, &self.bodies, &mut ended);
        for blow in &ended {
            if time >= self.settings.measured_from {
                blows::add(&mut self.blows, blow);
            }
            let Some(breaks) = self.study.more.breaks else {
                continue;
            };
            // Two grains share it, a wall takes nothing.
            let share = if blow.bodies[1].is_some() { 0.5 } else { 1.0 };
            for b in blow.bodies.iter().flatten() {
                let b = &mut self.bodies[*b as usize];
                let energy = share * blow.energy / b.mass;
                let Some(strength) = b.strength.filter(|s| energy > FELT * s) else {
                    continue;
                };
                if energy < strength {
                    b.strength = Some(strength * breaks.stone.left(energy / strength));
                    continue;
                }
                b.strength = None;
                let size = stands_for(self.study, b.kind, b.size, breaks.coarser);
                self.out.broken.push(Broken {
                    time,
                    mass: b.mass,
                    size,
                    tenth: breaks.stone.tenth(energy, size),
                });
            }
        }
        self.ended = ended;
        if let Some(damp) = &self.study.more.damp {
            waters::settle(
                &mut self.contacts,
                &self.parts,
                &self.first,
                &mut self.bodies,
                damp,
            );
        }
    }

    /// The heat alone goes on in a heap at rest.
    pub(super) fn goes_on(
        &mut self,
        until: f64,
        go: &mut dyn FnMut(f64) -> bool,
    ) -> Result<(), ParticleError> {
        let Some(warm) = &self.study.more.warm else {
            return Ok(());
        };
        if !paths::is_at_rest(&self.bodies) {
            return Ok(());
        }
        self.warm_up(warm);
        let ways = paths::of(
            self.study,
            warm,
            &self.contacts,
            &self.parts,
            &self.bodies,
            &self.rules,
        );
        let mut t: Vec<f64> = self.bodies.iter().map(|b| b.temperature).collect();
        let mut stopped = false;
        let mut time = self.study.end;
        // In pieces, so that there is a curve.
        for _ in 0..LATER {
            let piece = (until - self.study.end) / LATER as f64;
            let part = (time - self.study.end) / (until - self.study.end);
            let went = ways.go_on(&mut t, piece, &mut |p| {
                stopped |= !go(part + p / LATER as f64);
                !stopped
            });
            if stopped {
                return Err(ParticleError::Stopped);
            }
            time += went;
            for (b, t) in self.bodies.iter_mut().zip(&t) {
                b.temperature = *t;
            }
            if let Some(last) = self.out.samples.last().cloned() {
                let temperature = self.mean_temperature();
                self.out.samples.push(Sample {
                    time,
                    temperature,
                    ..last
                });
            }
            if went < 0.999 * piece {
                break;
            }
        }
        self.frame(time);
        self.out.later = Some(time);
        Ok(())
    }
}

/// The size of what a grain stands for, m.
fn stands_for(study: &Study, kind: u32, size: f64, coarser: f64) -> f64 {
    study.kinds[kind as usize].shape.as_ball() * size / coarser
}

/// A new grain, with its strength when that is asked for.
pub(super) fn born(study: &Study, settings: &Settings, g: &Grain, id: u32) -> Body {
    let mut out = Body::new(study, g, id);
    out.strength = study.more.breaks.map(|b| {
        let size = stands_for(study, out.kind, out.size, b.coarser);
        b.stone.strength(size, settings.seed, id)
    });
    out
}
