// SPDX-License-Identifier: AGPL-3.0-or-later
//! What floats and where it comes to rest: the middle of its weight over that of the water it
//! drives away. The liquid of a tank stays level, so its middle moves with the lean.

use crate::skin::{axes_of, Below, Skin};
use crate::FloatError;
use glam::{DMat2, DVec2, DVec3};

/// A room with liquid that finds its own level.
#[derive(Clone, Debug, PartialEq)]
pub struct Tank {
    pub skin: Skin,
    pub volume: f64,
    pub density: f64,
}

/// A thing that floats.
#[derive(Clone, Debug, PartialEq)]
pub struct Craft {
    /// What the water touches when it is all under.
    pub hull: Skin,
    /// Of the water.
    pub density: f64,
    /// All that weighs but the tanks, and its middle.
    pub mass: f64,
    pub middle: DVec3,
    pub tanks: Vec<Tank>,
}

/// How it lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// The way up as the craft sees it, and how high the water stands along it.
    pub up: DVec3,
    pub level: f64,
    pub below: Below,
    /// The middle of all weight, the liquid in the tanks with it.
    pub middle: DVec3,
    /// How strongly it turns back, as a length ("metacentric height"): the least and the most,
    /// and the direction it leans to for each. Below 0 it tips over.
    pub holds: [f64; 2],
    pub ways: [DVec3; 2],
}

impl Rest {
    pub fn stands(&self) -> bool {
        self.holds[0] > 0.0
    }

    /// How deep a point lies under water.
    pub fn depth(&self, point: DVec3) -> f64 {
        self.level - self.up.dot(point)
    }
}

/// So far it leans at most in one round, rad.
const LEAN: f64 = 0.2;
/// The middles stand over each other to this part of the length.
const KEPT: f64 = 1e-10;
const ROUNDS: usize = 300;

/// The two values of a symmetric matrix, the least first, and their directions.
fn parted(m: DMat2) -> ([f64; 2], [DVec2; 2]) {
    let (a, b, c) = (m.x_axis.x, m.y_axis.y, 0.5 * (m.x_axis.y + m.y_axis.x));
    let turn = 0.5 * (2.0 * c).atan2(a - b);
    let first = DVec2::new(turn.cos(), turn.sin());
    let second = first.perp();
    let of = |v: DVec2| v.dot(m * v);
    // `first` goes with the greater one.
    ([of(second), of(first)], [second, first])
}

/// The craft with the way up `up`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lying {
    pub level: f64,
    pub below: Below,
    pub middle: DVec3,
    /// Along the directions of [`axes_of`].
    pub holds: DMat2,
}

impl Craft {
    pub fn weight(&self) -> f64 {
        let tanks = self.tanks.iter().map(|t| t.volume * t.density);
        self.mass + tanks.sum::<f64>()
    }

    /// Refuses what cannot float.
    pub fn check(&self) -> Result<(), FloatError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !(good(self.density) && good(self.weight()) && self.mass >= 0.0)
            || !self.middle.is_finite()
        {
            return Err(FloatError::BadInput);
        }
        for t in &self.tanks {
            let fits = (0.0..=t.skin.volume()).contains(&t.volume);
            if !(t.density >= 0.0 && t.density.is_finite() && fits) {
                return Err(FloatError::BadInput);
            }
            if t.skin.gap() > 1e-6 {
                return Err(FloatError::Open);
            }
        }
        if self.hull.triangles.is_empty() || self.hull.gap() > 1e-6 {
            return Err(FloatError::Open);
        }
        if self.weight() >= self.density * self.hull.volume() {
            return Err(FloatError::Sinks);
        }
        Ok(())
    }

    /// At the depth at which the water carries it.
    pub(crate) fn lying(&self, up: DVec3) -> Result<Lying, FloatError> {
        let weight = self.weight();
        let volume = weight / self.density;
        let level = self.hull.level(up, volume).ok_or(FloatError::Sinks)?;
        let below = self.hull.below(up, level);
        let mut middle = self.middle * self.mass;
        let mut second = below.second;
        for t in &self.tanks {
            let at = t.skin.level(up, t.volume).ok_or(FloatError::BadInput)?;
            let own = t.skin.below(up, at);
            middle += own.middle * (t.volume * t.density);
            // Its surface moves the wrong way.
            second -= own.second * (t.density / self.density);
        }
        let middle = middle / weight;
        let over = (below.middle - middle).dot(up);
        Ok(Lying {
            level,
            below,
            middle,
            holds: second * volume.recip() + DMat2::from_diagonal(DVec2::splat(over)),
        })
    }

    fn told(&self, up: DVec3, l: &Lying) -> Rest {
        let axes = axes_of(up);
        let (holds, ways) = parted(l.holds);
        Rest {
            up,
            level: l.level,
            below: l.below,
            middle: l.middle,
            holds,
            ways: ways.map(|w| axes[0] * w.x + axes[1] * w.y),
        }
    }

    /// The rest place next to `up`; it may be one it tips from ([`Rest::stands`]).
    pub fn rest(&self, up: DVec3) -> Result<Rest, FloatError> {
        self.check()?;
        let length = self.length();
        let mut up = up.normalize();
        for _ in 0..ROUNDS {
            let l = self.lying(up)?;
            let axes = axes_of(up);
            let aside = l.middle - l.below.middle;
            let off = DVec2::from(axes.map(|a| aside.dot(a)));
            if off.length() < KEPT * length {
                return Ok(self.told(up, &l));
            }
            let (holds, ways) = parted(l.holds);
            let by = |k: usize| ways[k] * (ways[k].dot(off) / clear(holds[k], length));
            up = leaned(up, axes, by(0) + by(1));
        }
        Err(FloatError::NoRest)
    }

    /// The rest place it comes to from `up` when it is let go: always one it stands at. It
    /// goes down in what the weight and the water have stored.
    pub fn settles(&self, up: DVec3) -> Result<Rest, FloatError> {
        self.check()?;
        let length = self.length();
        let mut up = up.normalize();
        let mut l = self.lying(up)?;
        let stored = |up: DVec3, l: &Lying| (l.middle - l.below.middle).dot(up);
        for _ in 0..ROUNDS {
            let axes = axes_of(up);
            let aside = l.middle - l.below.middle;
            let off = DVec2::from(axes.map(|a| aside.dot(a)));
            let (holds, ways) = parted(l.holds);
            if off.length() < KEPT * length {
                if holds[0] > 0.0 {
                    return Ok(self.told(up, &l));
                }
                // On the edge: a small push over it.
                up = leaned(up, axes, ways[0] * 0.02);
                l = self.lying(up)?;
                continue;
            }
            let by = |k: usize| ways[k] * (ways[k].dot(off) / clear(holds[k].abs(), length));
            let mut lean = by(0) + by(1);
            let before = stored(up, &l);
            // To rounding the last steps may not fall any more.
            let allowed = before + 1e-13 * length;
            let mut next = leaned(up, axes, lean);
            let mut then = self.lying(next)?;
            for _ in 0..30 {
                if stored(next, &then) <= allowed {
                    break;
                }
                lean *= 0.5;
                next = leaned(up, axes, lean);
                then = self.lying(next)?;
            }
            (up, l) = (next, then);
        }
        Err(FloatError::NoRest)
    }

    /// Along its longest side.
    pub(crate) fn length(&self) -> f64 {
        let spans = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| {
            let [low, high] = self.hull.reach(a);
            high - low
        });
        spans.into_iter().fold(0.0, kangal_field::larger)
    }
}

/// `holds`, away from 0 so that a lean stays a number.
fn clear(holds: f64, length: f64) -> f64 {
    let least = 1e-9 * length;
    match holds.abs() < least {
        true => least,
        false => holds,
    }
}

/// `up` after a lean by `by`, rad along the axes, no more than [`LEAN`].
fn leaned(up: DVec3, axes: [DVec3; 2], by: DVec2) -> DVec3 {
    let by = by.clamp_length_max(LEAN);
    (up - axes[0] * by.x - axes[1] * by.y).normalize()
}
