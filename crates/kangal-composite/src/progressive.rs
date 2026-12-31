// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens after the first failure: layer by layer the stiffness goes
//! while the loads grow (docs/design/composites.md, "Stepwise loss of
//! stiffness"). For a plate at one place, not for a structure.

use crate::error::CompositeError;
use crate::failure::{Criterion, Judge, Mode, Part, Reserve};
use crate::laminate::{Laminate, Place};
use crate::material::{Kind, Lamina};
use crate::response::{Loads, Response, Surroundings};
use serde::{Deserialize, Serialize};

/// What is left of the moduli of a layer that has failed, as a share.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rests {
    /// Across the fibres and in shear once the matrix is cracked.
    pub matrix: f64,
    /// Of everything once the fibres are broken.
    pub fibre: f64,
}

impl Default for Rests {
    /// Usual values, to be checked against tests.
    fn default() -> Rests {
        Rests {
            matrix: 0.1,
            fibre: 0.01,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Failure {
    pub layer: usize,
    pub place: Place,
    /// The factor on the loads at which this layer would fail as the laminate
    /// stands after the failures before it.
    pub factor: f64,
    /// The largest factor reached so far: a failure below it follows from the
    /// one before without more load.
    pub reached: f64,
    pub mode: Mode,
    /// The deformation at `reached` after this failure.
    pub response: Response,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// In the order in which they happen.
    pub failures: Vec<Failure>,
}

impl Course {
    pub fn first(&self) -> Option<&Failure> {
        self.failures.first()
    }

    /// The largest factor the laminate carries.
    pub fn last_factor(&self) -> Option<f64> {
        self.failures.last().map(|f| f.reached)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Whole,
    Cracked,
    Broken,
}

fn weaken(own: &Lamina, state: State, rests: &Rests) -> Lamina {
    let all = if state == State::Broken {
        rests.fibre
    } else {
        1.0
    };
    let matrix = if state == State::Whole {
        1.0
    } else {
        rests.matrix.min(1.0) * all
    };
    Lamina {
        e1: own.e1 * all,
        e2: own.e2 * matrix,
        // The contraction along 2 goes with the bond that carries it.
        nu12: own.nu12 * matrix / all,
        g12: own.g12 * matrix,
        g13: own.g13 * matrix,
        g23: own.g23 * matrix,
        ..*own
    }
}

impl Laminate {
    /// Lets `loads` grow until every layer has failed or nothing fails any
    /// more. A core stays as it is.
    pub fn failures(
        &self,
        loads: &Loads,
        around: &Surroundings,
        criterion: Criterion,
        rests: Rests,
    ) -> Result<Course, CompositeError> {
        let share = |v: f64| v > 0.0 && v <= 1.0;
        if !share(rests.matrix) || !share(rests.fibre) {
            return Err(CompositeError::Setting(
                "the rest of a stiffness is a share above 0 and up to 1",
            ));
        }
        let judges = self
            .layers()
            .iter()
            .enumerate()
            .map(|(n, _)| self.judge(n, criterion))
            .collect::<Result<Vec<_>, _>>()?;
        let mut states = vec![State::Whole; self.layers().len()];
        let mut now = self.clone();
        let mut out = Course {
            failures: Vec::new(),
        };
        let mut reached = 0.0f64;
        while let Some((layer, place, next)) = now.next_failure(loads, around, &judges, &states)? {
            reached = reached.max(next.factor);
            let kind = self.layers()[layer].material.kind;
            states[layer] = match next.mode.part(kind) {
                Part::Fibre => State::Broken,
                // A fabric without its matrix carries nothing on its own.
                _ if kind == Kind::Even => State::Broken,
                _ => State::Cracked,
            };
            now.layers_mut()[layer].material.lamina =
                weaken(&self.layers()[layer].material.lamina, states[layer], &rests);
            let at = Loads {
                forces: loads.forces.map(|v| v * reached),
                moments: loads.moments.map(|v| v * reached),
            };
            out.failures.push(Failure {
                layer,
                place,
                factor: next.factor,
                reached,
                mode: next.mode,
                response: now.response(&at, around)?,
            });
        }
        Ok(out)
    }

    fn next_failure(
        &self,
        loads: &Loads,
        around: &Surroundings,
        judges: &[Option<Judge>],
        states: &[State],
    ) -> Result<Option<(usize, Place, Reserve)>, CompositeError> {
        let dry = Surroundings::default();
        let grown = self.states(&self.response(loads, &dry)?, &dry);
        let constant = self.states(&self.response(&Loads::default(), around)?, around);
        let mut next: Option<(usize, Place, Reserve)> = None;
        for (c, g) in constant.iter().zip(&grown) {
            let Some(judge) = judges[g.layer] else {
                continue;
            };
            let placed = &self.layers()[g.layer];
            let (c, stress) = (placed.judged(c.stress), placed.judged(g.stress));
            let own = match states[g.layer] {
                State::Whole => judge.reserve(c, stress),
                State::Cracked => judge.reserve_of_fibres(c, stress),
                State::Broken => continue,
            };
            let sooner = next.is_none_or(|(_, _, n)| own.factor < n.factor);
            if own.factor.is_finite() && sooner {
                next = Some((g.layer, g.place, own));
            }
        }
        Ok(next)
    }
}
