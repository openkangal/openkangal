// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a result can be trusted: the balance of the heat, how well the
//! mesh follows the flux and where it does not, and the error of the steps
//! in time. Design: `docs/design/heat.md`, "Quality".

use crate::result::Balance;

/// Limits of the parts below which a value counts as good, and above which
/// it counts as poor.
const BALANCE: [f64; 2] = [1e-4, 1e-2];
const FLUX: [f64; 2] = [0.05, 0.15];
const VIEW: [f64; 2] = [0.02, 0.05];
/// The error of a step against what was asked for.
const STEP: [f64; 2] = [1.0, 3.0];

/// A plain judgement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    #[default]
    Good,
    /// Usable, but worth a look at the reasons.
    Fair,
    /// Not to be relied on.
    Poor,
}

/// Where the mesh follows the flux worst.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CriticalPlace {
    pub body: usize,
    pub element: usize,
    /// The middle of the element.
    pub at: [f64; 3],
    /// How far the flux in the element is from that of its surroundings, as
    /// a part of the largest flux.
    pub off: f64,
}

/// How well the steps in time follow what happens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepQuality {
    /// The largest error (K) estimated for one step that was kept, and when.
    pub largest_error: f64,
    pub at: f64,
    /// The error (K) a step was allowed.
    pub accuracy: f64,
    pub steps: usize,
    /// Steps thrown away and made again smaller.
    pub repeated: usize,
}

/// What speaks for and against a result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatQuality {
    /// Heat in against heat out and heat stored; over time, of all the heat
    /// from the start to the end, mJ.
    pub balance: Balance,
    /// The change (K) the last round of the equations still made.
    pub remainder: f64,
    /// The estimated error of the flux over all bodies, as a part of it.
    pub flux_error: f64,
    /// The elements that make most of this error, the worst first.
    pub critical: Vec<CriticalPlace>,
    /// The part of the views in enclosures that the numbers missed and that
    /// was shared out; `None` without enclosures.
    pub view_error: Option<f64>,
    /// Only over time.
    pub steps: Option<StepQuality>,
}

/// One of the things judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Balance,
    /// The size of the elements at the critical places.
    Mesh,
    /// How well the faces of enclosures see each other.
    Views,
    Steps,
}

impl HeatQuality {
    /// Each aspect with its own verdict.
    pub fn aspects(&self) -> Vec<(Aspect, Verdict)> {
        let mut out = vec![
            (Aspect::Balance, judge(self.balance.error, BALANCE)),
            (Aspect::Mesh, judge(self.flux_error, FLUX)),
        ];
        if let Some(v) = self.view_error {
            out.push((Aspect::Views, judge(v, VIEW)));
        }
        if let Some(s) = self.steps {
            let part = s.largest_error / s.accuracy.max(f64::MIN_POSITIVE);
            out.push((Aspect::Steps, judge(part, STEP)));
        }
        out
    }

    /// The worst of its aspects.
    pub fn verdict(&self) -> Verdict {
        let all = self.aspects().into_iter().map(|a| a.1);
        all.max().unwrap_or_default()
    }
}

fn judge(value: f64, [good, poor]: [f64; 2]) -> Verdict {
    if value <= good {
        Verdict::Good
    } else if value <= poor {
        Verdict::Fair
    } else {
        // Also what is not a number.
        Verdict::Poor
    }
}
