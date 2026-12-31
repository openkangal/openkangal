// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whole motion, from the start through every moment that is kept.

use crate::balance::rest;
use crate::energy::imbalance;
use crate::follow::follow;
use crate::integrate::Free;
use crate::peaks::Peaks;
use crate::project::{apart, CONTRADICTION};
use crate::start::{placed, set_going};
use crate::system::System;
use crate::{Energy, Freedom, Model, Moment, MotionError, Rest};

/// How a motion is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// How long, from 0 on.
    pub time: f64,
    /// So many moments are kept after the first, evenly spread.
    pub kept: usize,
    /// The error one step of a free motion may make, as a part of the size
    /// and of the speeds.
    pub accuracy: f64,
    /// It gives up after so many steps.
    pub most_steps: usize,
    /// It starts where all is in balance, found from the position it would
    /// start in; dry friction and contacts have no part in that.
    pub from_rest: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            time: 1.0,
            kept: 200,
            accuracy: 1e-8,
            most_steps: 2_000_000,
            from_rest: false,
        }
    }
}

/// Told how far it is, from 0 to 1; false stops it.
pub type Watch<'a> = &'a mut dyn FnMut(f64) -> bool;

/// How good a motion is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quality {
    /// The largest energy that came from nowhere or went missing, as a part
    /// of the largest that moved about.
    pub imbalance: f64,
    /// The furthest a joint came apart at a kept moment, as a part of the
    /// size, or as an angle.
    pub apart: f64,
    pub steps: usize,
    /// Steps that were taken again with a shorter one.
    pub rejected: usize,
    /// At some moment friction and the forces in the joints did not agree on
    /// one answer: something jams, or nearly.
    pub jammed: bool,
}

/// A motion.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub freedom: Freedom,
    /// By rising time, the first at 0.
    pub moments: Vec<Moment>,
    /// Beside them, by rising time: where a joint, a drive, a stop, a contact or
    /// what else passes a force carries more than at any of them. A few, not more
    /// than there are such things.
    pub peaks: Vec<Moment>,
    pub quality: Quality,
    /// Why it ended before its time, if it did; the moments up to there are
    /// kept.
    pub ended: Option<MotionError>,
    /// Where it rests, when that was asked for.
    pub rest: Option<Rest>,
}

impl Outcome {
    /// The moments and the peaks between them, by rising time.
    pub fn every(&self) -> Vec<&Moment> {
        let mut out: Vec<&Moment> = self.moments.iter().chain(&self.peaks).collect();
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    }
}

/// The steps of a run.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counted {
    pub steps: usize,
    pub rejected: usize,
    pub most: usize,
    pub jammed: bool,
}

/// Follows `model` through time. A motion that gets stuck on its way is no
/// error: see [`Outcome::ended`].
pub fn run(model: &Model, settings: &Settings, watch: Watch) -> Result<Outcome, MotionError> {
    let sound = |v: f64| v > 0.0 && v.is_finite();
    if !(sound(settings.time) && sound(settings.accuracy)) || settings.kept == 0 {
        return Err(MotionError::BadValue("the time".into()));
    }
    let sys = System::new(model)?;
    if settings.from_rest && model.has_bending() {
        let what = "a start at rest with parts that bend";
        return Err(MotionError::BadValue(what.into()));
    }
    if settings.from_rest && model.is_loose() {
        let what = "a start at rest, with play, a belt or a cam that only pushes,";
        return Err(MotionError::BadValue(what.into()));
    }
    let rest = match settings.from_rest {
        true => Some(rest(model, &mut || watch(0.0))?),
        false => None,
    };
    let mut s = match &rest {
        Some(found) => {
            let mut s = sys.as_told();
            s.places.clone_from(&found.places);
            s.turned.clone_from(&found.turned);
            s
        }
        None => placed(&sys)?,
    };
    set_going(&sys, &mut s)?;
    // From here on what bends does.
    s.stiff = false;
    s.ropes = sys.ropes(&s);
    let mut a = sys.answer(&s, 0.0, &[]);
    sys.note_meetings(&mut s, &a.touches);
    if !(a.contradiction <= CONTRADICTION) {
        return Err(MotionError::Fighting(0.0));
    }
    let freedom = Freedom::of(&sys, &s);
    let mut counted = Counted {
        most: settings.most_steps,
        jammed: !a.settled,
        ..Counted::default()
    };
    let mut sums = [0.0; 2];
    let mut moments = vec![Moment::of(&sys, &s, 0.0, &a, sums)];
    let mut peaks = Peaks::new(&sys, &s, &a);
    let mut furthest = distance(&sys, &s, 0.0);
    let mut free = Free::new(&sys, &s, settings.accuracy, settings.time);
    let mut ended = None;
    for k in 1..=settings.kept {
        if !watch((k - 1) as f64 / settings.kept as f64) {
            return Err(MotionError::Stopped);
        }
        let at = |k: usize| settings.time * k as f64 / settings.kept as f64;
        let span = (at(k - 1), at(k));
        let both = (&mut counted, &mut peaks);
        // How much of a belt is in each span follows only from its way there.
        let went = if freedom.left == 0 && model.belts.is_empty() && !model.has_bending() {
            follow(&sys, &mut s, &mut a, span, &mut sums, both)
        } else {
            free.go(&sys, &mut s, &mut a, span, &mut sums, both)
        };
        if let Err(why) = went {
            ended = Some(why);
            break;
        }
        furthest = kangal_field::larger(furthest, distance(&sys, &s, span.1));
        moments.push(Moment::of(&sys, &s, span.1, &a, sums));
        peaks.keep();
    }
    let energies: Vec<Energy> = moments.iter().map(|m| m.energy).collect();
    Ok(Outcome {
        freedom,
        moments,
        peaks: peaks.moments(&sys),
        quality: Quality {
            imbalance: imbalance(&energies),
            apart: furthest,
            steps: counted.steps,
            rejected: counted.rejected,
            jammed: counted.jammed,
        },
        ended,
        rest,
    })
}

/// How far the joints and drives are off at `t`.
fn distance(sys: &System, s: &crate::state::State, t: f64) -> f64 {
    let wanted: Vec<f64> = sys.equations.iter().map(|e| sys.wanted(e, t)[0]).collect();
    apart(sys, s, &sys.equations, &wanted)
}
