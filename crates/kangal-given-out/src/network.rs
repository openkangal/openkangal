// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! A body that warms by the power it is given, as a row of resistances each
//! with a store beside it, and one that runs.

/// The values by the numbers they are called by.
pub const TIME: u32 = 0;
pub const POWER: u32 = 1;
pub const START: u32 = 2;
pub const RISE: u32 = 3;
pub const TEMPERATURE: u32 = 4;

/// `start + sum of resistance (1 - exp(-t / time))` for a power of 1 W.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    /// The temperature before any power, K.
    pub start: f64,
    /// K/W, one for each time.
    pub resistance: Vec<f64>,
    /// s, above 0.
    pub time: Vec<f64>,
}

impl Network {
    /// Can it be run at all?
    pub fn is_sound(&self) -> bool {
        let good = |t: &f64| t.is_finite() && *t > 0.0;
        self.start.is_finite()
            && !self.time.is_empty()
            && self.time.len() == self.resistance.len()
            && self.resistance.iter().all(|r| r.is_finite())
            && self.time.iter().all(good)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Before the start is worked out, and while it is.
    Before,
    Going,
}

/// A model that runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    of: Network,
    phase: Phase,
    time: f64,
    power: f64,
    start: f64,
    /// The power each term has followed so far, W.
    followed: Vec<f64>,
}

/// Numbers before those of the terms in a kept state.
const BEFORE: usize = 4;

impl Running {
    /// None: the network cannot be run.
    pub fn new(of: Network) -> Option<Running> {
        of.is_sound().then(|| Running {
            phase: Phase::Before,
            time: 0.0,
            power: 0.0,
            start: of.start,
            followed: vec![0.0; of.time.len()],
            of,
        })
    }

    /// As it was made.
    pub fn reset(&mut self) {
        self.phase = Phase::Before;
        (self.time, self.power, self.start) = (0.0, 0.0, self.of.start);
        self.followed.fill(0.0);
    }

    /// The time it begins at. False: it runs already.
    pub fn begin_at(&mut self, t: f64) -> bool {
        let can = self.phase == Phase::Before && t.is_finite();
        if can {
            self.time = t;
        }
        can
    }

    /// The start is over: from now on it goes by steps.
    pub fn go(&mut self) -> bool {
        let can = self.phase == Phase::Before;
        self.phase = Phase::Going;
        can
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn get(&self, which: u32) -> Option<f64> {
        let rise = || -> f64 {
            let both = self.of.resistance.iter().zip(&self.followed);
            both.map(|(r, p)| r * p).sum()
        };
        Some(match which {
            TIME => self.time,
            POWER => self.power,
            START => self.start,
            RISE => rise(),
            TEMPERATURE => self.start + rise(),
            _ => return None,
        })
    }

    /// False: it has no such value, or not one that can be given now.
    pub fn set(&mut self, which: u32, v: f64) -> bool {
        match which {
            _ if !v.is_finite() => return false,
            POWER => self.power = v,
            START if self.phase == Phase::Before => self.start = v,
            _ => return false,
        }
        true
    }

    /// On by `h` from `t`, the power held. Exact for any `h`: each term nears
    /// the power by itself.
    pub fn step(&mut self, t: f64, h: f64) -> bool {
        let near = 1e-6 * h + 1e-9 * t.abs();
        let fits = h > 0.0 && h.is_finite() && (t - self.time).abs() <= near;
        if self.phase != Phase::Going || !fits {
            return false;
        }
        for (p, tau) in self.followed.iter_mut().zip(&self.of.time) {
            *p += (self.power - *p) * -(-h / tau).exp_m1();
        }
        self.time = t + h;
        true
    }

    /// Its state as numbers.
    pub fn state(&self) -> Vec<f64> {
        let phase = f64::from(u8::from(self.phase == Phase::Going));
        let mut out = vec![phase, self.time, self.power, self.start];
        out.extend(&self.followed);
        out
    }

    /// Back to a state of the same model. False: it is none.
    pub fn back(&mut self, state: &[f64]) -> bool {
        let fits = state.len() == BEFORE + self.followed.len();
        if !fits || state.iter().any(|v| !v.is_finite()) {
            return false;
        }
        self.phase = match state[0] {
            v if v == 0.0 => Phase::Before,
            v if v == 1.0 => Phase::Going,
            _ => return false,
        };
        (self.time, self.power, self.start) = (state[1], state[2], state[3]);
        self.followed.copy_from_slice(&state[BEFORE..]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Running {
        let own = Network {
            start: 293.15,
            resistance: vec![1.0, 2.0, 3.0],
            time: vec![0.1, 1.0, 10.0],
        };
        Running::new(own).unwrap()
    }

    /// `1 (1 - e^-10) + 2 (1 - e^-1) + 3 (1 - e^-0.1)`.
    #[test]
    fn a_watt_warms_the_known_network_whatever_the_steps() {
        let exact = 6.0 - (-10f64).exp() - 2.0 * (-1f64).exp() - 3.0 * (-0.1f64).exp();
        assert!((exact - 2.549683).abs() < 5e-7);
        for steps in [1, 10, 27] {
            let mut own = known();
            assert!(own.set(POWER, 1.0) && own.go());
            for k in 0..steps {
                let h = 1.0 / f64::from(steps);
                assert!(own.step(f64::from(k) * h, h));
            }
            let rise = own.get(RISE).unwrap();
            assert!((rise - exact).abs() < 1e-12, "{steps}: {rise}");
            assert_eq!(own.get(TEMPERATURE), Some(293.15 + rise));
        }
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let mut own = known();
        assert!(!own.step(0.0, 1.0), "before the start is over");
        assert!(own.set(START, 300.0) && own.go());
        assert!(!own.set(START, 310.0) && !own.set(RISE, 1.0) && !own.set(9, 1.0));
        assert!(!own.set(POWER, f64::NAN));
        assert!(!own.step(0.5, 1.0), "from another time");
        assert!(!own.step(0.0, 0.0) && !own.step(0.0, f64::NAN));
        assert_eq!(own.get(9), None);
        let bad = |time: Vec<f64>| Network {
            start: 0.0,
            resistance: vec![1.0],
            time,
        };
        assert!(Running::new(bad(vec![0.0])).is_none());
        assert!(Running::new(bad(vec![1.0, 2.0])).is_none());
    }

    #[test]
    fn it_goes_on_from_a_kept_state_as_before() {
        let mut own = known();
        own.set(POWER, 2.0);
        own.go();
        own.step(0.0, 0.3);
        let kept = own.state();
        own.step(0.3, 0.5);
        let after = own.clone();
        assert!(own.back(&kept) && own.step(0.3, 0.5));
        assert_eq!(own, after);
        assert!(!own.back(&kept[1..]));
        own.reset();
        assert_eq!(own, known());
    }
}
