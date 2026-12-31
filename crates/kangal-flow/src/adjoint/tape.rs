// SPDX-License-Identifier: AGPL-3.0-or-later
//! Derivatives of one number in all that went into it: every step of a small calculation
//! is noted down and then gone through backwards (Griewank & Walther, *Evaluating
//! Derivatives*). Used for the shape of one face at a time.

use glam::DVec3;
use std::cell::RefCell;
use std::ops::{Add, Mul, Neg, Sub};

/// What a step was made of, with how much it changes with each.
type Step = [(u32, f64); 2];

#[derive(Default)]
pub(super) struct Tape {
    steps: RefCell<Vec<Step>>,
}

/// A number on the tape.
#[derive(Clone, Copy)]
pub(super) struct Num<'t> {
    tape: &'t Tape,
    at: u32,
    pub v: f64,
}

impl Tape {
    pub fn clear(&self) {
        self.steps.borrow_mut().clear();
    }

    fn note(&self, v: f64, step: Step) -> Num<'_> {
        let mut steps = self.steps.borrow_mut();
        steps.push(step);
        Num {
            tape: self,
            at: steps.len() as u32 - 1,
            v,
        }
    }

    /// A number that goes in, or one that does not change.
    pub fn num(&self, v: f64) -> Num<'_> {
        let at = self.steps.borrow().len() as u32;
        self.note(v, [(at, 0.0); 2])
    }

    pub fn way(&self, v: DVec3) -> Way<'_> {
        Way([self.num(v.x), self.num(v.y), self.num(v.z)])
    }

    /// How `of` changes with every number noted before it.
    pub fn back(&self, of: Num) -> Vec<f64> {
        let steps = self.steps.borrow();
        let mut out = vec![0.0; steps.len()];
        out[of.at as usize] = 1.0;
        for i in (0..steps.len()).rev() {
            let own = out[i];
            if own != 0.0 {
                for (from, by) in steps[i] {
                    if from as usize != i {
                        out[from as usize] += own * by;
                    }
                }
            }
        }
        out
    }
}

impl<'t> Num<'t> {
    fn from(self, v: f64, by: f64) -> Num<'t> {
        self.tape.note(v, [(self.at, by), (self.at, 0.0)])
    }

    pub fn sqrt(self) -> Num<'t> {
        let v = self.v.sqrt();
        self.from(v, 0.5 / v)
    }

    pub fn over(self, o: Num<'t>) -> Num<'t> {
        let v = self.v / o.v;
        self.tape.note(v, [(self.at, 1.0 / o.v), (o.at, -v / o.v)])
    }

    /// The larger, or the smaller, of a number and one that does not change.
    pub fn at_least(self, low: f64) -> Num<'t> {
        if self.v >= low {
            self
        } else {
            self.tape.num(low)
        }
    }

    pub fn at_most(self, high: f64) -> Num<'t> {
        if self.v <= high {
            self
        } else {
            self.tape.num(high)
        }
    }

    pub fn max(self, o: Num<'t>) -> Num<'t> {
        if self.v >= o.v {
            self
        } else {
            o
        }
    }

    /// What it changes by, read from [`Tape::back`].
    pub fn of(self, back: &[f64]) -> f64 {
        back[self.at as usize]
    }
}

impl<'t> Add for Num<'t> {
    type Output = Num<'t>;
    fn add(self, o: Num<'t>) -> Num<'t> {
        self.tape.note(self.v + o.v, [(self.at, 1.0), (o.at, 1.0)])
    }
}
impl<'t> Sub for Num<'t> {
    type Output = Num<'t>;
    fn sub(self, o: Num<'t>) -> Num<'t> {
        self.tape.note(self.v - o.v, [(self.at, 1.0), (o.at, -1.0)])
    }
}
impl<'t> Mul for Num<'t> {
    type Output = Num<'t>;
    fn mul(self, o: Num<'t>) -> Num<'t> {
        self.tape
            .note(self.v * o.v, [(self.at, o.v), (o.at, self.v)])
    }
}
impl<'t> Mul<f64> for Num<'t> {
    type Output = Num<'t>;
    fn mul(self, o: f64) -> Num<'t> {
        self.from(self.v * o, o)
    }
}
impl<'t> Add<f64> for Num<'t> {
    type Output = Num<'t>;
    fn add(self, o: f64) -> Num<'t> {
        self.from(self.v + o, 1.0)
    }
}
impl<'t> Neg for Num<'t> {
    type Output = Num<'t>;
    fn neg(self) -> Num<'t> {
        self * -1.0
    }
}

/// A vector of such numbers.
#[derive(Clone, Copy)]
pub(super) struct Way<'t>(pub [Num<'t>; 3]);

impl<'t> Way<'t> {
    pub fn dot(self, o: Way<'t>) -> Num<'t> {
        self.0[0] * o.0[0] + self.0[1] * o.0[1] + self.0[2] * o.0[2]
    }

    /// With a vector that does not change.
    pub fn along(self, o: DVec3) -> Num<'t> {
        self.0[0] * o.x + self.0[1] * o.y + self.0[2] * o.z
    }

    pub fn length(self) -> Num<'t> {
        self.dot(self).sqrt()
    }

    pub fn times(self, f: Num<'t>) -> Way<'t> {
        Way(self.0.map(|v| v * f))
    }

    pub fn over(self, f: Num<'t>) -> Way<'t> {
        Way(self.0.map(|v| v.over(f)))
    }

    /// Not longer than this.
    pub fn no_longer(self, than: Num<'t>) -> Way<'t> {
        let long = self.dot(self);
        if long.v > than.v * than.v {
            self.times(than.over(long.sqrt()))
        } else {
            self
        }
    }

    pub fn of(self, back: &[f64]) -> DVec3 {
        DVec3::from_array(self.0.map(|v| v.of(back)))
    }
}

impl<'t> Add for Way<'t> {
    type Output = Way<'t>;
    fn add(self, o: Way<'t>) -> Way<'t> {
        Way([0, 1, 2].map(|i| self.0[i] + o.0[i]))
    }
}
impl<'t> Sub for Way<'t> {
    type Output = Way<'t>;
    fn sub(self, o: Way<'t>) -> Way<'t> {
        Way([0, 1, 2].map(|i| self.0[i] - o.0[i]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_back_agrees_with_small_steps() {
        let of = |p: DVec3, tape: &Tape| -> (f64, DVec3) {
            tape.clear();
            let a = tape.way(p);
            let b = tape.way(DVec3::new(0.3, -1.0, 2.0));
            let size = a.length();
            let c = (a.over(size) + b.times(size * 0.5 + 1.0)).no_longer(tape.num(1.5));
            let out =
                c.dot(a).over(size.at_least(0.1)) - a.along(DVec3::Y) * size.max(tape.num(9.0));
            let back = tape.back(out);
            (out.v, a.of(&back))
        };
        let tape = Tape::default();
        let p = DVec3::new(0.7, 0.2, -0.4);
        let (_, back) = of(p, &tape);
        for axis in 0..3 {
            let step = DVec3::AXES[axis] * 1e-5;
            let near = (of(p + step, &tape).0 - of(p - step, &tape).0) / 2e-5;
            assert!((back[axis] - near).abs() < 1e-8, "{axis}: {back} {near}");
        }
    }
}
