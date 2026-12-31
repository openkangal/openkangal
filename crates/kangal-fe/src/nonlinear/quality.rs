// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a nonlinear result can be trusted: what every step tells about
//! itself, and a plain verdict. Design: `docs/design/nonlinear.md`,
//! "Quality".

use std::fmt;

/// The checks of one balanced step. All are parts of what they belong to; 0
/// is best.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quality {
    /// The forces left at the free nodes against those at work.
    pub left: f64,
    /// The sum of loads, supports and beds against the loads and supports.
    pub balance: f64,
    /// The work of the loads since the start against the elastic energy and
    /// the plastic work: what the size of the steps costs. 0 as long as
    /// nothing flows, because the steps then do not matter.
    pub energy: f64,
    /// How much the change of volume varies inside single elements that have
    /// yielded, as a strain (root of the mean square). Plastic flow keeps the
    /// volume, so a large value asks for smaller elements.
    pub volume: f64,
    /// The drag of weak damping against the forces at work: so far the state
    /// is from one of real balance.
    pub drag: f64,
    /// The largest shear of a point that flowed by a law of its own. Such a law
    /// counts from one start shape, which is right while the directions of the
    /// strain stay; the laws of the program begin anew in every step.
    pub sheared: f64,
}

/// What the checks say together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trust {
    Good,
    /// Usable with care.
    Fair,
    Poor,
}

/// One remark of the verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Doubt {
    Balance(f64),
    Energy(f64),
    Volume(f64),
    /// The stress jumps from element to element by this part of itself.
    Stress(f64),
    /// The weak damping carries this part of the forces.
    Drag(f64),
    /// A law of its own was sheared so far.
    Sheared(f64),
}

/// The verdict with its reasons.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub trust: Trust,
    pub doubts: Vec<Doubt>,
}

/// From where a check is fair, and from where it is poor.
const BALANCE: [f64; 2] = [1e-3, 1e-2];
const ENERGY: [f64; 2] = [0.03, 0.10];
const VOLUME: [f64; 2] = [0.01, 0.05];
const STRESS: [f64; 2] = [0.10, 0.25];
const DRAG: [f64; 2] = [3e-3, 1e-2];
/// Sheared by 1 metal comes out 3 % too soft from one start shape, by 2 a
/// fifth.
pub const SHEARED: [f64; 2] = [1.0, 2.0];

impl Quality {
    /// The verdict on a step whose stress jumps by `stress_error`
    /// ([`super::KeptStep::stress_error`]).
    pub fn verdict(&self, stress_error: f64) -> Verdict {
        let checks = [
            (
                Doubt::Balance(kangal_field::larger(self.balance, self.left)),
                BALANCE,
            ),
            (Doubt::Energy(self.energy), ENERGY),
            (Doubt::Volume(self.volume), VOLUME),
            (Doubt::Stress(stress_error), STRESS),
            (Doubt::Drag(self.drag), DRAG),
            (Doubt::Sheared(self.sheared), SHEARED),
        ];
        let mut out = Verdict {
            trust: Trust::Good,
            doubts: Vec::new(),
        };
        for (doubt, [fair, poor]) in checks {
            let (Doubt::Balance(v)
            | Doubt::Energy(v)
            | Doubt::Volume(v)
            | Doubt::Stress(v)
            | Doubt::Drag(v)
            | Doubt::Sheared(v)) = doubt;
            // A value that is no number is poor.
            let trust = if v < fair {
                continue;
            } else if v < poor {
                Trust::Fair
            } else {
                Trust::Poor
            };
            out.trust = out.trust.max(trust);
            out.doubts.push(doubt);
        }
        out
    }
}

impl fmt::Display for Doubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Doubt::Balance(v) => write!(f, "{:.2} % of the forces are not in balance", 100.0 * v),
            Doubt::Energy(v) => write!(
                f,
                "work and energy differ by {:.1} %: take smaller steps",
                100.0 * v
            ),
            Doubt::Volume(v) => write!(
                f,
                "the volume varies by {:.1} % inside elements that flow: take smaller elements",
                100.0 * v
            ),
            Doubt::Stress(v) => write!(
                f,
                "the stress jumps by {:.0} % between elements: take smaller elements",
                100.0 * v
            ),
            Doubt::Drag(v) => write!(
                f,
                "weak damping carries {:.1} % of the forces: the part is still on its way",
                100.0 * v
            ),
            Doubt::Sheared(v) => write!(f, "{}", sheared(*v)),
        }
    }
}

/// What is said of a law of its own that was sheared by `by`.
pub fn sheared(by: f64) -> String {
    format!(
        "a body with a law of its own flowed and was sheared by {by:.1}: such a law counts from \
         one start shape, and where the directions of the strain turn its stress comes out too \
         low, by about 3 % at 1 and a fifth at 2; take a metal with a hardening curve there"
    )
}
