// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settles a network or follows it over time (docs/design/network.md,
//! "How it is solved").

mod fluids;
mod jump;
mod layout;
mod lu;
mod moving;
mod newton;
mod over_time;
mod rooms;
mod steady;
mod system;
mod warm;

pub(crate) use system::{on_shaft, System};

use crate::error::NetworkError;
use crate::model::Network;
use crate::outcome::{read, Outcome};
use newton::Newton;
use over_time::{follow, Course};

/// What is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub how: How,
    /// How long, s; not used for a single steady state.
    pub time: f64,
    /// Moments kept after the first.
    pub kept: usize,
    /// The error a step in time may make, as a part of each value.
    pub error: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The steady state with everything as it is at time 0.
    Settled,
    /// What acts changes so slowly that the network is steady at every
    /// moment: a running line.
    Slowly,
    OverTime(Start),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// Tanks, shafts and controllers as they are said to start, no flow.
    AsGiven,
    /// From the steady state of time 0.
    Settled,
}

impl Default for Run {
    fn default() -> Run {
        Run {
            how: How::Settled,
            time: 1.0,
            kept: 200,
            error: 1e-3,
        }
    }
}

/// Computes `net`. `go_on` hears how much is done (0 to 1) and stops the
/// run by saying no.
pub fn run(
    net: &Network,
    asked: &Run,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Outcome, NetworkError> {
    crate::check::check(net)?;
    let timed = asked.how != How::Settled;
    if timed && !(asked.time.is_finite() && asked.time > 0.0 && asked.kept > 0) {
        return Err(NetworkError::Bad {
            part: "the run".into(),
            what: "the time",
        });
    }
    if timed && !(asked.error.is_finite() && asked.error > 0.0) {
        return Err(NetworkError::Bad {
            part: "the run".into(),
            what: "the error allowed",
        });
    }
    let s = System::new(net);
    let mut newton = Newton::new(&s);
    let start = steady::beginning(&s);
    let mut out = Outcome::default();
    let moment = |k: usize| asked.time * k as f64 / asked.kept as f64;
    match asked.how {
        How::Settled => {
            let x = steady::settle(&s, &mut newton, &start, 0.0, false, &mut || go_on(0.0))?;
            out.moments.push(read(&s, &x, 0.0));
        }
        How::Slowly => {
            let mut x = start;
            for k in 0..=asked.kept {
                let part = k as f64 / asked.kept as f64;
                let near = !out.moments.is_empty();
                let time = moment(k);
                let found = steady::settle(&s, &mut newton, &x, time, near, &mut || go_on(part));
                match found {
                    Ok(next) => {
                        out.moments.push(read(&s, &next, time));
                        x = next;
                    }
                    Err(NetworkError::Stopped) => return Err(NetworkError::Stopped),
                    Err(e) if k == asked.kept && out.moments.is_empty() => return Err(e),
                    Err(_) => out.without.push(time),
                }
            }
        }
        How::OverTime(from) => {
            let x = match from {
                Start::AsGiven => start,
                Start::Settled => {
                    steady::settle(&s, &mut newton, &start, 0.0, false, &mut || go_on(0.0))?
                }
            };
            out.moments.push(read(&s, &x, 0.0));
            let mut knots: Vec<f64> = net.courses().iter().flat_map(|c| c.knots()).collect();
            knots.retain(|k| *k > 0.0 && *k < asked.time);
            knots.sort_by(f64::total_cmp);
            knots.dedup();
            let course = Course {
                kept: (1..=asked.kept).map(moment).collect(),
                knots,
                error: asked.error.clamp(1e-7, 0.1),
            };
            let moments = &mut out.moments;
            let keep = |t: f64, x: &[f64]| moments.push(read(&s, x, t));
            out.steps = follow(&s, &mut newton, x, &course, keep, go_on)?;
        }
    }
    // A fluid that may boil has formulas with ends: beyond them nothing is told.
    for m in &out.moments {
        if let Some(n) = m.nodes.iter().position(|p| p.unknown) {
            return Err(NetworkError::OutOfRange {
                node: net.nodes[n].name.clone(),
                time: m.time,
            });
        }
    }
    Ok(out)
}
