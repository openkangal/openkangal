// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one place where a law of material plugs in: what one point answers in
//! one step. A law sees a strain, the numbers it kept and the time, never a
//! mesh, a solver or its neighbours. [`super::Law::Own`] takes such a law
//! into a nonlinear study, a motion and an impact alike. Design:
//! `docs/design/nonlinear.md`, "A law of its own".
//!
//! `built_in.rs`: the laws of the program behind the same call. `embed.rs`: a
//! law at a point of a body. `turned.rs`: a law with directions of its own.
//! `freed.rs`: sheets and bars. `differences.rs`: the slope of a law that
//! gives none.

mod built_in;
mod differences;
mod embed;
mod freed;
mod turned;

#[cfg(test)]
mod body_tests;
#[cfg(test)]
mod tests;

pub use built_in::BuiltIn;
pub use differences::slope_by_differences;
pub use freed::{freed, Freed, BAR, SHEET};
pub use turned::Turned;

pub(super) use embed::embedded;

use super::MOST_BRANCHES;
use std::fmt::{self, Debug};
use std::sync::Arc;

/// The most numbers a law may keep at a point.
pub const MOST_NUMBERS: usize = 6 * MOST_BRANCHES;

/// A number that a law keeps at every point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number {
    pub name: &'static str,
    /// As it is written; empty for a plain number.
    pub unit: &'static str,
}

/// What a law says once, before the run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    /// What it keeps at a point, at most [`MOST_NUMBERS`]. Every number is 0
    /// before anything happened: one that starts elsewhere is kept as its
    /// change.
    pub numbers: &'static [Number],
    /// Shear and bulk modulus without strain, MPa.
    pub shear: f64,
    pub bulk: f64,
    /// Its mean stress is `bulk` times the change of volume and nothing else,
    /// while the shape flows without one: elements then share the change of
    /// volume and do not lock.
    pub shares_volume: bool,
    /// It answers otherwise when a load lasts.
    pub needs_time: bool,
    /// Its slope is a symmetric matrix.
    pub symmetric: bool,
    /// It may become stiffer than `shear` and `bulk` say. Engines that step
    /// through time without equations take their step from these.
    pub stiffens: bool,
    /// Which of its numbers says that the point lets go, from 1 on. Engines
    /// that can take elements out do so then; for others such a law has to
    /// answer on.
    pub lets_go: Option<usize>,
}

/// One step of one point. Strains in the order `xx yy zz yz xz xy`, with
/// engineering shear: small ones, or logarithmic ones on the undeformed axes,
/// so a turn of the body never enters a law. The strain that warmth wants is
/// taken off already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointStep {
    /// At the end of the step, and at its start.
    pub strain: [f64; 6],
    pub before: [f64; 6],
    /// How long it takes; 0: time does not count.
    pub seconds: f64,
    /// The size of the element around it, the edge of a cube of its
    /// undeformed volume, mm; 0: a point alone. For laws that lose their
    /// strength over a length.
    pub size: f64,
    /// The mean stress its neighbours share with it, MPa, where the engine
    /// knows it: for looking at the state of stress only.
    pub mean: Option<f64>,
    /// Is the slope asked for?
    pub slope: bool,
}

/// What a law answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointAnswer {
    /// At the end of the step, MPa.
    pub stress: [f64; 6],
    /// The change of the stress with the strain at the end of the step, for
    /// the same start: row by row. `None`: it is found by differences.
    pub slope: Option<[[f64; 6]; 6]>,
    /// The energy per volume it holds now, and what this step turned to heat,
    /// MPa.
    pub stored: f64,
    pub lost: f64,
    /// The equivalent plastic strain gained in this step, and that of creep.
    pub flowed: f64,
    pub crept: f64,
}

/// Why a law gives no answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointFault {
    /// The step is too long; it can take this share of it.
    TooLong(f64),
    /// Its values end before this strain; in words what ends.
    EndOfData(&'static str),
    /// It found no answer; in words why.
    Failed(&'static str),
}

impl fmt::Display for PointFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PointFault::TooLong(_) => write!(f, "the material cannot follow so long a step"),
            PointFault::EndOfData(what) => write!(f, "the values of the material end: {what}"),
            PointFault::Failed(why) => write!(f, "the material gives no answer: {why}"),
        }
    }
}

/// A law of material.
pub trait PointLaw: Debug + Send + Sync {
    fn about(&self) -> About;

    /// The answer to a step of a point that kept `kept` at its start, and in
    /// `keeps`, which holds the same at first, what it keeps at the end. The
    /// same input gives the same answer: nothing is remembered elsewhere, for
    /// a step is tried many times before it is taken.
    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault>;

    /// What makes its values unusable, in words.
    fn fault(&self) -> Option<&'static str> {
        None
    }
}

/// A law of material as a body has it. Two are equal when they are the same
/// one, not when they would answer alike.
#[derive(Clone, Debug)]
pub struct OwnLaw(Arc<dyn PointLaw>);

impl PartialEq for OwnLaw {
    fn eq(&self, other: &OwnLaw) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl OwnLaw {
    pub fn new(law: impl PointLaw + 'static) -> OwnLaw {
        OwnLaw(Arc::new(law))
    }

    pub fn about(&self) -> About {
        self.0.about()
    }

    /// The answer of the law, with a slope when one is asked for.
    pub fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let mut out = self.0.answer(step, kept, keeps)?;
        if step.slope && out.slope.is_none() {
            out.slope = Some(slope_by_differences(&*self.0, step, kept)?);
        }
        let sizes = [out.stored, out.lost, out.flowed, out.crept];
        let finite = out.stress.iter().chain(&sizes).chain(&*keeps);
        if finite
            .chain(out.slope.iter().flatten().flatten())
            .all(|v| v.is_finite())
        {
            Ok(out)
        } else {
            Err(PointFault::Failed("its answer is not a number"))
        }
    }

    /// What makes it unusable, in words.
    pub fn unusable(&self) -> Option<&'static str> {
        let about = self.about();
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if let Some(why) = self.0.fault() {
            Some(why)
        } else if !(positive(about.shear) && positive(about.bulk)) {
            Some("the moduli of its law are not usable")
        } else if about.numbers.len() > MOST_NUMBERS {
            Some("its law keeps more numbers at a point than there is room for")
        } else if !about.symmetric {
            Some("its law needs equations without symmetry, which a study in steps does not have")
        } else {
            None
        }
    }
}
