// SPDX-License-Identifier: AGPL-3.0-or-later
//! What errors of making and mounting do to a lens: each error alone, and
//! many lenses with all errors by chance (W. Smith, Modern Optical
//! Engineering, chapter on tolerances).

use super::beam::{even_places, Beam, Sight};
use super::image::best_focus;
use super::System;
use crate::error::OpticsError;
use crate::polynomial::Bend;
use crate::random::Random;
use std::f64::consts::TAU;

/// How far each value may be off, to both sides; 0: exact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Errors {
    /// Of a radius, as a part of it.
    pub radius: f64,
    /// Of a thickness or a distance, mm.
    pub distance: f64,
    /// Of a surface across the axis, mm.
    pub shift: f64,
    /// Of a surface, radians.
    pub tilt: f64,
    /// Of an index.
    pub index: f64,
    /// Of the shape: a saddle that is so high at the rim, mm.
    pub shape: f64,
}

/// One value that can be off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    Radius,
    Distance,
    Shift,
    Tilt,
    Index,
    Shape,
}

impl Off {
    pub const ALL: [Off; 6] = [
        Off::Radius,
        Off::Distance,
        Off::Shift,
        Off::Tilt,
        Off::Index,
        Off::Shape,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Off::Radius => "Radius",
            Off::Distance => "Distance behind",
            Off::Shift => "Beside the axis",
            Off::Tilt => "Tilt",
            Off::Index => "Index behind",
            Off::Shape => "Shape",
        }
    }
}

impl Errors {
    pub fn of(&self, what: Off) -> f64 {
        match what {
            Off::Radius => self.radius,
            Off::Distance => self.distance,
            Off::Shift => self.shift,
            Off::Tilt => self.tilt,
            Off::Index => self.index,
            Off::Shape => self.shape,
        }
    }
}

/// How a lens is judged: the radius of its spots.
#[derive(Clone, Debug)]
pub struct Judged<'a> {
    pub beam: Beam,
    /// Wavelengths, the main one first.
    pub nm: &'a [f64],
    /// How much each of them counts.
    pub weights: &'a [f64],
    pub angles: &'a [f64],
    /// Rings of rays.
    pub rings: usize,
    /// The plane of the picture; none: each lens is focused anew.
    pub plane: Option<f64>,
}

/// What an error alone does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    pub surface: usize,
    pub what: Off,
    /// The radius of the spots with the error to one side and to the other.
    pub radii: [f64; 2],
}

impl Effect {
    /// The larger growth of the spot beyond `sound`.
    pub fn worse(&self, sound: f64) -> f64 {
        (self.radii[0].max(self.radii[1]) - sound).max(0.0)
    }
}

impl Judged<'_> {
    /// The mean square radius of the spots of all angles together.
    pub fn radius(&self, system: &System) -> Result<f64, OpticsError> {
        let sight = Sight::new(system, self.beam, self.nm)?.weighted(self.weights)?;
        let places = even_places(self.rings);
        let bundles: Vec<_> = (self.angles.iter())
            .map(|a| sight.bundle(*a, &places))
            .collect();
        let z = match self.plane {
            Some(z) => z,
            None => best_focus(&bundles)?,
        };
        let mut sum = 0.0;
        for b in &bundles {
            sum += b.spot(z)?.radius.powi(2);
        }
        Ok((sum / bundles.len().max(1) as f64).sqrt())
    }

    /// Each error of `errors` alone, on every surface where it does something.
    pub fn effects(&self, system: &System, errors: &Errors) -> Result<Vec<Effect>, OpticsError> {
        let mut out = Vec::new();
        for surface in 0..system.surfaces.len() {
            for what in Off::ALL {
                let most = errors.of(what);
                if most == 0.0 || !matters(system, surface, what) {
                    continue;
                }
                let with = |amount: f64| {
                    let mut own = system.clone();
                    put(&mut own, surface, what, amount, 0.0);
                    self.radius(&own)
                };
                out.push(Effect {
                    surface,
                    what,
                    radii: [with(-most)?, with(most)?],
                });
            }
        }
        Ok(out)
    }

    /// The radii of the spots of `count` lenses with all errors by chance,
    /// evenly within their limits, from the best lens to the worst. A lens
    /// no light comes through counts as endless.
    pub fn trials(
        &self,
        system: &System,
        errors: &Errors,
        count: usize,
        seed: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, OpticsError> {
        self.trials_by(system, &|_, what| errors.of(what), count, seed, stopped)
    }

    /// The same with an error of its own for each surface and kind.
    pub fn trials_by(
        &self,
        system: &System,
        most: &dyn Fn(usize, Off) -> f64,
        count: usize,
        seed: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, OpticsError> {
        let mut out = Vec::with_capacity(count);
        for trial in 0..count {
            if stopped() {
                return Err(OpticsError::Stopped);
            }
            let mut chance = Random::row(seed, trial as u64);
            let mut own = system.clone();
            for surface in 0..system.surfaces.len() {
                for what in Off::ALL {
                    // Drawn also when nothing comes of it: the other errors
                    // stay the same when one is left out.
                    let (amount, turn) = (chance.either(), TAU * chance.part());
                    let most = most(surface, what);
                    if most != 0.0 && matters(system, surface, what) {
                        put(&mut own, surface, what, amount * most, turn);
                    }
                }
            }
            out.push(self.radius(&own).unwrap_or(f64::INFINITY));
        }
        out.sort_unstable_by(f64::total_cmp);
        Ok(out)
    }
}

/// How far one value may be off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub surface: usize,
    pub what: Off,
    pub most: f64,
    /// Could it be off farther without doing its whole part? Then `most` is
    /// where the search ended.
    pub is_free: bool,
}

/// Halvings of the search for a limit.
const HALVINGS: usize = 14;
/// Limits are looked for up to so many times the usual error.
const UP_TO: f64 = 10.0;

impl Judged<'_> {
    /// How far each value may be off for spots of the radius `allowed` when
    /// all errors come together. Their squares add up, so each gets the same
    /// part of the square that is left; `usual` says which errors there are
    /// and what is easily made.
    pub fn limits(
        &self,
        system: &System,
        usual: &Errors,
        allowed: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Limit>, OpticsError> {
        let sound = self.radius(system)?;
        if !(allowed.is_finite() && allowed > sound) {
            return Err(OpticsError::Search(format!(
                "without any error the spots have a radius of {sound:.4} mm already: allow more than that"
            )));
        }
        let all: Vec<(usize, Off)> = (0..system.surfaces.len())
            .flat_map(|i| Off::ALL.map(|what| (i, what)))
            .filter(|(i, what)| usual.of(*what) > 0.0 && matters(system, *i, *what))
            .collect();
        let share = (allowed * allowed - sound * sound) / all.len().max(1) as f64;
        let most = (sound * sound + share).sqrt();
        let mut out = Vec::with_capacity(all.len());
        for (surface, what) in all {
            if stopped() {
                return Err(OpticsError::Stopped);
            }
            // Is the spot still small enough with the error to both sides?
            let fits = |amount: f64| {
                [-amount, amount].iter().all(|a| {
                    let mut own = system.clone();
                    put(&mut own, surface, what, *a, 0.0);
                    self.radius(&own).is_ok_and(|r| r <= most)
                })
            };
            let end = UP_TO * usual.of(what);
            let is_free = fits(end);
            let (mut low, mut high) = (0.0, end);
            if is_free {
                low = end;
            } else {
                // Limits differ by powers of ten: halve their logarithm.
                let mut near = 1e-3 * end;
                if fits(near) {
                    for _ in 0..HALVINGS {
                        let half = (near * high).sqrt();
                        if fits(half) {
                            near = half;
                        } else {
                            high = half;
                        }
                    }
                    low = near;
                }
            }
            out.push(Limit {
                surface,
                what,
                most: low,
                is_free,
            });
        }
        Ok(out)
    }
}

/// What all errors together are expected to make of the radius `sound`: they
/// seldom come all to the worse side, so their squares add up.
pub fn expected(sound: f64, effects: &[Effect]) -> f64 {
    let square: f64 = effects.iter().map(|e| e.worse(sound).powi(2)).sum();
    sound + square.sqrt()
}

/// The radius `part` (0 to 1) of the `sorted` lenses stay within.
pub fn within(sorted: &[f64], part: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let at = (part * sorted.len() as f64).ceil() as usize;
    sorted.get(at.saturating_sub(1).min(last)).copied()
}

fn matters(system: &System, i: usize, what: Off) -> bool {
    let s = &system.surfaces[i];
    // A plane with the same on both sides is the stop, not a surface.
    let bends = s.mirror || system.media[i] != system.media[i + 1];
    match what {
        Off::Radius => bends && s.shape.curvature != 0.0,
        Off::Distance => i + 1 < system.surfaces.len(),
        Off::Index => !s.mirror && !system.media[i + 1].is_air(),
        Off::Shift => bends && (s.shape.curvature != 0.0 || s.shape.has_terms()),
        Off::Tilt | Off::Shape => bends,
    }
}

/// Puts an error into the system; `turn` is the direction of those that have
/// one, from y on.
fn put(system: &mut System, i: usize, what: Off, amount: f64, turn: f64) {
    let (sin, cos) = turn.sin_cos();
    match what {
        Off::Radius => system.surfaces[i].shape.curvature /= 1.0 + amount,
        Off::Distance => {
            for s in &mut system.surfaces[i + 1..] {
                s.place += amount;
            }
        }
        Off::Index => system.media[i + 1].off += amount,
        Off::Shift => {
            let shift = &mut system.surfaces[i].moved.shift;
            shift.y += amount * cos;
            shift.x += amount * sin;
        }
        Off::Tilt => {
            let tilt = &mut system.surfaces[i].moved.tilt;
            tilt[0] += amount * cos;
            tilt[1] += amount * sin;
        }
        Off::Shape => {
            let s = &mut system.surfaces[i];
            let rim = if s.clear.is_finite() { s.clear } else { 10.0 };
            let (sin, cos) = (2.0 * turn).sin_cos();
            // A saddle: x² − y², turned.
            let terms = vec![
                0.0,
                0.0,
                0.0,
                amount * cos,
                2.0 * amount * sin,
                -amount * cos,
            ];
            s.moved.bend = Bend::new(rim, terms);
        }
    }
}
