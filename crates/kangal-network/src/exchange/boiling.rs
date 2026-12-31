// SPDX-License-Identifier: AGPL-3.0-or-later
//! An exchanger in which a stream boils or condenses. Its temperature then stands still on a
//! part of the way, and one effectiveness for the whole says nothing. For a heat exchanged
//! the temperatures of both streams are known all along the way; from them follows the
//! conductance it needs, piece by piece, and the heat is the one that needs what is there.

use super::Arrangement;
use crate::substance::Substance;

/// The heat is cut into so many equal pieces.
const PIECES: usize = 20;

/// A stream as it comes in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Side {
    pub of: Substance,
    /// K.
    pub t: f64,
    /// kg/s, not below zero.
    pub flow: f64,
}

impl Side {
    /// K after it has taken up `heat` W.
    fn after(&self, heat: f64) -> f64 {
        let each = heat / self.flow;
        match &self.of {
            Substance::Real(r) => r.with(r.at.pressure, r.at.enthalpy + each).at.temperature,
            of => self.t + each / of.cp(self.t),
        }
    }

    /// W it takes up on its way to `t` K.
    fn room(&self, t: f64) -> f64 {
        self.flow * self.of.takes(self.t, t) * (t - self.t)
    }
}

/// W/K that `heat` W from `hot` to `cold` need; endless where the cold one would be warmer.
fn needed(hot: &Side, cold: &Side, heat: f64, counter: bool) -> f64 {
    let step = heat / PIECES as f64;
    let mut sum = 0.0;
    for k in 0..PIECES {
        let done = step * (k as f64 + 0.5);
        let taken = if counter { heat - done } else { done };
        let falls = hot.after(-done) - cold.after(taken);
        if falls <= 0.0 {
            return f64::INFINITY;
        }
        sum += step / falls;
    }
    sum
}

/// W from the first stream to the second through `whole` W/K.
pub(crate) fn along(sides: &[Side; 2], whole: f64, how: Arrangement) -> f64 {
    let [a, b] = sides;
    if a.flow <= 1e-12 || b.flow <= 1e-12 || !(whole > 0.0) || a.t == b.t {
        return 0.0;
    }
    let (hot, cold, sign) = match a.t > b.t {
        true => (a, b, 1.0),
        false => (b, a, -1.0),
    };
    let counter = how == Arrangement::Counter;
    // From -1/2 with no heat to 1/2 where it would take an endless exchanger.
    let off = |heat: f64| {
        let need = needed(hot, cold, heat, counter);
        match need.is_finite() {
            true => need / (need + whole) - 0.5,
            false => 0.5,
        }
    };
    let (mut low, mut high) = (0.0, (-hot.room(cold.t)).min(cold.room(hot.t)));
    if !(high > 0.0) {
        return 0.0;
    }
    let (mut at_low, mut at_high) = (-0.5, off(high));
    if at_high <= 0.0 {
        return sign * high;
    }
    // By the straight line between both ends; an end that stays twice counts half.
    let mut stays = 0;
    let mut heat = high;
    for _ in 0..60 {
        let next = (low * at_high - high * at_low) / (at_high - at_low);
        let here = off(next);
        let still = (next - heat).abs() <= 1e-12 * next;
        heat = next;
        if still || here == 0.0 {
            break;
        }
        if here < 0.0 {
            (low, at_low) = (next, here);
            if stays == -1 {
                at_high *= 0.5;
            }
            stays = -1;
        } else {
            (high, at_high) = (next, here);
            if stays == 1 {
                at_low *= 0.5;
            }
            stays = 1;
        }
    }
    sign * heat
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Gas, Heat, Real};
    use kangal_matdata::real::RealFluid;

    fn near(found: f64, known: f64, part: f64) {
        assert!((found / known - 1.0).abs() < part, "{found} {known}");
    }

    fn even(t: f64, flow: f64) -> Side {
        Side {
            of: Substance::Gas(Gas {
                heat: Heat::Constant(1000.0),
                ..Gas::AIR
            }),
            t,
            flow,
        }
    }

    /// Streams that do not boil as by the effectiveness: 2 units, half the capacity.
    #[test]
    fn plain_streams_as_by_their_effectiveness() {
        let sides = [even(400.0, 0.1), even(300.0, 0.2)];
        for how in [Arrangement::Counter, Arrangement::Parallel] {
            let known = how.effectiveness(2.0, 0.5, 0) * 100.0 * 100.0;
            near(along(&sides, 200.0, how), known, 5e-3);
            let turned = [sides[1], sides[0]];
            near(along(&turned, 200.0, how), -known, 5e-3);
        }
    }

    /// A refrigerant that boils all the way keeps its temperature: 1 - exp(-UA / C) of the
    /// largest heat, whichever way the air runs.
    #[test]
    fn a_boiling_stream_keeps_its_temperature() {
        let at = RealFluid::R134a.boiling(372_708.0, 0.2);
        let cold = Side {
            of: Substance::Real(Real { at }),
            t: at.temperature,
            flow: 0.05,
        };
        let air = even(300.0, 0.3);
        let known = 300.0 * (300.0 - at.temperature) * (1.0 - (-0.5f64).exp());
        for how in [Arrangement::Counter, Arrangement::Parallel] {
            near(along(&[air, cold], 150.0, how), known, 1e-3);
        }
    }

    /// Steam that condenses and is cooled further gives at most what brings it to the
    /// temperature of the water.
    #[test]
    fn a_long_exchanger_gives_all_there_is() {
        let at = RealFluid::Water.boiling(1e5, 1.0);
        let steam = Side {
            of: Substance::Real(Real { at }),
            t: at.temperature,
            flow: 0.01,
        };
        let water = Side {
            of: Substance::Real(Real {
                at: RealFluid::Water.at_temperature(2e5, 293.15),
            }),
            t: 293.15,
            flow: 1.0,
        };
        let most = 0.01 * (at.enthalpy - RealFluid::Water.at_temperature(1e5, 293.15).enthalpy);
        let found = along(&[steam, water], 1e5, Arrangement::Counter);
        assert!(found < most && found > 0.98 * most, "{found} {most}");
    }
}
