// SPDX-License-Identifier: AGPL-3.0-or-later
//! A turning wheel of slender blades that the cells do not know: a disc that pushes and turns the
//! fluid by the chords, the angles and the lift of its blades
//! (docs/design/flow-case.md, "Bladed discs").

mod acting;
mod rings;

pub(crate) use acting::Rotors;
pub use rings::{by_rings, held_by_rings, RingLoad};

use crate::FlowError;
use glam::DVec3;
use std::f64::consts::{FRAC_2_PI, TAU};

/// Lift and drag numbers of the section of a blade by its angle to the flow, rad. Beyond the
/// largest lift both stay as they are there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foil {
    /// Of the lift, 1/rad; a thin section has 2 pi.
    pub slope: f64,
    /// Where it lifts nothing.
    pub none: f64,
    /// The largest lift number, to both sides.
    pub most: f64,
    pub drag: f64,
    /// What the drag number grows by with the square of the angle, 1/rad².
    pub grows: f64,
}

impl Foil {
    /// Lift, drag, and whether the angle lies beyond the largest lift.
    pub fn at(&self, angle: f64) -> (f64, f64, bool) {
        let far = self.most / self.slope;
        let own = (angle - self.none).clamp(-far, far);
        let beyond = (angle - self.none).abs() > far;
        let angle = own + self.none;
        (
            self.slope * own,
            self.drag + self.grows * angle * angle,
            beyond,
        )
    }
}

/// A blade at a radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// m
    pub radius: f64,
    pub chord: f64,
    /// From the plane it turns in, rad.
    pub angle: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BladedDisc {
    pub middle: DVec3,
    /// Unit; the way it pushes the fluid.
    pub toward: DVec3,
    /// rad/s about `toward` by the right hand; below 0 the other way round. The blades are set
    /// for the way it turns.
    pub turns: f64,
    pub blades: u32,
    /// m, along the axis; three cells or more.
    pub thickness: f64,
    /// From the hub to the tip.
    pub stations: Vec<Station>,
    pub foil: Foil,
    /// The load falls to nothing at the tips, as that of single blades does.
    pub tip_loss: bool,
    /// All blades are turned by this, rad: where they begin, when a thrust is held.
    pub turned: f64,
    /// N; the blades are turned until the disc pushes so much.
    pub held: Option<f64>,
}

/// What the blades do to the fluid on a square metre of their disc.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// The way it pushes, and around the way it turns, Pa.
    pub through: f64,
    pub around: f64,
    pub beyond: bool,
}

/// What a disc came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiscSeen {
    /// N on the fluid, and N m; the shaft gives them.
    pub thrust: f64,
    pub moment: f64,
    /// W
    pub power: f64,
    /// The mean speed of the fluid through the disc, m/s.
    pub through: f64,
    /// By this the blades are turned, rad.
    pub turned: f64,
    /// The part of the disc where the angle lies beyond the largest lift.
    pub beyond: f64,
}

impl BladedDisc {
    /// The part of the load that is left at the tip, where the fluid goes round it: Prandtl's
    /// and Glauert's. `sine`: of the angle of the flow to the plane of turning.
    fn left(&self, radius: f64, sine: f64) -> f64 {
        if !self.tip_loss {
            return 1.0;
        }
        let far = f64::from(self.blades) * (self.tip() - radius).max(0.0);
        let sine = sine.abs().max(1e-6);
        FRAC_2_PI * (-far / (2.0 * radius * sine)).exp().min(1.0).acos()
    }

    pub fn hub(&self) -> f64 {
        self.stations.first().map_or(0.0, |s| s.radius)
    }

    pub fn tip(&self) -> f64 {
        self.stations.last().map_or(0.0, |s| s.radius)
    }

    /// Chord and angle at a radius, straight between two stations.
    fn blade(&self, radius: f64) -> [f64; 2] {
        let k = self.stations.partition_point(|s| s.radius <= radius);
        let last = self.stations.len() - 1;
        let (a, b) = (
            self.stations[k.saturating_sub(1)],
            self.stations[k.min(last)],
        );
        let wide = b.radius - a.radius;
        let t = if wide > 0.0 {
            (radius - a.radius) / wide
        } else {
            0.0
        };
        [
            a.chord + (b.chord - a.chord) * t,
            a.angle + (b.angle - a.angle) * t,
        ]
    }

    /// The part of a ring that is blade.
    fn solid(&self, radius: f64) -> f64 {
        f64::from(self.blades) * self.blade(radius)[0] / (TAU * radius)
    }

    /// `through`: the fluid that way, `whirl`: around the way the disc turns, both in it, m/s;
    /// `turned`: all blades by so much more.
    pub fn load(&self, radius: f64, [through, whirl]: [f64; 2], density: f64, turned: f64) -> Load {
        let past = self.turns.abs() * radius - whirl;
        let (sine, cosine) = through.atan2(past).sin_cos();
        let angle = self.blade(radius)[1] + turned - through.atan2(past);
        let (lift, drag, beyond) = self.foil.at(angle);
        let push = 0.5 * density * (through * through + past * past);
        let own = self.solid(radius) * push * self.left(radius, sine);
        Load {
            through: own * (lift * cosine - drag * sine),
            around: own * (lift * sine + drag * cosine),
            beyond,
        }
    }

    pub(crate) fn check(&self) -> Result<(), FlowError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let rising = self.stations.windows(2).all(|w| w[1].radius > w[0].radius);
        let whole = |s: &Station| good(s.radius) && good(s.chord) && s.angle.is_finite();
        let foil = &self.foil;
        let asked = [
            (
                self.stations.len() > 1 && rising && self.stations.iter().all(whole),
                "the blades of a disc: two radii or more, each farther out than the last",
            ),
            (self.blades > 0, "the number of blades of a disc"),
            (good(self.thickness), "the thickness of a disc of blades"),
            (
                (self.toward.length() - 1.0).abs() < 1e-6 && self.middle.is_finite(),
                "the axis of a disc of blades",
            ),
            (
                self.turns.is_finite() && self.turns != 0.0,
                "how fast a disc of blades turns",
            ),
            (
                good(foil.slope) && good(foil.most) && foil.drag >= 0.0 && foil.grows >= 0.0,
                "the lift and drag of the blades of a disc",
            ),
            (
                self.held.is_none_or(good) && self.turned.is_finite(),
                "the thrust a disc of blades is held at",
            ),
        ];
        match asked.into_iter().find(|a| !a.0) {
            Some((_, name)) => Err(FlowError::BadInput(name)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../blades_tests.rs"]
mod tests;
