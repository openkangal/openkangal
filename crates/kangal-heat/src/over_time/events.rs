// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens at a temperature and not at a time: a thermostat switches, or
//! the computation ends. The step in which it comes is made again up to that
//! moment, so its time does not hang on the size of the steps.
//! Design: `docs/design/heat.md`, "Regulated heat" and "Over time".

use super::{Run, Tried, STAGE};
use crate::error::HeatError;
use crate::result::{Ended, Switched};
use crate::schedule::add_stops;
use crate::switch::{OnOff, Rule};

/// A limit is met this near, as a part of the distance of the two limits.
const NEAR: f64 = 1e-3;
/// The warmest place meets the temperature that ends it this near, K.
const NEAR_END: f64 = 0.01;
/// So often a thermostat may switch.
const MOST: usize = 1000;

/// A thermostat while time runs.
pub(super) struct Thermostat {
    /// Its number among the switches.
    switch: usize,
    rule: OnOff,
    on: bool,
    /// What the sensor shows, K.
    shows: f64,
    /// When it will switch.
    due: Option<f64>,
}

impl Thermostat {
    /// The limit it waits for, and whether that is met from below.
    fn next(&self) -> (f64, bool) {
        let up = self.on != self.rule.cools;
        (if up { self.rule.high } else { self.rule.low }, up)
    }

    fn near(&self) -> f64 {
        NEAR * (self.rule.high - self.rule.low)
    }

    /// Has it met its limit?
    fn has_met(&self) -> bool {
        let (limit, up) = self.next();
        beyond(self.shows, limit, up) >= -self.near()
    }

    /// What it shows `time` after it showed `shows`, while its place goes evenly
    /// from `from` to `to`.
    fn after(&self, shows: f64, from: f64, to: f64, time: f64) -> f64 {
        let lag = self.rule.lag;
        if lag == 0.0 || time == 0.0 {
            return if lag == 0.0 { to } else { shows };
        }
        let speed = (to - from) / time;
        to - speed * lag + (shows - from + speed * lag) * (-time / lag).exp()
    }
}

/// How far `value` is past `limit`.
fn beyond(value: f64, limit: f64, up: bool) -> f64 {
    if up {
        value - limit
    } else {
        limit - value
    }
}

/// The part of a step after which a value that is `[a, m, b]` below or above a
/// limit at its start, at the end of its first stage and at its end meets the
/// limit, on the parabola through the three.
fn meets([a, m, b]: [f64; 3]) -> f64 {
    let bent = ((m - a) / STAGE - (b - a)) / (STAGE - 1.0);
    let slope = (b - a) - bent;
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..50 {
        let x = 0.5 * (low + high);
        let here = a + slope * x + bent * x * x;
        match here < 0.0 {
            true => low = x,
            false => high = x,
        }
    }
    high
}

impl Run<'_, '_> {
    /// Sets every switch as it is at the start.
    pub(super) fn begin_switches(&mut self) {
        let system = self.system;
        for (k, s) in system.model.switches.iter().enumerate() {
            let felt = system.switches.felt[k].at(&self.t);
            let mut record = Switched::default();
            match &s.rule {
                Rule::By(curve) => system.switches.set(k, curve.at(felt)),
                Rule::OnOff(rule) => {
                    // Between the limits it is as if it came from the side it
                    // works against: a heater from the cold.
                    let on = match rule.cools {
                        true => felt >= rule.high,
                        false => felt < rule.high,
                    };
                    system.switches.set(k, f64::from(u8::from(on)));
                    record.times.push((self.time, on));
                    self.thermostats.push(Thermostat {
                        switch: k,
                        rule: *rule,
                        on,
                        shows: felt,
                        due: None,
                    });
                }
            }
            self.switched.push(record);
        }
        if let Some(limit) = self.ends.highest {
            self.rises = self.warmest(&self.t) < limit;
        }
    }

    fn warmest(&self, t: &[f64]) -> f64 {
        let ranges = self.system.ranges(t);
        ranges.iter().map(|r| r[1]).fold(f64::MIN, f64::max)
    }

    /// What thermostat `k` shows at the end of the first stage and of the step.
    fn shown(&self, k: usize, tried: &Tried, size: f64) -> [f64; 2] {
        let one = &self.thermostats[k];
        let felt = &self.system.switches.felt[one.switch];
        let [a, m, b] = [&self.t, &tried.middle, &tried.t].map(|t| felt.at(t));
        let middle = one.after(one.shows, a, m, STAGE * size);
        [middle, one.after(middle, m, b, (1.0 - STAGE) * size)]
    }

    /// A shorter step when something happens well within one of `size`.
    pub(super) fn before_event(&self, tried: &Tried, size: f64) -> Option<f64> {
        let mut first = 1.0;
        for (k, one) in self.thermostats.iter().enumerate() {
            if one.due.is_some() {
                continue;
            }
            let (limit, up) = one.next();
            let [middle, end] = self.shown(k, tried, size);
            let off = [one.shows, middle, end].map(|v| beyond(v, limit, up));
            if off[2] > one.near() && off[0] < 0.0 {
                first = meets(off).min(first);
            }
        }
        if let Some(limit) = self.ends.highest {
            let all = [&self.t, &tried.middle, &tried.t];
            let off = all.map(|t| beyond(self.warmest(t), limit, self.rises));
            if off[2] > NEAR_END && off[0] < 0.0 {
                first = meets(off).min(first);
            }
        }
        // No step is made again for next to nothing.
        let least = 1e-3 * self.limits.smallest;
        (first < 1.0 && size > least).then(|| (first.min(0.999) * size).max(least))
    }

    /// Goes with a step that was taken; `self` is still at its start.
    pub(super) fn follow_switches(&mut self, tried: &Tried, size: f64) {
        for k in 0..self.thermostats.len() {
            let [_, end] = self.shown(k, tried, size);
            self.thermostats[k].shows = end;
        }
        for (k, record) in self.switched.iter_mut().enumerate() {
            let [middle, end] = [0, 1].map(|i| tried.parts[i][k]);
            record.acted += size * ((1.0 - STAGE) * middle + STAGE * end);
        }
    }

    /// Has the end come before its time? `before`: the speeds of the
    /// temperatures at the start of the step of `size` that was taken.
    pub(super) fn look_for_end(&mut self, before: Option<&[f64]>, size: f64) {
        let time = self.time;
        if let Some(limit) = self.ends.highest {
            if beyond(self.warmest(&self.t), limit, self.rises) >= -NEAR_END {
                self.ended = Some(Ended::Reached { time, limit });
                return;
            }
        }
        // While a load goes on changing, nothing stays as it is.
        let bends = self.stops.iter().any(|s| s.1 && s.0 > time);
        if bends || !self.thermostats.is_empty() {
            return;
        }
        let Some(near) = self.ends.settled else {
            return;
        };
        if let Some(rest) = self.rest(before, size).filter(|r| *r <= near) {
            self.ended = Some(Ended::Settled { time, rest });
        }
    }

    /// How far the temperatures would still go, K: each dies out as the fastest
    /// one does now.
    fn rest(&self, before: Option<&[f64]>, size: f64) -> Option<f64> {
        let (before, now) = (before?, self.speed.as_ref()?);
        let free = (0..now.len()).filter(|i| self.system.holds[*i].is_none());
        let most = free.max_by(|a, b| now[*a].abs().total_cmp(&now[*b].abs()));
        let Some(i) = most.filter(|i| now[*i] != 0.0) else {
            return Some(0.0);
        };
        let slower = before[i] / now[i];
        (slower > 1.0).then(|| now[i].abs() * size / slower.ln())
    }

    /// Switches what is due, and sees which thermostats have met their limit.
    pub(super) fn switch(&mut self) -> Result<(), HeatError> {
        let mut turned = false;
        for k in 0..self.thermostats.len() {
            let one = &mut self.thermostats[k];
            if one.due.is_none() && one.has_met() {
                let due = self.time + one.rule.wait;
                one.due = Some(due);
                if due > self.time {
                    add_stops(&mut self.stops, &[due]);
                }
            }
            if one.due.is_none_or(|due| due > self.time) {
                continue;
            }
            one.due = None;
            one.on = !one.on;
            turned = true;
            let part = f64::from(u8::from(one.on));
            self.system.switches.set(one.switch, part);
            let record = &mut self.switched[one.switch].times;
            record.push((self.time, one.on));
            if record.len() > MOST {
                let name = &self.system.model.switches[one.switch].name;
                return Err(HeatError::Solve(format!(
                    "{name} switched {MOST} times until {:.3} s, every {:.2e} s on the mean; set \
                     its two temperatures further apart or compute a shorter time",
                    self.time,
                    self.time / MOST as f64
                )));
            }
        }
        if turned {
            self.speed = None;
            self.fronts.forget();
            self.size = self.size.min(self.limits.first);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parabola_meets_its_limit() {
        // -1 + 2 x - 0.5 x² is zero at 2 - √2.
        let at = |x: f64| -1.0 + 2.0 * x - 0.5 * x * x;
        let found = meets([at(0.0), at(STAGE), at(1.0)]);
        assert!((found - (2.0 - 2f64.sqrt())).abs() < 1e-9, "{found}");
    }

    #[test]
    fn a_slow_sensor_runs_behind() {
        let one = Thermostat {
            switch: 0,
            rule: OnOff {
                low: 330.0,
                high: 340.0,
                cools: false,
                lag: 20.0,
                wait: 0.0,
            },
            on: true,
            shows: 300.0,
            due: None,
        };
        // Its place jumps up and stays: it comes nearer by 1 - 1/e.
        let shown = one.after(300.0, 310.0, 310.0, 20.0);
        assert!((shown - (310.0 - 10.0 * (-1f64).exp())).abs() < 1e-9);
        // Behind an even rise it stays by speed times lag.
        let shown = one.after(300.0, 300.0, 1300.0, 1000.0);
        assert!((shown - 1280.0).abs() < 1e-6);
        assert_eq!(one.next(), (340.0, true));
    }
}
