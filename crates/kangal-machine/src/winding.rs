// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which coil belongs to which phase, by the star of the slots (O. J. Tingley,
//! Electr. Rev. West. Electr. 66 (1915) 166; J. Pyrhönen, T. Jokinen, V.
//! Hrabovcová, Design of Rotating Electrical Machines, ch. 2): every coil is a
//! pointer at the angle its slot has in the field, and each sixth of a turn
//! belongs to one side of one phase.

use crate::field::PHASES;
use crate::MachineError;
use std::f64::consts::{FRAC_PI_3, TAU};

/// One side of a coil: its phase, and whether the current of the phase comes
/// towards the eye in it (1) or goes away (-1).
pub type CoilSide = (usize, f64);

/// What lies in the slots: in each the side of a coil that begins there, and
/// the side of one that ends there.
#[derive(Clone, Debug, PartialEq)]
pub struct Winding {
    pub pairs: usize,
    /// From the first side of a coil to its second one, slots.
    pub span: usize,
    pub begins: Vec<CoilSide>,
    pub ends: Vec<CoilSide>,
}

/// Counted to the left, phase B a third of a period after A.
const BELTS: [CoilSide; 6] = [
    (0, 1.0),
    (2, -1.0),
    (1, 1.0),
    (0, -1.0),
    (2, 1.0),
    (1, -1.0),
];

impl Winding {
    /// `span`: `None` for that of a pole, or the next shorter one.
    pub fn new(
        slots: usize,
        pairs: usize,
        span: Option<usize>,
        two_layers: bool,
    ) -> Result<Winding, MachineError> {
        if slots < 3 || pairs == 0 {
            return MachineError::refuse(format!(
                "{slots} slots and {pairs} pairs of poles make no winding of three phases"
            ));
        }
        let span = span.unwrap_or((slots / (2 * pairs)).max(1));
        if span == 0 || span >= slots {
            return MachineError::refuse(format!("a coil cannot go over {span} of {slots} slots"));
        }
        let belt = |j: usize| {
            // By whole numbers: a pointer on a border must not depend on rounding.
            let share = (6 * pairs * j) % (6 * slots);
            BELTS[share / slots % 6]
        };
        let coils: Vec<CoilSide> = (0..slots).map(belt).collect();
        let back = |j: usize| {
            let (phase, sign) = coils[(j + slots - span) % slots];
            (phase, -sign)
        };
        let mut out = Winding {
            pairs,
            span,
            begins: coils.clone(),
            ends: (0..slots).map(back).collect(),
        };
        if !two_layers && out.begins != out.ends {
            // Every second coil, each slot filled by one side.
            if slots % 2 == 1 || span.is_multiple_of(2) {
                return MachineError::refuse(format!(
                    "coils over {span} slots cannot lie in one layer in {slots} slots: use two \
                     layers"
                ));
            }
            for j in 0..slots {
                if j % 2 == 0 {
                    out.ends[j] = out.begins[j];
                } else {
                    out.begins[j] = out.ends[j];
                }
            }
        }
        if !out.is_even() {
            return MachineError::refuse(format!(
                "{slots} slots and {} poles give three phases that are not alike",
                2 * pairs
            ));
        }
        Ok(out)
    }

    pub fn slots(&self) -> usize {
        self.begins.len()
    }

    /// How many of `in_slot` conductors of each phase lie in slot `j`, all
    /// layers together.
    pub fn turns(&self, j: usize, in_slot: f64) -> [f64; PHASES] {
        let mut out = [0.0; PHASES];
        for (phase, sign) in [self.begins[j], self.ends[j]] {
            out[phase] += 0.5 * sign * in_slot;
        }
        out
    }

    /// What a field with `order` waves round the axis finds of a phase: the
    /// sum of its pointers over their number.
    fn seen(&self, phase: usize, order: usize) -> [f64; 2] {
        let mut sum = [0.0; 2];
        let mut count = 0.0;
        for j in 0..self.slots() {
            let angle = TAU * ((order * j) % self.slots()) as f64 / self.slots() as f64;
            for (p, sign) in [self.begins[j], self.ends[j]] {
                if p == phase {
                    sum[0] += sign * angle.cos();
                    sum[1] += sign * angle.sin();
                    count += 1.0;
                }
            }
        }
        if count > 0.0 {
            sum.map(|s| s / count)
        } else {
            [0.0; 2]
        }
    }

    /// The winding factor of the wave `order` times as short as that of the
    /// magnets.
    pub fn factor(&self, order: usize) -> f64 {
        let [x, y] = self.seen(0, order * self.pairs);
        x.hypot(y)
    }

    /// Are the phases as strong as each other and a third of a period apart?
    fn is_even(&self) -> bool {
        let all = [0, 1, 2].map(|p| self.seen(p, self.pairs));
        let (s, c) = (2.0 * FRAC_PI_3).sin_cos();
        let next = |[x, y]: [f64; 2]| [c * x - s * y, s * x + c * y];
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
        let size = all[0][0].hypot(all[0][1]);
        size > 0.05 && near(next(all[0]), all[1]) && near(next(all[1]), all[2])
    }

    /// Slots in each pole for each phase.
    pub fn per_pole_and_phase(&self) -> f64 {
        self.slots() as f64 / (2 * self.pairs * PHASES) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factor(slots: usize, poles: usize, span: Option<usize>) -> f64 {
        Winding::new(slots, poles / 2, span, true)
            .unwrap()
            .factor(1)
    }

    /// Values of the usual tables; those of whole slots per pole by
    /// `sin(π/6) / (q sin(π/6q))` times `sin(π/2 span/pole)`.
    #[test]
    fn winding_factors_are_those_of_the_tables() {
        let known = [
            (12, 10, None, 0.933_013),
            (12, 14, Some(1), 0.933_013),
            (9, 8, None, 0.945_214),
            (9, 10, Some(1), 0.945_214),
            (9, 6, None, 0.866_025),
            (12, 8, None, 0.866_025),
            (48, 8, None, 0.965_926),
            (36, 4, None, 0.959_795),
            (36, 4, Some(8), 0.945_214),
            (24, 4, Some(5), 0.933_013),
            (18, 16, None, 0.945_214),
            (6, 2, None, 1.0),
        ];
        for (slots, poles, span, value) in known {
            let own = factor(slots, poles, span);
            assert!((own - value).abs() < 1e-5, "{slots}/{poles}: {own} {value}");
        }
    }

    #[test]
    fn one_layer_takes_every_second_coil() {
        let w = Winding::new(12, 5, None, false).unwrap();
        assert_eq!(w.begins, w.ends);
        // 0.966 for one layer, 0.933 for two.
        assert!((w.factor(1) - 0.965_926).abs() < 1e-5);
        let w = Winding::new(48, 4, None, false).unwrap();
        assert!((w.factor(1) - 0.965_926).abs() < 1e-5);
        assert_eq!(w.per_pole_and_phase(), 2.0);
        assert!(Winding::new(9, 4, None, false).is_err());
    }

    #[test]
    fn slots_that_give_no_three_phases_are_refused() {
        for (slots, pairs) in [(10, 4), (12, 3), (8, 2), (10, 1), (2, 1)] {
            assert!(
                Winding::new(slots, pairs, None, true).is_err(),
                "{slots}/{pairs}"
            );
        }
    }

    #[test]
    fn turns_of_all_slots_cancel() {
        let w = Winding::new(12, 5, None, true).unwrap();
        let mut sum = [0.0; 3];
        for j in 0..12 {
            let own = w.turns(j, 20.0);
            (0..3).for_each(|p| sum[p] += own[p]);
        }
        assert!(sum.iter().all(|s| s.abs() < 1e-12));
    }
}
