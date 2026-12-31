// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cylinder while both valves are shut. What is followed is the energy of all gas, the
//! entropy of the gas not yet burnt, the work and the heat to the walls: the fuel holds its heat
//! as energy, so that burning changes none of them, and the pressure comes from the volume.
//! Nothing is asked how fast it burns, only how much has.

use super::gas::{Stuff, STILL};
use super::run::Point;
use super::steps::{angles, risen, stepped};
use super::walls::{Closed, Doing};
use super::{Cylinder, Fire, Zones};
use crate::equilibrium::at_enthalpy;
use crate::nitric::nitric_later;
use crate::{BurnError, Gas, Settled, R};

/// So much has to have burnt before the burnt gas is told apart.
const APART: f64 = 1e-4;

/// The gas when the intake closes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Begins {
    /// kg
    pub mass: f64,
    /// Burnt gas of it from the cycle before, 0 to 1.
    pub left: f64,
    /// J
    pub energy: f64,
}

/// The gas when the exhaust opens.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ends {
    pub energy: f64,
    pub work: f64,
    pub to_walls: f64,
    /// The part of what entered that has burnt.
    pub burnt: f64,
    /// Of nitric oxide by amount, in the dry burnt gas.
    pub nitric: Option<f64>,
}

/// The gas at one angle.
struct Look {
    pressure: f64,
    /// The temperature all gas would have together.
    mean: f64,
    fresh: Option<f64>,
    burnt: Option<f64>,
    share: f64,
    settled: Option<Settled>,
}

struct Shut<'a> {
    of: &'a Cylinder,
    zones: Zones,
    mass: f64,
    unburnt: Stuff,
    closed: Closed,
    /// The burnt gas once it no longer changes; `None`: it still does.
    still: Option<Stuff>,
}

/// The energy, J, the entropy of the gas not yet burnt, J/(kg K), the work and the heat to the
/// walls, J.
type State = [f64; 4];

impl Shut<'_> {
    fn look(&self, angle: f64, state: &State) -> Result<Look, BurnError> {
        let [energy, entropy, ..] = *state;
        let volume = self.of.crank.volume(angle);
        let share = self.of.fire.map_or(0.0, |f| f.burnt(angle));
        let burnt = &self.of.charge.burnt;
        let all = self.unburnt.with(burnt, share);
        let mean = all.warm_with(energy / self.mass)?;
        let one = Look {
            pressure: self.mass * all.r * mean / volume,
            mean,
            fresh: None,
            burnt: None,
            share,
            settled: None,
        };
        if self.zones == Zones::One || share < APART {
            return Ok(one);
        }
        let [fresh, gone] = [self.mass * (1.0 - share), self.mass * share];
        // At a pressure: the temperature of the gas not yet burnt, and what it leaves of the
        // volume and the energy to the burnt gas.
        let rest = |p: f64| -> Result<[f64; 3], BurnError> {
            if fresh <= 0.0 {
                return Ok([mean, volume, energy]);
            }
            let t = self.unburnt.warm_at(entropy, p)?;
            let takes = fresh * self.unburnt.r * t / p;
            let holds = energy - fresh * self.unburnt.energy(t);
            Ok([t, volume - takes, holds])
        };
        let known = self.still.as_ref().unwrap_or(burnt);
        // Too low a pressure leaves no room.
        let off_still = |p: f64| match rest(p) {
            Ok([_, room, holds]) if room > 0.0 => {
                gone * known.energy(p * room / (gone * known.r)) - holds
            }
            Ok(_) => f64::NEG_INFINITY,
            Err(_) => f64::NAN,
        };
        let p = risen(one.pressure, off_still)?;
        let fed = self.of.charge.gases.filter(|_| self.still.is_none());
        let Some(fed) = fed else {
            let [t, room, _] = rest(p)?;
            let hot = p * room / (gone * known.r);
            return Ok(self.told(one, [p, t, hot, known.r], None));
        };
        let at = |q: f64| -> Option<Settled> {
            let [_, room, holds] = rest(q).ok()?;
            if room <= 0.0 {
                return None;
            }
            at_enthalpy(&fed, (holds + q * room) / gone, q).ok()
        };
        let off = |q: f64| match (at(q), rest(q)) {
            (Some(s), Ok([_, room, _])) => room - gone * s.mixture.amount() * R * s.temperature / q,
            // Without room, or hotter than any gas.
            _ if q < p => f64::NEG_INFINITY,
            _ => f64::INFINITY,
        };
        let q = risen(p, off)?;
        let s = at(q).ok_or(BurnError::NotSettled)?;
        let [t, ..] = rest(q)?;
        let r = s.mixture.amount() * R;
        Ok(self.told(one, [q, t, s.temperature, r], Some(s)))
    }

    /// `one` told apart: the pressure, both temperatures and the gas constant of the burnt gas.
    fn told(&self, one: Look, [p, t, hot, r]: [f64; 4], settled: Option<Settled>) -> Look {
        let left = 1.0 - one.share;
        let all = left * self.unburnt.r + one.share * r;
        Look {
            pressure: p,
            mean: (left * self.unburnt.r * t + one.share * r * hot) / all,
            fresh: (left > 0.0).then_some(t),
            burnt: Some(hot),
            share: one.share,
            settled,
        }
    }

    /// W/(m² K)
    fn film(&self, angle: f64, look: &Look) -> f64 {
        let Some(walls) = self.of.walls else {
            return 0.0;
        };
        let begun = |f: Fire| angle > f.lasts_from_to()[0];
        let doing = Doing::Shut(&self.closed, self.of.fire.is_some_and(begun));
        let state = [look.pressure, look.mean, self.of.crank.volume(angle)];
        walls.film(&self.of.crank, self.of.speed, state, doing)
    }

    /// The change with the angle.
    fn change(&self, angle: f64, state: &State) -> Result<State, BurnError> {
        let look = self.look(angle, state)?;
        let crank = &self.of.crank;
        let volume = crank.volume(angle);
        let work = look.pressure * crank.slope(angle);
        let film = self.film(angle, &look) / self.of.speed;
        let Some(walls) = self.of.walls.filter(|_| film > 0.0) else {
            return Ok([-work, 0.0, work, 0.0]);
        };
        let takes = |t: f64| film * walls.takes(crank, volume, t);
        // A zone touches as much of the walls as it has of the volume.
        let cools = |t: f64| -takes(t) * self.unburnt.r / (look.pressure * volume);
        let (heat, entropy) = match (look.fresh, look.burnt) {
            (Some(t), Some(hot)) => {
                let room = self.mass * (1.0 - look.share) * self.unburnt.r * t / look.pressure;
                let part = room / volume;
                (part * takes(t) + (1.0 - part) * takes(hot), cools(t))
            }
            (None, Some(hot)) => (takes(hot), 0.0),
            _ => (takes(look.mean), cools(look.mean)),
        };
        Ok([-work - heat, entropy, work, heat])
    }

    fn point(&self, angle: f64, look: &Look, nitric: Option<f64>) -> Point {
        Point {
            angle,
            volume: self.of.crank.volume(angle),
            pressure: look.pressure,
            mean: look.mean,
            fresh: look.fresh.or((look.share < APART).then_some(look.mean)),
            burnt: look.burnt,
            share: look.share,
            film: self.film(angle, look),
            mass: self.mass,
            nitric,
        }
    }
}

/// From the closing of the intake to the opening of the exhaust; `go` is asked whether to go on.
pub(super) fn shut(
    of: &Cylinder,
    zones: Zones,
    begins: &Begins,
    course: &mut Vec<Point>,
    go: &dyn Fn() -> bool,
) -> Result<Ends, BurnError> {
    let [from, to] = of.shut();
    let unburnt = of.charge.fresh.with(&of.charge.burnt, begins.left);
    let volume = of.crank.volume(from);
    let temperature = unburnt.warm_with(begins.energy / begins.mass)?;
    let pressure = begins.mass * unburnt.r * temperature / volume;
    let mut own = Shut {
        of,
        zones,
        mass: begins.mass,
        unburnt,
        closed: Closed {
            pressure,
            temperature,
            volume,
        },
        still: None,
    };
    let bends = of.fire.map_or(Vec::new(), |f| f.bends());
    let over = of.fire.map_or(from, |f| f.lasts_from_to()[1]);
    let entropy = unburnt.entropy(temperature, pressure);
    let mut state: State = [begins.energy, entropy, 0.0, 0.0];
    // mol in a kilogram of the burnt gas, and of the dry gas by amount.
    let (mut oxide, mut dry) = (0.0, None);
    let mut before = own.look(from, &state)?;
    course.push(own.point(from, &before, None));
    for w in angles(from, to, of.step, &bends).windows(2) {
        if !go() {
            return Err(BurnError::Stopped);
        }
        state = stepped(w[0], w[1] - w[0], &state, |a, s| own.change(a, s))?;
        let look = own.look(w[1], &state)?;
        if let Some(s) = look.settled {
            if of.nitric {
                let all = s.mixture.amount();
                // The gas that burnt in this step has none of it.
                let held = oxide * before.share.min(look.share) / look.share;
                let share = nitric_later(&s, held / all, (w[1] - w[0]) / of.speed);
                oxide = all * share;
                dry = Some(share / (1.0 - s.mixture.share(Gas::Steam)));
            }
            // While it burns, new gas still changes.
            if w[1] >= over && s.temperature < STILL {
                own.still = Some(Stuff::of(&s.mixture));
            }
        }
        course.push(own.point(w[1], &look, dry));
        before = look;
    }
    let [energy, _, work, to_walls] = state;
    Ok(Ends {
        energy,
        work,
        to_walls,
        burnt: before.share,
        nitric: dry,
    })
}
