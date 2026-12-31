// SPDX-License-Identifier: AGPL-3.0-or-later
//! Foam that crushes without going sideways: by the curve of a pressed
//! block, or by a surface that sees pressure from all sides. Poisson's ratio
//! is 0 before and while it crushes. Design: `docs/design/special-laws.md`,
//! "Foam".

use crate::pulls::split;
use crate::six::{double, elastic, equivalent, symmetric, trace, work, Six};
use crate::{not_negative, positive};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 7] = [
    strain("crushed strain xx"),
    strain("crushed strain yy"),
    strain("crushed strain zz"),
    strain("crushed strain yz"),
    strain("crushed strain xz"),
    strain("crushed strain xy"),
    strain("largest crushing"),
];
const CRUSHED: usize = 6;

/// `1 - V / V0` of a strain.
fn crushing(strain: &Six) -> f64 {
    -trace(strain).exp_m1()
}

/// Nothing goes sideways.
fn about(young: f64) -> About {
    About {
        numbers: &NUMBERS,
        shear: 0.5 * young,
        bulk: young / 3.0,
        shares_volume: false,
        needs_time: false,
        symmetric: true,
        // It is cut from the elastic stress, so it never rises faster.
        stiffens: false,
        lets_go: None,
    }
}

/// `young` times a strain without going sideways.
fn alone(young: f64, strain: &Six) -> Six {
    std::array::from_fn(|k| young * if k < 3 { strain[k] } else { 0.5 * strain[k] })
}

/// The strain left when the stress is let go.
fn left(young: f64, strain: &Six, stress: &Six) -> Six {
    std::array::from_fn(|k| strain[k] - stress[k] / young * if k < 3 { 1.0 } else { 2.0 })
}

fn held(young: f64, stress: &Six) -> f64 {
    0.5 * double(stress, stress) / young
}

/// Foam by the curve of a pressed block.
#[derive(Clone, Debug, PartialEq)]
pub struct Foam {
    /// Of the whole block, MPa.
    pub young: f64,
    /// `[crushing, pressure in MPa]` from 0 on. Beyond its last point the
    /// pressure rises by `young`: nothing is left to crush.
    pub crush: Vec<[f64; 2]>,
    /// What it bears pulled, MPa.
    pub pull: f64,
    /// 0: it stays crushed; 1: it springs back along its curve; between: the
    /// share of the pressure it gives back.
    pub returns: f64,
    /// `[speed of crushing by the second, factor of the pressure]`.
    pub faster: Vec<[f64; 2]>,
}

/// The value between points with straight lines; the ends hold beside them.
fn between(points: &[[f64; 2]], x: f64) -> f64 {
    let next = points.partition_point(|p| p[0] <= x);
    match (next.checked_sub(1).map(|k| points[k]), points.get(next)) {
        (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]),
        (Some(one), None) => one[1],
        (None, Some(one)) => one[1],
        (None, None) => 1.0,
    }
}

impl Foam {
    /// The pressure a foam of a metal or a stiff plastic starts to crush at,
    /// from the yield stress of the solid and the share of the room it fills.
    pub fn of_yielding(solid: f64, filled: f64) -> f64 {
        0.3 * solid * filled.powf(1.5)
    }

    /// The same of a foam like rubber, from the stiffness of the solid.
    pub fn of_bending(young: f64, filled: f64) -> f64 {
        0.05 * young * filled * filled
    }

    /// The same of a brittle foam, from the bending strength of the solid.
    pub fn of_breaking(strength: f64, filled: f64) -> f64 {
        0.2 * strength * filled.powf(1.5)
    }

    /// The crushing at which such a foam is full.
    pub fn full_at(filled: f64) -> f64 {
        1.0 - filled / 0.6
    }

    fn pressure(&self, u: f64) -> f64 {
        let over = self.crush.last().map_or(0.0, |p| (u - p[0]).max(0.0));
        between(&self.crush, u) + self.young * over
    }

    /// The work by volume of a block pressed from 0 to `u`.
    fn work(&self, u: f64) -> f64 {
        // The strain grows by du / (1 - u).
        let part = |[a, p]: [f64; 2], slope: f64, b: f64| {
            (p + slope * (1.0 - a)) * ((1.0 - a) / (1.0 - b)).ln() - slope * (b - a)
        };
        let mut out = 0.0;
        for w in self.crush.windows(2) {
            let slope = (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]);
            out += part(w[0], slope, u.min(w[1][0]));
            if u <= w[1][0] {
                return out;
            }
        }
        out + self.crush.last().map_or(0.0, |p| part(*p, self.young, u))
    }

    /// The stress cut to what it bears, and whether something was cut.
    fn cut(&self, trial: &Six, push: f64, pull: f64) -> (Six, bool) {
        let own = split(trial);
        if own.sizes.iter().all(|s| -push <= *s && *s <= pull) {
            return (*trial, false);
        }
        (own.join(own.sizes.map(|s| s.min(pull).max(-push))), true)
    }

    /// The stress and the energy of the part that springs back, for the whole
    /// strain.
    fn springs(&self, strain: &Six, factor: f64) -> (Six, f64) {
        let u = crushing(strain);
        let trial = alone(self.young, strain);
        let push = self.pressure(u.max(0.0)) * factor;
        let (stress, cut) = self.cut(&trial, push, self.pull);
        let first = self.crush.first().map_or(0.0, |p| p[1]);
        let energy = match cut && u > 0.0 {
            true => self.work(u) - 0.5 * first * first / self.young,
            false => held(self.young, &stress),
        };
        (stress, energy.max(0.0))
    }
}

impl PointLaw for Foam {
    fn about(&self) -> About {
        about(self.young)
    }

    fn fault(&self) -> Option<&'static str> {
        let rising = |points: &[[f64; 2]]| points.windows(2).all(|w| w[1][0] > w[0][0]);
        let sizes = |points: &[[f64; 2]]| points.iter().all(|p| positive(&[p[1]]));
        let ends = self.crush.last().is_some_and(|p| p[0] < 1.0);
        if !positive(&[self.young, self.pull]) {
            Some("the stiffness or the strength in pull of the foam is not above zero")
        } else if !(self.crush.first().is_some_and(|p| p[0] == 0.0)
            && ends
            && rising(&self.crush)
            && sizes(&self.crush))
        {
            Some("the curve of the foam has to go from no crushing to less than 1, with a pressure above zero everywhere")
        } else if !(rising(&self.faster) && sizes(&self.faster)) {
            Some("the factors of the foam at speed have to be above zero, by rising speed")
        } else if !(0.0..=1.0).contains(&self.returns) {
            Some("the share that the foam springs back lies between 0 and 1")
        } else {
            None
        }
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let u = crushing(&step.strain).max(0.0);
        let before = crushing(&step.before).max(0.0);
        let speed = match step.seconds > 0.0 && !self.faster.is_empty() {
            true => between(&self.faster, (u - before).max(0.0) / step.seconds),
            false => 1.0,
        };
        let most = kept[CRUSHED].max(u);
        keeps[CRUSHED] = most;
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let trial = alone(self.young, &own);
        // The part that loses: it holds nothing open where the rest springs
        // back.
        let (push, pull) = match self.returns > 0.0 {
            true => (self.pressure(u) * speed, 0.0),
            false => (self.pressure(most) * speed, self.pull),
        };
        let (stays, _) = self.cut(&trial, push, pull);
        let gone = left(self.young, &own, &stays);
        for k in 0..6 {
            keeps[k] = kept[k] + gone[k];
        }
        let share = 1.0 - self.returns;
        let (back, energy) = match self.returns > 0.0 {
            true => self.springs(&step.strain, speed),
            false => ([0.0; 6], 0.0),
        };
        let stress = std::array::from_fn(|k| share * stays[k] + self.returns * back[k]);
        let slope = match step.slope {
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        Ok(PointAnswer {
            stress,
            slope,
            stored: share * held(self.young, &stays) + self.returns * energy,
            lost: share * work(&stays, &gone),
            // Its own measure of what is lost: the crushing gained.
            flowed: share * (most - kept[CRUSHED]),
            crept: 0.0,
        })
    }
}

/// Foam whose surface `q² / A² + m² / B² = 1` sees pressure from all sides;
/// both grow as `size[0] + size[1] f^size[2]` with the filled share `f`.
#[derive(Clone, Debug, PartialEq)]
pub struct FoamAllRound {
    pub young: f64,
    /// Of the room, at the start.
    pub filled: f64,
    /// For the equivalent stress.
    pub shape: [f64; 3],
    /// For the mean stress; pulled it stays at its first number.
    pub mean: [f64; 3],
}

impl PointLaw for FoamAllRound {
    fn about(&self) -> About {
        about(self.young)
    }

    fn fault(&self) -> Option<&'static str> {
        let usable = |s: &[f64; 3]| positive(&s[..1]) && not_negative(&s[1..]);
        if !positive(&[self.young]) {
            Some("the stiffness of the foam is not above zero")
        } else if !(self.filled > 0.0 && self.filled < 1.0) {
            Some("the filled share of the foam lies between 0 and 1")
        } else if !(usable(&self.shape) && usable(&self.mean)) {
            Some("a number of the surface of the foam is not above zero")
        } else {
            None
        }
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let most = kept[CRUSHED].max(crushing(&step.strain));
        keeps[CRUSHED] = most;
        let filled = self.filled / (1.0 - most);
        let size = |[a, b, c]: [f64; 3]| a + b * filled.powf(c);
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let trial = alone(self.young, &own);
        let mean = trace(&trial) / 3.0;
        let deviator: Six = std::array::from_fn(|k| if k < 3 { trial[k] - mean } else { trial[k] });
        let across = match mean > 0.0 {
            true => self.mean[0],
            false => size(self.mean),
        };
        // It flows along the stress, so all of it shrinks alike.
        let over = (equivalent(&deviator) / size(self.shape)).hypot(mean / across);
        let stress = trial.map(|s| s / over.max(1.0));
        let gone = left(self.young, &own, &stress);
        for k in 0..6 {
            keeps[k] = kept[k] + gone[k];
        }
        let slope = match step.slope {
            true if over <= 1.0 => Some(elastic(0.5 * self.young, self.young / 3.0)),
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        Ok(PointAnswer {
            stress,
            slope,
            stored: held(self.young, &stress),
            lost: work(&stress, &gone),
            flowed: most - kept[CRUSHED],
            crept: 0.0,
        })
    }
}
