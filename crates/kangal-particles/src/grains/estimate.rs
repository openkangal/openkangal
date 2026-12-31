// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study will take, before it starts.

use super::{Settings, Study};

/// A contact worked out in one step, s, on one thread of a usual computer:
/// measured numbers are better, see [`Estimate::seconds_at`].
const CONTACT: f64 = 6e-8;
/// What each ball costs beside its contacts, as so many of them; and how
/// many of them a ball in a heap has near it.
const OWN: f64 = 6.0;
const NEAR: f64 = 12.0;
/// Bytes a ball and a grain need while it runs, and a grain in a picture.
const BALL: f64 = 3900.0;
const BODY: f64 = 360.0;
const SEEN: f64 = 144.0;
/// Threads are not all of use all of the time.
const SHARE: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub grains: usize,
    pub balls: usize,
    /// s.
    pub step: f64,
    pub steps: f64,
    pub bytes: f64,
    /// s of waiting; a guess that may be off by three times to either side.
    pub seconds: f64,
}

impl Estimate {
    /// The same when one ball takes `each` s in a step on this computer.
    #[must_use]
    pub fn seconds_at(self, each: f64) -> Estimate {
        Estimate {
            seconds: self.steps * self.balls as f64 * each,
            ..self
        }
    }
}

pub fn estimated(study: &Study, settings: &Settings) -> Estimate {
    let balls_of = |kind: usize| study.kinds[kind].shape.balls().len() as f64;
    let mut grains = study.start.len() as f64;
    let mut balls: f64 = study.start.iter().map(|g| balls_of(g.kind)).sum();
    for i in &study.inflows {
        let [lo, hi] = study.kinds[i.kind].sizes;
        let usual = study.mass(i.kind, 0.5 * (lo + hi));
        let more = i.wanted(study.end) / usual;
        grains += more;
        balls += more * balls_of(i.kind);
    }
    let step = settings.step.unwrap_or_else(|| study.safe_step());
    let steps = (study.end / step).ceil();
    let there = std::thread::available_parallelism().map_or(1, |n| n.get());
    let work = balls * (OWN + NEAR);
    let threads = crate::parallel::threads(settings.threads, work as usize).min(there);
    let faster = 1.0 + SHARE * (threads as f64 - 1.0);
    Estimate {
        grains: grains as usize,
        balls: balls as usize,
        step,
        steps,
        bytes: balls * BALL + grains * (BODY + SEEN * settings.frames as f64),
        seconds: steps * work * CONTACT / faster,
    }
}
