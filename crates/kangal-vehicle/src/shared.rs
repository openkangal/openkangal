// SPDX-License-Identifier: AGPL-3.0-or-later
//! Battery and engine together. At each moment the battery gives what makes
//! `fuel + s U I` least; one `s` for the whole course, found so that the
//! battery ends as it began, is the least fuel of this model for a course
//! that is known (Serrao, Onori and Rizzoni 2011).

use crate::run::{Battery, Drive, Engine};
use crate::VehicleError;

/// A short time of the course.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub t: f64,
    pub speed: f64,
    pub force: f64,
    /// s it stands for.
    pub long: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    /// W out of the ends of the battery; below 0 the engine charges it.
    pub battery: f64,
    pub engine: f64,
    pub fuel: f64,
}

/// Halvings of a power or of `s`.
const HALVINGS: usize = 80;

/// How `wanted` W are shared when a J of the battery counts `worth` J of fuel;
/// braking gives the battery `back` W in any case.
pub fn share(b: &Battery, e: &Engine, wanted: f64, worth: f64, back: f64) -> Share {
    let own = |battery: f64| {
        let engine = wanted - battery;
        Share {
            battery,
            engine,
            fuel: e.fuel(engine),
        }
    };
    let current = |battery: f64| b.current(battery - back);
    let cost = |s: &Share| {
        let taken = current(s.battery).map_or(f64::INFINITY, |i| b.voltage * i);
        s.fuel + worth * taken
    };
    // More from the battery saves less and less fuel and costs more and more:
    // the slope of the sum only grows.
    let slope = |battery: f64| {
        let engine = wanted - battery;
        let left = b.voltage * b.voltage - 4.0 * b.resistance * (battery - back);
        let of_battery = worth * b.voltage / left.max(0.0).sqrt();
        of_battery - (e.by_power + 2.0 * e.by_square * engine)
    };
    let most = wanted.min(b.most() + back);
    // What the engine gives more than is wanted goes into the battery.
    let mut low = -10.0 * wanted.abs() - 1e6;
    let mut high = most;
    if slope(high) > 0.0 {
        for _ in 0..HALVINGS {
            let middle = 0.5 * (low + high);
            match slope(middle) > 0.0 {
                true => high = middle,
                false => low = middle,
            }
        }
    } else {
        low = high;
    }
    let mut best = own(0.5 * (low + high));
    // With the engine off its idling is saved too.
    if e.rests && wanted <= b.most() + back {
        let alone = own(wanted);
        if cost(&alone) <= cost(&best) {
            best = alone;
        }
    }
    best
}

/// The worth at which the battery ends as it began, and how each moment is
/// shared then.
///
/// An engine that rests goes on and off at one worth, and so does one whose
/// fuel grows evenly: the charge jumps there and no worth gives an even one.
/// Below the jump and above it such a moment costs the same, so some moments go
/// one way and the rest the other, one of them in two parts, until it is even.
pub fn even_charge(
    b: &Battery,
    e: &Engine,
    moments: &[Moment],
    drive: &Drive,
) -> Result<(f64, Vec<(Moment, Share)>), VehicleError> {
    // How a moment is shared, and what that takes out of the battery, A s.
    let at = |m: &Moment, worth: f64| {
        let back = m.back(drive);
        let s = share(b, e, m.drive(drive) + drive.others, worth, back);
        let current = b.current(s.battery - back).unwrap_or(f64::INFINITY);
        (s, current * m.long)
    };
    let charge = |worth: f64| -> f64 { moments.iter().map(|m| at(m, worth).1).sum() };
    let (mut low, mut high) = (0.0, 2.0 * e.by_power.max(1.0));
    let mut rounds = 0;
    // A battery that counts more gives less.
    while charge(high) > 0.0 {
        (low, high) = (high, 2.0 * high);
        rounds += 1;
        if rounds > 40 {
            return VehicleError::told(
                "the battery cannot end as it began: the engine has nothing left to charge it with",
            );
        }
    }
    for _ in 0..HALVINGS {
        let middle = 0.5 * (low + high);
        match charge(middle) > 0.0 {
            true => low = middle,
            false => high = middle,
        }
        if high - low < 1e-12 * high {
            break;
        }
    }
    let mut lacks = -charge(high);
    let mut out = Vec::with_capacity(moments.len() + 1);
    for m in moments {
        let (above, less) = at(m, high);
        let (below, more) = at(m, low);
        let gains = more - less;
        if !(lacks > 0.0 && gains > 0.0 && gains.is_finite()) {
            out.push((*m, above));
            continue;
        }
        let part = (lacks / gains).min(1.0);
        lacks -= part * gains;
        let of = |part: f64| Moment {
            long: part * m.long,
            ..*m
        };
        out.push((of(part), below));
        if part < 1.0 {
            out.push((of(1.0 - part), above));
        }
    }
    Ok((0.5 * (low + high), out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 kW for 100 s, then 40 kW for 100 s.
    #[test]
    fn an_even_battery_makes_the_known_least_fuel() {
        let b = Battery {
            voltage: 350.0,
            resistance: 0.1,
        };
        let e = Engine {
            idle: 5000.0,
            by_power: 2.2,
            by_square: 1.5e-5,
            rests: false,
        };
        let drive = Drive {
            through: 1.0,
            back: 0.0,
            most_power: None,
            most_force: None,
            others: 0.0,
        };
        let moment = |force: f64| Moment {
            t: 0.0,
            speed: 1.0,
            force,
            long: 100.0,
        };
        let all = [moment(1e4), moment(4e4)];
        let (s, _) = even_charge(&b, &e, &all, &drive).unwrap();
        assert!((s - 2.952_775).abs() < 1e-5, "{s}");
        let own = [1e4, 4e4].map(|w| share(&b, &e, w, s, 0.0));
        assert!((own[0].engine - 23_058.8).abs() < 0.2, "{own:?}");
        assert!((own[1].engine - 27_213.8).abs() < 0.2, "{own:?}");
        let fuel = 100.0 * (own[0].fuel + own[1].fuel);
        assert!((fuel / 13.968_432e6 - 1.0).abs() < 1e-6, "{fuel}");
        let alone = 100.0 * (e.fuel(1e4) + e.fuel(4e4));
        assert!((alone - 14.55e6).abs() < 1.0);
    }
}
