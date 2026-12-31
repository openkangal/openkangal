// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sound outside at one frequency, from the pressure and the velocity on
//! the skin. Design: `docs/design/sound.md`, "Directions".

use super::equation::{map, pressures, with_image};
use super::skin::{Around, Skin};
use crate::{Medium, SoundError};
use kangal_field::vec3::{dot, sub, V3};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

const J: c64 = c64 { re: 0.0, im: 1.0 };

/// A swinging skin with the pressure it makes on itself.
#[derive(Clone, Debug)]
pub struct Radiator<'s> {
    pub skin: &'s Skin,
    pub medium: Medium,
    pub frequency: f64,
    /// Out of the body, one for each piece, as the pressure.
    pub velocity: Vec<c64>,
    pub pressure: Vec<c64>,
}

impl<'s> Radiator<'s> {
    pub fn of(
        skin: &'s Skin,
        medium: Medium,
        velocity: Vec<c64>,
        frequency: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Radiator<'s>, SoundError> {
        let velocities = [velocity];
        let found = pressures(skin, &medium, &velocities, frequency, stopped)?;
        let [velocity] = velocities;
        Ok(Radiator {
            skin,
            medium,
            frequency,
            velocity,
            pressure: found.into_iter().next().unwrap_or_default(),
        })
    }

    /// The power sent out: the mean over a turn of pressure times velocity.
    pub fn power(&self) -> f64 {
        let both = self.pressure.iter().zip(&self.velocity);
        (both.zip(&self.skin.pieces))
            .map(|((p, v), piece)| 0.5 * (p * v.conj()).re * piece.area)
            .sum()
    }

    /// The part of the power that a skin of this mean square velocity would
    /// send out as plane waves.
    pub fn efficiency(&self) -> f64 {
        let all = self.velocity.iter().zip(&self.skin.pieces);
        let square: f64 = all.map(|(v, p)| 0.5 * v.norm_sqr() * p.area).sum();
        self.power() / (self.medium.impedance() * square)
    }

    fn wave(&self) -> f64 {
        TAU * self.frequency / self.medium.speed
    }

    /// The pressure at points outside, a value for each.
    pub fn at(&self, points: &[V3]) -> Vec<c64> {
        let k = self.wave();
        let slope = -J * TAU * self.frequency * self.medium.density;
        let in_wall = self.skin.around == Around::InWall;
        map(points.len(), |i| {
            let mut sum = c64::default();
            for j in 0..self.skin.pieces.len() {
                // The second normal plays no part.
                let on = with_image(self.skin, j, points[i], [1.0, 0.0, 0.0], k);
                let source = on.single * slope * self.velocity[j];
                sum += if in_wall {
                    source * -2.0
                } else {
                    on.double * self.pressure[j] - source
                };
            }
            sum
        })
    }

    /// What the pressure times the distance from the middle of the skin tends
    /// to far away, for directions of length one.
    pub fn far(&self, directions: &[V3]) -> Vec<c64> {
        let k = self.wave();
        let slope = -J * TAU * self.frequency * self.medium.density;
        let in_wall = self.skin.around == Around::InWall;
        let one = |d: V3| {
            let mut sum = c64::default();
            for (j, piece) in self.skin.pieces.iter().enumerate() {
                let mut phase = c64::default();
                for y in piece.points() {
                    phase += c64::from_polar(1.0, k * dot(d, sub(y, self.skin.centre)));
                }
                let source = slope * self.velocity[j];
                let by = if in_wall {
                    source * -2.0
                } else {
                    J * (k * dot(d, piece.normal)) * self.pressure[j] - source
                };
                sum += phase * by * (piece.area / (12.0 * PI));
            }
            sum
        };
        map(directions.len(), |i| {
            let d = directions[i];
            let mut sum = one(d);
            if let Some((plane, sign)) = &self.skin.mirror {
                // Seen from the image of the direction, whose distances are
                // counted from the image of the middle.
                let turned = plane.turned(d);
                let twice = 2.0 * plane.before(self.skin.centre);
                let later = k * twice * dot(d, plane.normal);
                sum += one(turned) * c64::from_polar(*sign, -later);
            }
            sum
        })
    }
}

/// The points that lie inside the body, or behind the plane or the wall:
/// there is no sound to ask for.
pub fn inside(skin: &Skin, points: &[V3]) -> Vec<bool> {
    let first = &skin.pieces[0];
    map(points.len(), |i| {
        let x = points[i];
        if skin.around == Around::InWall {
            return dot(sub(x, first.centre), first.normal) < 0.0;
        }
        if skin.mirror.as_ref().is_some_and(|m| m.0.before(x) < 0.0) {
            return true;
        }
        // The closed skin is seen under the whole solid angle from inside.
        // The image closes one that is open to the floor; its triangles are
        // seen from the image of the point.
        let mut seen = 0.0;
        for piece in &skin.pieces {
            let of = |x: V3| super::influence::influence(piece, x, piece.normal, 0.0);
            seen += of(x).double.re;
            if let Some((plane, _)) = &skin.mirror {
                seen += of(plane.image(x)).double.re;
            }
        }
        seen < -0.5
    })
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
