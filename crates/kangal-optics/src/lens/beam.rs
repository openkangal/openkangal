// SPDX-License-Identifier: AGPL-3.0-or-later
//! The light that goes into a lens, and real rays that fill its stop evenly.

use super::first_order::FirstOrder;
use super::image::{Bundle, End};
use super::{Colour, Lost, System};
use crate::error::OpticsError;
use crate::surface::Ray;
use glam::DVec3;
use std::f64::consts::TAU;

/// The light of an object square to the axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// The diameter of the entrance pupil, mm; 0: what the stop lets through.
    pub width: f64,
    /// How far the object stands before the first surface; endless for
    /// light that comes in parallel.
    pub distance: f64,
}

impl Beam {
    pub fn parallel(width: f64) -> Beam {
        Beam {
            width,
            distance: f64::INFINITY,
        }
    }
}

/// `rings` rings of places in a circle of radius 1, each for the same part of
/// its area.
pub fn even_places(rings: usize) -> Vec<[f64; 2]> {
    let rings = rings.max(1);
    let arms = (6 * rings).max(12).next_multiple_of(4);
    let mut out = Vec::with_capacity(rings * arms);
    for i in 0..rings {
        let r = ((i as f64 + 0.5) / rings as f64).sqrt();
        for k in 0..arms {
            // Every second ring turned by half a step; both sides are alike.
            let part = k as f64 + if i % 2 == 0 { 0.5 } else { 0.0 };
            let (s, c) = (TAU * part / arms as f64).sin_cos();
            out.push([r * s, r * c]);
        }
    }
    out
}

/// A system with a beam, ready to send rays through any place of its stop.
pub struct Sight<'s> {
    pub system: &'s System,
    pub beam: Beam,
    /// For the first colour.
    pub first: FirstOrder,
    /// The main wavelength first.
    pub colours: Vec<Colour>,
    /// How much each colour counts; usually all alike.
    pub weights: Vec<f64>,
}

/// Rounds of aiming at a place of the stop.
const ROUNDS: usize = 12;
/// How near a ray has to come, in parts of the opening.
const NEAR: f64 = 1e-7;

impl<'s> Sight<'s> {
    /// `nm`: the wavelengths, the main one first.
    pub fn new(system: &'s System, beam: Beam, nm: &[f64]) -> Result<Sight<'s>, OpticsError> {
        let colours = nm.iter().map(|nm| system.colour(*nm));
        let colours: Vec<Colour> = colours.collect::<Result<_, _>>()?;
        let main = colours.first().ok_or(OpticsError::Value("the colours"))?;
        Ok(Sight {
            system,
            beam,
            first: system.first_order(&beam, main)?,
            weights: vec![1.0; colours.len()],
            colours,
        })
    }

    /// Counts each colour by its weight: how strong it is, or how well what
    /// looks at the picture sees it.
    pub fn weighted(mut self, weights: &[f64]) -> Result<Sight<'s>, OpticsError> {
        let sound = weights.iter().all(|w| w.is_finite() && *w >= 0.0);
        let any = weights.iter().sum::<f64>() > 0.0;
        if weights.len() != self.colours.len() || !sound || !any {
            return Err(OpticsError::Value("the weight of a colour"));
        }
        self.weights = weights.to_vec();
        Ok(self)
    }

    /// The ray under `angle` that would go through the point `(x, y)` in the
    /// plane of the entrance pupil.
    pub(super) fn towards(&self, angle: f64, x: f64, y: f64) -> Ray {
        let at = DVec3::new(x, y, self.first.entrance);
        let start = self.system.surfaces[0].place;
        if self.beam.distance.is_infinite() {
            let along = DVec3::new(0.0, angle.sin(), angle.cos());
            // All start on one front of the wave, before the first surface.
            let before = (self.first.entrance - start).abs() + 4.0 * self.first.pupil;
            let middle = DVec3::Z * self.first.entrance;
            let on_front = at - along * (at - middle).dot(along);
            return Ray::new(on_front - along * before, along);
        }
        let place = start - self.beam.distance;
        let height = -angle.tan() * (self.first.entrance - place);
        let object = DVec3::new(0.0, height, place);
        let along = at - object;
        // The pupil may lie behind the object as seen by the light.
        Ray::new(object, if along.z < 0.0 { -along } else { along })
    }

    /// The ray under `angle` through the place `pupil` of the stop, in parts
    /// of the opening the beam fills. `None` when no ray gets there.
    pub fn ray(&self, angle: f64, pupil: [f64; 2], colour: &Colour) -> Option<Ray> {
        let [x, y] = pupil.map(|p| p * self.first.pupil);
        let stop = self.system.stop;
        let opening = self.first.opening;
        let middle = self.system.surfaces[stop].moved.shift;
        let mut aim = [x, y];
        for _ in 0..ROUNDS {
            let ray = self.towards(angle, aim[0], aim[1]);
            let path = self.system.follow(&ray, colour, stop + 1, false).ok()?;
            let there = *path.points.last()? - middle;
            // Height at the stop grows like that in the pupil.
            let off = [
                x * self.first.to_stop - there.x,
                y * self.first.to_stop - there.y,
            ];
            if off[0].hypot(off[1]) < NEAR * opening {
                return Some(ray);
            }
            aim[0] += off[0] / self.first.to_stop;
            aim[1] += off[1] / self.first.to_stop;
        }
        None
    }

    /// The rays under `angle` through `places` of the stop in every colour,
    /// each colour by its weight. What a rim or a body stops is left out and
    /// counted.
    pub fn bundle(&self, angle: f64, places: &[[f64; 2]]) -> Bundle {
        let mut out = Bundle {
            angle,
            ends: Vec::with_capacity(places.len() * self.colours.len()),
            sent: places.len() * self.colours.len(),
            sent_light: places.len() as f64 * self.weights.iter().sum::<f64>(),
        };
        for (k, colour) in self.colours.iter().enumerate() {
            for place in places {
                out.ends.extend(self.end(angle, *place, k, colour));
            }
        }
        out
    }

    /// What stops the rays under `angle` of the main colour: each with the
    /// number of rays it stops.
    pub fn stopped(&self, angle: f64, places: &[[f64; 2]]) -> Vec<(Lost, usize)> {
        let mut out: Vec<(Lost, usize)> = Vec::new();
        for place in places {
            let Some(ray) = self.ray(angle, *place, &self.colours[0]) else {
                continue;
            };
            let Err(why) = self.system.trace(&ray, &self.colours[0]) else {
                continue;
            };
            match out.iter_mut().find(|(w, _)| *w == why) {
                Some((_, count)) => *count += 1,
                None => out.push((why, 1)),
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1));
        out
    }

    /// The end of one ray.
    pub(super) fn end(
        &self,
        angle: f64,
        pupil: [f64; 2],
        number: usize,
        colour: &Colour,
    ) -> Option<End> {
        let ray = self.ray(angle, pupil, colour)?;
        let path = self.system.trace(&ray, colour).ok()?;
        Some(End {
            pupil,
            colour: number,
            at: *path.points.last()?,
            along: path.along,
            length: path.length,
            light: path.light * self.weights[number],
        })
    }

    /// The way of one ray for a picture: its start, every surface, and where
    /// it crosses the plane at `end`.
    pub fn drawn(&self, angle: f64, pupil: [f64; 2], colour: usize, end: f64) -> Vec<DVec3> {
        let Some(colour) = self.colours.get(colour) else {
            return Vec::new();
        };
        let Some(ray) = self.ray(angle, pupil, colour) else {
            return Vec::new();
        };
        let mut out = vec![ray.at];
        if let Ok(path) = self.system.trace(&ray, colour) {
            let last = path.points.last().copied().unwrap_or(ray.at);
            out.extend(path.points);
            let far = (end - last.z) / path.along.z;
            if far.is_finite() && far > 0.0 {
                out.push(last + path.along * far);
            }
        }
        out
    }
}
