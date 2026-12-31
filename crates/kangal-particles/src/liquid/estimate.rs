// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study of a liquid will take, before it starts.

use super::{Settings, Study};

/// A pair worked out from one side in one step, s, on one thread of a usual
/// computer.
const PAIR: f64 = 1.1e-8;
/// Neighbours a parcel looks at inside the liquid.
const NEAR: f64 = 110.0;
/// Bytes a parcel needs while it runs, and in a picture.
const PARCEL: f64 = 2100.0;
const SEEN: f64 = 72.0;
/// Threads are not all of use all of the time.
const SHARE: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub parcels: usize,
    /// s.
    pub step: f64,
    pub steps: f64,
    pub bytes: f64,
    /// s of waiting; a guess that may be off by three times to either side.
    pub seconds: f64,
}

pub fn estimated(study: &Study, settings: &Settings) -> Estimate {
    let own = study.spacing.powi(3);
    let more = study.inflows.iter().map(|i| i.wanted(study.end) / own);
    let parcels = study.start.len() as f64 + more.sum::<f64>();
    let step = study.safe_step(settings);
    let steps = (study.end / step).ceil();
    let work = parcels * NEAR;
    let there = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = crate::parallel::threads(settings.threads, work as usize).min(there);
    let faster = 1.0 + SHARE * (threads as f64 - 1.0);
    Estimate {
        parcels: parcels as usize,
        step,
        steps,
        bytes: parcels * (PARCEL + SEEN * settings.frames as f64),
        seconds: steps * work * PAIR / faster,
    }
}
