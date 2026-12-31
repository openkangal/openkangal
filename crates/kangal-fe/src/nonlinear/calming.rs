// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weak damping: a drag against every motion, so small that it does not count
//! where the balance is stable. Where a part snaps over it slows the jump,
//! and the steps run to the next balance. Design: `docs/design/nonlinear.md`,
//! "Weak damping".
//!
//! The drag of a step is `c V (u - u0) / span`: that of a body with the
//! volume `V` that goes evenly through a thing as tough as `c`, one step of
//! the implicit Euler method. A stage lasts 1, whatever its hours.

use super::forces::Factors;
use super::inertia::{Inertia, Masses};
use super::newton::{dot, norm, Balanced};
use super::steps::{Early, Failed, Way, CUT};
use super::{Cause, Law, NonlinearError, Reached, Study};
use kangal_linsolve::SolveError;

/// No step is smaller while there is damping, as a part of the stage: a jump
/// needs far smaller ones than a load that rises.
pub(super) const LEAST: f64 = 1e-7;
/// The drag counts no more when it is this part of the forces.
const STILL: f64 = 1e-3;
/// While the loads stand each step takes this much longer than the last one,
/// and so many of them are made at most.
const LONGER: f64 = 3.0;
const ROUNDS: usize = 40;

pub(super) struct Calm<'a> {
    /// The volume in the place of the mass.
    volumes: &'a Masses,
    /// The part of the energy it may take.
    part: f64,
    /// `c`; 0 until the first balanced step tells how stiff the model is.
    strength: f64,
    work: f64,
}

pub(super) fn check(study: &Study) -> Result<(), NonlinearError> {
    let Some(part) = study.drag else {
        return Ok(());
    };
    if !(part > 0.0 && part <= 0.1) {
        return Err(NonlinearError::Input(
            "weak damping takes a part of the energy between 0 and a tenth",
        ));
    }
    let what = if study.laws.iter().any(Law::takes_time) {
        "weak damping beside creep or relaxation, which both read the time"
    } else if study.stages.iter().any(|s| s.follow.is_some()) {
        "weak damping on a way beyond the largest load: one of the two is enough"
    } else {
        return Ok(());
    };
    Err(NonlinearError::NotYet(what))
}

impl<'a> Calm<'a> {
    pub fn new(volumes: &'a Masses, part: f64) -> Calm<'a> {
        Calm {
            volumes,
            part,
            strength: 0.0,
            work: 0.0,
        }
    }

    /// What going on from a kept state needs: strength and work.
    pub fn kept(&self) -> [f64; 2] {
        [self.strength, self.work]
    }

    pub fn go_on(&mut self, [strength, work]: [f64; 2]) {
        (self.strength, self.work) = (strength, work);
    }
}

impl Way<'_> {
    /// Sets the drag for a step that takes `span` of the stage.
    pub fn brake(&mut self, span: f64) {
        let Some(calm) = &self.calm else { return };
        self.newton.inertia = (calm.strength > 0.0).then(|| Inertia {
            masses: calm.volumes,
            stiff: calm.strength / span,
            from: self.state.u.clone(),
            steady: vec![0.0; self.state.u.len()],
            // The step itself says how long it takes.
            hours: 0.0,
        });
    }

    /// Writes down what the drag did in a balanced step, and learns from it
    /// how strong it is to be: were the whole stage like this step, its work
    /// would be the wanted part of the strain work.
    pub fn book(&mut self, balanced: &Balanced) {
        let Some(calm) = &mut self.calm else { return };
        let change: Vec<f64> = (balanced.state.u.iter().zip(&self.state.u))
            .map(|(a, b)| a - b)
            .collect();
        let forces = &balanced.forces;
        calm.work -= dot(&forces.inertia, &change);
        let acts = norm(&forces.outer).max(0.1 * self.newton.scale);
        let share = norm(&forces.inertia) / acts.max(f64::MIN_POSITIVE);
        self.record.drag = (share, calm.work);
        let rise = forces.inner.iter().zip(&self.record.book.inner);
        let strain: f64 = rise.zip(&change).map(|((a, b), d)| 0.5 * (a - b) * d).sum();
        let moved = dot(&change, &calm.volumes.times(&change));
        let wanted = calm.part * strain / moved;
        if wanted > 0.0 && wanted.is_finite() {
            calm.strength = match calm.strength {
                0.0 => wanted,
                known if self.learns => known.min(wanted),
                known => known,
            };
        }
        self.learns = false;
    }

    /// Holds the loads until the drag has died away, then balances once
    /// without it. `first`: the span of the last step.
    pub fn settle(
        &mut self,
        stage: usize,
        at: &Factors,
        first: f64,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        if self.calm.as_ref().is_none_or(|c| c.strength == 0.0) {
            return Ok(None);
        }
        let mut span = first;
        for _ in 0..ROUNDS {
            if self.record.drag.0 <= STILL {
                return self.let_go(stage, at);
            }
            span *= LONGER;
            loop {
                (self.ready).meet_again(&self.state.u, &mut self.state.past, false)?;
                self.brake(span);
                self.span = Some(span);
                let result = self.step(stage, [1.0, 1.0], at, None, LEAST);
                self.span = None;
                match result {
                    Ok(balanced) => {
                        self.take(Reached { stage, part: 1.0 }, balanced);
                        break;
                    }
                    Err(Failed::Stopped) => return Ok(Some((1.0, Early::Stopped))),
                    Err(Failed::TooLarge(n)) => return Err(SolveError::TooLarge(n).into()),
                    Err(failed) if span <= LEAST => {
                        return Ok(Some((1.0, Early::Limit(self.cause(failed)))))
                    }
                    Err(_) => span = (CUT * span).max(LEAST),
                }
            }
        }
        let body = self.record.moving.body;
        Ok(Some((1.0, Early::Limit(Cause::Adrift { body }))))
    }

    /// The last bit of the drag goes. Where the model does not stand without
    /// it the state stays as it is.
    fn let_go(
        &mut self,
        stage: usize,
        at: &Factors,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        self.newton.inertia = None;
        match self.step(stage, [1.0, 1.0], at, None, LEAST) {
            Ok(balanced) => self.take(Reached { stage, part: 1.0 }, balanced),
            Err(Failed::Stopped) => return Ok(Some((1.0, Early::Stopped))),
            Err(Failed::TooLarge(n)) => return Err(SolveError::TooLarge(n).into()),
            Err(_) => {}
        }
        Ok(None)
    }
}
