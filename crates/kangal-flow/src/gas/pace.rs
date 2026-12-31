// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the rounds of a steady flow go at a time, by how they have fared.

/// How far waves travel in a round, in cells: at the start, at most (with more the
/// cells beside an opening overshoot from round to round), and never less
/// than.
const FIRST: f64 = 1.0;
const MOST: f64 = 10.0;
const LEAST: f64 = 3.0;
/// Growth from round to round.
const FASTER: f64 = 1.08;
/// Remainders this many times the least so far are a step too long.
const WORSE: f64 = 4.0;
/// Rounds before a step is judged.
const TRIED: usize = 20;
/// Remainders that do not halve within so many rounds go round in circles: beside a
/// shock the limits of the slopes switch to and fro.
const PATIENCE: usize = 500;
/// Above this the flow is still on its way, however slowly.
const NEAR: f64 = 0.5;
/// Below this the last rounds tell something about the next one.
const SETTLING: f64 = 0.05;

pub(super) struct Pace {
    /// In cells.
    pub far: f64,
    most: f64,
    /// The least remainder since the step was last cut, and for how many rounds.
    low: f64,
    age: usize,
    /// The remainder that has to be halved, and the rounds since it was.
    mark: f64,
    waited: usize,
    /// Slopes may only shrink from now on, so that they come to rest.
    pub calm: bool,
}

impl Pace {
    pub fn steady() -> Pace {
        Pace {
            far: FIRST,
            most: MOST,
            low: f64::INFINITY,
            age: 0,
            mark: f64::INFINITY,
            waited: 0,
            calm: false,
        }
    }

    /// From now on for the rounds of steps in time, which hold the cells themselves.
    pub fn in_time(&mut self) {
        *self = Pace {
            far: MOST,
            ..Pace::steady()
        };
    }

    /// Is the flow so near its end that it can learn from its last rounds?
    pub fn is_near(&self) -> bool {
        self.far >= self.most && self.low < SETTLING
    }

    /// Takes note of what a round left. True when the rounds before it are no guide
    /// any more: the step was cut, or the slopes are held from now on.
    pub fn after(&mut self, remainder: f64) -> bool {
        let calm = self.calm;
        let mut cut = false;
        self.age += 1;
        self.low = self.low.min(remainder);
        if self.age > TRIED && remainder > WORSE * self.low && self.most > LEAST {
            self.most = (0.5 * self.most.min(self.far)).max(LEAST);
            (self.low, self.age) = (remainder, 0);
            cut = true;
        }
        self.far = (self.far * FASTER).min(self.most);
        self.waited += 1;
        if remainder < 0.5 * self.mark {
            (self.mark, self.waited) = (remainder, 0);
        }
        self.calm |= self.waited > PATIENCE && remainder < NEAR;
        cut || self.calm != calm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_grow_and_are_cut_where_they_fail() {
        let mut p = Pace::steady();
        (0..60).for_each(|i| assert!(!p.after(0.8f64.powi(i))));
        assert_eq!(p.far, MOST);
        assert!(p.after(1.0));
        (0..4).for_each(|_| assert!(!p.after(1.0)));
        assert_eq!(p.far, 0.5 * MOST);
        assert!(!p.calm);
        for _ in 0..PATIENCE + 1 {
            p.after(1.0);
        }
        assert!(!p.calm);
        p.after(0.5 * NEAR);
        for _ in 0..PATIENCE + 1 {
            p.after(0.5 * NEAR);
        }
        assert!(p.calm);
    }
}
