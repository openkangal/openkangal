// SPDX-License-Identifier: AGPL-3.0-or-later
//! Backward over the course: from the wheels through the drive to what feeds
//! it. The work at the wheels is exact; what is bent (battery, engine,
//! limits) is summed over short pieces by Gauss.

use crate::road::GAUSS;
use crate::shared::{even_charge, Moment};
use crate::{Road, VehicleError, Work};

/// A piece is cut so that no cut is longer, s.
const FINEST: f64 = 0.1;
const MOST_CUTS: usize = 10_000;
const MOST_POINTS: usize = 200_000;

/// A voltage behind a resistance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub voltage: f64,
    /// Ohm; 0: it loses nothing.
    pub resistance: f64,
}

impl Battery {
    /// The current that gives `power` W, A; below 0 it is charged. `None`: it
    /// cannot give so much.
    pub fn current(&self, power: f64) -> Option<f64> {
        let left = self.voltage * self.voltage - 4.0 * self.resistance * power;
        // The form without a small difference.
        (left >= 0.0).then(|| 2.0 * power / (self.voltage + left.sqrt()))
    }

    /// The most it can give, W.
    pub fn most(&self) -> f64 {
        match self.resistance > 0.0 {
            true => self.voltage * self.voltage / (4.0 * self.resistance),
            false => f64::INFINITY,
        }
    }
}

/// Fuel in W for `power` W at its shaft: `idle + by_power P + by_square P²`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    pub idle: f64,
    pub by_power: f64,
    pub by_square: f64,
    /// Is it off where nothing is asked of it?
    pub rests: bool,
}

impl Engine {
    pub fn fuel(&self, power: f64) -> f64 {
        match self.rests && power <= 0.0 {
            true => 0.0,
            false => {
                let p = power.max(0.0);
                self.idle + p * (self.by_power + self.by_square * p)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Battery(Battery),
    Engine(Engine),
    /// The battery helps the engine and ends as it began.
    Both(Battery, Engine),
}

/// From the wheels to the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// The part of the work that comes through from the source to the wheels.
    pub through: f64,
    /// The part of the braking work that comes back; an engine takes none.
    pub back: f64,
    /// The most at the wheels, W and N; `None`: no limit.
    pub most_power: Option<f64>,
    pub most_force: Option<f64>,
    /// W for all else, driving or not.
    pub others: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub road: Road,
    pub drive: Drive,
    pub source: Source,
}

/// J unless said otherwise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub wheels: Work,
    /// Heat of the drive while driving, and what braking does not give back.
    pub in_drive: f64,
    pub in_brakes: f64,
    pub others: f64,
    /// Out of the battery's store, its own heat, and the charge, A s.
    pub battery: f64,
    pub in_battery: f64,
    pub charge: f64,
    pub fuel: f64,
    /// What a J of the battery counts in J of fuel (both sources).
    pub worth: Option<f64>,
    /// The fuel had the engine done it alone.
    pub alone: Option<f64>,
    /// s, and at the wheels.
    pub most_power: (f64, f64),
    pub most_force: (f64, f64),
    /// s with speed m/s, force N, power W at the wheels, and what the battery
    /// gave up to then, J.
    pub course: Vec<[f64; 5]>,
}

fn check(course: &[[f64; 2]], asked: &Asked) -> Result<(), VehicleError> {
    asked.road.check()?;
    if course.len() < 2 || course.len() > MOST_POINTS {
        return VehicleError::told("a course has from 2 to 200000 points: time and speed");
    }
    for p in course.windows(2) {
        let [[t, v], [u, w]] = [p[0], p[1]];
        if !(t.is_finite() && u.is_finite() && v.is_finite() && w.is_finite()) || v.min(w) < 0.0 {
            return VehicleError::told("a course holds numbers, and no speed below 0");
        }
        if u <= t {
            return VehicleError::told(format!(
                "at {u} s the course does not go on in time: a jump of the speed would take an \
                 endless force"
            ));
        }
    }
    let d = &asked.drive;
    let is_part = |v: f64| (0.0..=1.0).contains(&v);
    let is_limit = |v: Option<f64>| v.is_none_or(|v| v > 0.0);
    let limits = is_limit(d.most_power) && is_limit(d.most_force);
    if !(d.through > 0.0 && is_part(d.through) && is_part(d.back) && limits && d.others >= 0.0) {
        return VehicleError::told(
            "the parts that come through and back lie between 0 and 1, limits are above 0",
        );
    }
    let (battery, engine) = match &asked.source {
        Source::Battery(b) => (Some(b), None),
        Source::Engine(e) => (None, Some(e)),
        Source::Both(b, e) => (Some(b), Some(e)),
    };
    if battery.is_some_and(|b| !(b.voltage > 0.0 && b.resistance >= 0.0)) {
        return VehicleError::told("a battery has a voltage above 0 and a resistance of 0 or more");
    }
    if engine.is_some_and(|e| !(e.idle >= 0.0 && e.by_power > 0.0 && e.by_square >= 0.0)) {
        return VehicleError::told(
            "the fuel of an engine grows with its power, faster and faster or evenly",
        );
    }
    Ok(())
}

/// Takes the vehicle over `course`: s and m/s, straight between the points.
pub fn over(course: &[[f64; 2]], asked: &Asked) -> Result<Ran, VehicleError> {
    check(course, asked)?;
    let (road, drive) = (&asked.road, &asked.drive);
    let mut out = Ran::default();
    // Drive and braking at short moments, for what is not straight.
    let mut moments: Vec<Moment> = Vec::new();
    for p in course.windows(2) {
        let ([t, v], [u, w]) = (p[0], p[1]);
        let (dt, faster) = (u - t, (w - v) / (u - t));
        out.wheels.add(&road.work([v, w], dt));
        // At the ends of a piece both are largest: the force grows with the
        // speed, and the power with both.
        for (at, speed) in [(t, v), (u, w)] {
            let force = if v + w > 0.0 {
                road.force(speed, faster)
            } else {
                0.0
            };
            let power = force * speed;
            if force > out.most_force.1 {
                out.most_force = (at, force);
            }
            if power > out.most_power.1 {
                out.most_power = (at, power);
            }
            let over = |limit: Option<f64>, own: f64| limit.filter(|l| own > l * (1.0 + 1e-9));
            if let Some(l) = over(drive.most_force, force) {
                return VehicleError::told(format!(
                    "the course cannot be met: at {at} s and {speed:.2} m/s the wheels lack {:.0} N",
                    force - l
                ));
            }
            if let Some(l) = over(drive.most_power, power) {
                return VehicleError::told(format!(
                    "the course cannot be met: at {at} s and {speed:.2} m/s the drive lacks {:.0} W, \
                     {:.0} N at the wheels",
                    power - l,
                    (power - l) / speed
                ));
            }
        }
        // Cut where the force turns, so that nothing breaks off within a cut.
        let turn = road.turns([v, w], dt);
        let cuts = ((dt / FINEST).ceil() as usize).clamp(1, MOST_CUTS);
        let mut ends: Vec<f64> = (0..=cuts).map(|i| i as f64 / cuts as f64).collect();
        ends.extend(turn);
        ends.sort_by(f64::total_cmp);
        for c in ends.windows(2).filter(|c| c[1] > c[0]) {
            for (x, weight) in GAUSS {
                let at = c[0] + x * (c[1] - c[0]);
                let speed = v + at * (w - v);
                let force = if speed > 0.0 {
                    road.force(speed, faster)
                } else {
                    0.0
                };
                moments.push(Moment {
                    t: t + at * dt,
                    speed,
                    force,
                    long: weight * (c[1] - c[0]) * dt,
                });
            }
        }
    }
    let braked: f64 = moments.iter().map(|m| m.back(drive) * m.long).sum();
    let has_limit = drive.most_power.is_some() || drive.most_force.is_some();
    // Without limits the exact work counts.
    let back = if has_limit {
        braked
    } else {
        drive.back * out.wheels.brake
    };
    let time = course[course.len() - 1][0] - course[0][0];
    out.others = drive.others * time;
    out.in_drive = out.wheels.drive * (1.0 / drive.through - 1.0);
    match &asked.source {
        Source::Battery(b) => {
            out.in_brakes = out.wheels.brake - back;
            let own = |m: &Moment| (*m, m.drive(drive) + drive.others - m.back(drive));
            feed(&mut out, b, moments.iter().map(own))?;
            if b.resistance == 0.0 {
                out.battery = out.wheels.drive / drive.through - back + out.others;
                out.charge = out.battery / b.voltage;
                out.in_battery = 0.0;
            }
        }
        Source::Engine(e) => {
            out.in_brakes = out.wheels.brake;
            out.fuel = fuel_alone(e, &moments, drive);
        }
        Source::Both(b, e) => {
            out.in_brakes = out.wheels.brake - back;
            out.alone = Some(fuel_alone(e, &moments, drive));
            let (worth, shared) = even_charge(b, e, &moments, drive)?;
            out.worth = Some(worth);
            out.fuel = shared.iter().map(|(m, s)| s.fuel * m.long).sum();
            let own = shared.iter().map(|(m, s)| (*m, s.battery - m.back(drive)));
            feed(&mut out, b, own)?;
        }
    }
    if out.course.is_empty() {
        let one = |m: &Moment| [m.t, m.speed, m.force, m.force * m.speed, 0.0];
        out.course = moments.iter().map(one).collect();
    }
    Ok(out)
}

fn fuel_alone(e: &Engine, moments: &[Moment], drive: &Drive) -> f64 {
    let own = |m: &Moment| e.fuel(m.drive(drive) + drive.others) * m.long;
    moments.iter().map(own).sum()
}

/// The battery over all moments, each with the W out of its ends.
fn feed(
    out: &mut Ran,
    b: &Battery,
    moments: impl Iterator<Item = (Moment, f64)>,
) -> Result<(), VehicleError> {
    let mut course = Vec::new();
    for (m, power) in moments {
        let Some(current) = b.current(power) else {
            return VehicleError::told(format!(
                "the course cannot be met: at {:.2} s and {:.2} m/s the battery is asked for {power:.0} \
                 W and gives {:.0} W at most",
                m.t,
                m.speed,
                b.most()
            ));
        };
        out.charge += current * m.long;
        out.battery += b.voltage * current * m.long;
        out.in_battery += b.resistance * current * current * m.long;
        course.push([m.t, m.speed, m.force, m.force * m.speed, out.battery]);
    }
    out.course = course;
    Ok(())
}

impl Moment {
    /// W out of the source while driving.
    pub fn drive(&self, drive: &Drive) -> f64 {
        (self.force * self.speed).max(0.0) / drive.through
    }

    /// W that braking gives back, as far as the drive can take it.
    pub fn back(&self, drive: &Drive) -> f64 {
        let force = (-self.force).max(0.0);
        let force = drive.most_force.map_or(force, |l| force.min(l));
        let power = force * self.speed;
        drive.back * drive.most_power.map_or(power, |l| power.min(l))
    }
}
