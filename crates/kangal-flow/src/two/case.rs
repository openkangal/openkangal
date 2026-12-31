// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two fluids in one room are computed from. SI units.

use super::start::Filled;
use crate::{FlowError, Mesh, Place};
use glam::DVec3;
use std::sync::Arc;

/// One of the two fluids; its density stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matter {
    /// kg/m³
    pub density: f64,
    /// Pa s
    pub viscosity: f64,
}

impl Matter {
    /// Water at 20 °C.
    pub const WATER: Matter = Matter {
        density: 998.2,
        viscosity: 1.002e-3,
    };
    /// Air at 20 °C and 1 bar.
    pub const AIR: Matter = Matter {
        density: 1.204,
        viscosity: 1.82e-5,
    };
}

/// The pull of the surface on itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tension {
    /// N/m
    pub strength: f64,
    /// Between wall and surface, through the liquid, rad: small where it wets the wall.
    pub angle: f64,
}

/// What happens where the room is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// Still gas of this pressure behind it, Pa over that around; what comes back in is gas.
    Open(f64),
    /// So much volume a second enters, m³/s, negative: leaves; `liquid` is its share of
    /// liquid when it enters.
    Passes {
        volume: f64,
        liquid: f64,
        from: f64,
        to: f64,
    },
    /// The liquid goes on behind it, up to a level.
    Level(Level),
}

/// Liquid that stands behind an end, with still gas above it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// Of the gas, Pa over that around.
    pub pressure: f64,
    /// Against the weight.
    pub up: DVec3,
    /// Of the surface along `up` from the zero of the drawing, m.
    pub height: f64,
    /// What comes from inside goes on without being thrown back.
    pub swallows: bool,
    /// Comes in from outside.
    pub wave: Option<Wave>,
}

/// An even wave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// From the still level to the crest, m.
    pub height: f64,
    /// s
    pub period: f64,
}

/// How gas that is shut in gives way: `p V^power` stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cushion {
    /// The pressure around, Pa absolute.
    pub around: f64,
    /// 1: it stays as warm as it is; about 1.4 for air that has no time to give its heat away.
    pub power: f64,
}

/// How the room is moved: its acceleration, m/s², at a time.
#[derive(Clone)]
pub struct Moved(pub Arc<dyn Fn(f64) -> DVec3 + Send + Sync>);

impl std::fmt::Debug for Moved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Moved")
    }
}

/// The pull on every kilogram.
#[derive(Clone, Debug, Default)]
pub struct Pulls {
    /// m/s²
    pub weight: DVec3,
    /// The flow is told as seen from the room.
    pub moved: Option<Moved>,
}

impl Pulls {
    pub(super) fn at(&self, time: f64) -> DVec3 {
        self.weight - self.moved.as_ref().map_or(DVec3::ZERO, |m| (m.0)(time))
    }
}

/// The two fluids and their room.
#[derive(Clone, Debug)]
pub struct TwoFluids {
    pub liquid: Matter,
    pub gas: Matter,
    pub pulls: Pulls,
    pub tension: Option<Tension>,
    /// Openings and sides of the box that are not closed; all others are walls.
    pub ends: Vec<(Place, End)>,
    /// The fluids stick to the walls; else they slide along them.
    pub sticks: bool,
    /// Where the liquid is at the start: in any of these.
    pub start: Vec<Filled>,
    /// `None`: gas that is shut in keeps its volume.
    pub cushion: Option<Cushion>,
}

/// How long it is followed and what is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runs {
    /// s
    pub time: f64,
    /// Moments whose picture is kept, with the first and the last.
    pub moments: usize,
    /// Points of the curves over the time.
    pub samples: usize,
    /// Part of a cell the flow may cross in a step.
    pub courant: f64,
}

impl Default for Runs {
    fn default() -> Runs {
        Runs {
            time: 1.0,
            moments: 20,
            samples: 200,
            courant: 0.3,
        }
    }
}

impl Level {
    fn can_be(&self, weight: DVec3) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let wave = (self.wave).is_none_or(|w| good(w.height) && good(w.period));
        let up = self.up.try_normalize();
        // A level is square to the weight.
        let holds = up.is_some_and(|u| -weight.dot(u) > 0.999 * weight.length());
        self.pressure.is_finite() && self.height.is_finite() && wave && holds
    }
}

impl TwoFluids {
    pub(super) fn check(&self, mesh: &Mesh, runs: &Runs) -> Result<(), FlowError> {
        let bad = |why| Err(FlowError::BadInput(why));
        let good = |v: f64| v > 0.0 && v.is_finite();
        if mesh.fluid == 0 {
            return Err(FlowError::Empty);
        }
        if mesh.sector.is_some() {
            return bad("a part of a ring: two fluids need the whole room");
        }
        if !(good(self.liquid.density) && good(self.gas.density)) {
            return bad("the density of a fluid");
        }
        if self.liquid.density < self.gas.density {
            return bad("the liquid is lighter than the gas");
        }
        let thick = |m: &Matter| m.viscosity >= 0.0 && m.viscosity.is_finite();
        if !(thick(&self.liquid) && thick(&self.gas)) {
            return bad("the viscosity of a fluid");
        }
        if let Some(t) = &self.tension {
            let angle = (0.0..=std::f64::consts::PI).contains(&t.angle);
            if !(t.strength >= 0.0 && t.strength.is_finite() && angle) {
                return bad("the surface tension or its angle at the wall");
            }
        }
        if !self.pulls.weight.is_finite() {
            return bad("the weight");
        }
        if !good(runs.time) || runs.samples == 0 || runs.moments < 2 {
            return bad("the time it is followed");
        }
        if !(good(runs.courant) && runs.courant <= 0.5) {
            return bad("the part of a cell crossed in a step");
        }
        if let Some(c) = &self.cushion {
            if !(good(c.around) && (1.0..=2.0).contains(&c.power)) {
                return bad("the pressure around, or how the gas that is shut in gives way");
            }
        }
        let places = mesh.places();
        for (place, end) in &self.ends {
            if !places.contains(place) {
                return Err(FlowError::UnknownPlace(*place));
            }
            match end {
                End::Open(p) if !p.is_finite() => return bad("the pressure at an opening"),
                End::Passes { volume, liquid, .. }
                    if !volume.is_finite() || !(0.0..=1.0).contains(liquid) =>
                {
                    return bad("what enters at an opening")
                }
                End::Level(level) if !level.can_be(self.pulls.weight) => {
                    return bad("the level at an end, its wave, or a weight that holds it")
                }
                End::Level(_) if self.pulls.moved.is_some() => {
                    return bad("a level at an end of a room that moves")
                }
                _ => {}
            }
        }
        if let Some(open) = (places.iter())
            .find(|p| matches!(p, Place::Opening(_)) && !self.ends.iter().any(|e| e.0 == **p))
        {
            return Err(FlowError::NoCondition(*open));
        }
        let is_free = |e: &(Place, End)| matches!(e.1, End::Open(_) | End::Level(_));
        if !self.ends.iter().any(is_free) {
            // Neither fluid can be pressed together.
            let sum: f64 = (self.ends.iter())
                .map(|e| match e.1 {
                    End::Passes { volume, .. } => volume,
                    End::Open(_) | End::Level(_) => 0.0,
                })
                .sum();
            let any = |e: &(Place, End)| matches!(e.1, End::Passes { volume, .. } if volume != 0.0);
            let one = self.ends.iter().filter(|e| any(e)).count() == 1;
            // Gas that is shut in can give way.
            if self.cushion.is_none() && (sum != 0.0 || one) {
                return Err(FlowError::Unbalanced(sum));
            }
        }
        Ok(())
    }
}
