// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a result can be trusted. An explicit computation always ends with
//! numbers; whether they are right shows in the balance of the energy, which
//! nothing in the method forces. Design: `docs/design/impact.md`, "Quality".

use crate::{Ending, Outcome, Through};
use kangal_fe::nonlinear::{sheared, Balance, SHEARED};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trust {
    Good,
    /// Usable with care.
    Fair,
    Poor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Doubt {
    /// It broke down before its end.
    Ending,
    /// It ended where a curve of a material does.
    Curve,
    /// Energy is missing or too much.
    Balance(Balance),
    /// The viscosity took this part: waves shorter than the elements.
    Smoothing(f64),
    /// The springs of the contacts hold this part at the most.
    Contact(f64),
    /// Bodies went into each other by this part of a facet.
    Depth(f64),
    /// This part of the elements broke.
    Broken(f64),
    /// A body went through itself or, `true`, through another one.
    Through(bool),
    /// A body with a law of its own was sheared so far.
    Sheared(f64),
}

/// The verdict with its reasons.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub trust: Trust,
    pub doubts: Vec<Doubt>,
}

/// From where a check is fair and from where it is poor.
const BALANCE: [f64; 2] = [0.01, 0.05];
const SMOOTHING: [f64; 2] = [0.10, 0.30];
const CONTACT: [f64; 2] = [0.05, 0.20];
const DEPTH: [f64; 2] = [0.10, 0.30];
const BROKEN: [f64; 2] = [0.02, 0.20];

impl Outcome {
    /// The energy that is missing or too much, against what the run was given.
    pub fn balance(&self) -> Balance {
        let each = self.history.iter();
        let told = each.map(|h| [h.time, h.energies.found(), h.energies.brought()]);
        Balance::of(told)
    }

    pub fn verdict(&self) -> Verdict {
        let balance = self.balance();
        let most = |of: &dyn Fn(&crate::HistoryPoint) -> f64| {
            self.history.iter().map(of).fold(0.0, kangal_field::larger)
        };
        let part = |off: f64| Balance { off, ..balance }.share();
        let smoothed = part(most(&|h| h.energies.smoothing));
        let springs = part(most(&|h| h.energies.contact));
        let broken = most(&|h| h.broken);
        let broke = self.ending.broke_down();
        let short = matches!(
            self.ending,
            Ending::BeyondCurve { .. } | Ending::NoAnswer { .. }
        );
        let gone = |other: bool| {
            let is = |t: &Through| (t.bodies[0] != t.bodies[1]) == other;
            f64::from(u8::from(self.through.iter().any(is)))
        };
        let checks = [
            (
                Doubt::Ending,
                if broke { f64::INFINITY } else { 0.0 },
                [1.0; 2],
            ),
            (
                Doubt::Curve,
                f64::from(u8::from(short)),
                [1.0, f64::INFINITY],
            ),
            (Doubt::Balance(balance), balance.share(), BALANCE),
            (Doubt::Smoothing(smoothed), smoothed, SMOOTHING),
            (Doubt::Contact(springs), springs, CONTACT),
            (Doubt::Depth(self.depth), self.depth, DEPTH),
            (Doubt::Broken(broken), broken, BROKEN),
            (Doubt::Through(false), gone(false), [1.0; 2]),
            (Doubt::Through(true), gone(true), [1.0; 2]),
            (Doubt::Sheared(self.sheared), self.sheared, SHEARED),
        ];
        let mut out = Verdict {
            trust: Trust::Good,
            doubts: Vec::new(),
        };
        for (doubt, v, [fair, poor]) in checks {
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
            Doubt::Ending => write!(f, "the numbers broke down before the end"),
            Doubt::Curve => write!(f, "it ended early, where the values of a material do"),
            Doubt::Balance(v) => write!(f, "{v}: take shorter steps"),
            Doubt::Smoothing(v) => write!(
                f,
                "{:.0} % of the energy went into smoothing waves: take smaller elements",
                100.0 * v
            ),
            Doubt::Contact(v) => write!(
                f,
                "the springs of the contacts held {:.0} % of the energy: take smaller elements",
                100.0 * v
            ),
            Doubt::Depth(v) => write!(
                f,
                "bodies went into each other by {:.0} % of an element: take smaller elements",
                100.0 * v
            ),
            Doubt::Broken(v) => write!(
                f,
                "{:.0} % of the elements broke: the result depends on their size",
                100.0 * v
            ),
            Doubt::Through(other) => write!(
                f,
                "a body went through {}: nothing pushed there, so forces and stresses are too \
                 low from then on and it moves too far",
                if *other { "another one" } else { "itself" }
            ),
            Doubt::Sheared(v) => write!(f, "{}", sheared(*v)),
        }
    }
}
