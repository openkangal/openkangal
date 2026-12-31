// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stresses of a Harmonic Response study for the life: a sine at the
//! frequency at which the part moves most, or a run through all of them.

use crate::analysis::{FieldForm, FieldId, StudyKind, Values, SWEPT_CYCLES};
use crate::engines::{Fed, Job};
use kangal_analysis::fatigue::{swept_damage, FatigueError, Strength, SweptSine};
use kangal_analysis::AnalysisError;
use std::ops::Range;

pub(super) struct Swung<'a> {
    /// The largest stress of each place, MPa.
    pub size: &'a [f64],
    /// Hz.
    pub frequency: f64,
    /// How long one run takes, h, and the cycles kept for it.
    run: Option<(f64, [&'a [f64]; 5])>,
}

impl<'a> Swung<'a> {
    /// `like`: the result whose places count.
    pub fn of(job: &Job, fed: &'a Fed, like: &Fed) -> Result<Swung<'a>, AnalysisError> {
        const GONE: AnalysisError =
            AnalysisError::BadInput("the stresses of the harmonic response");
        let study = job.a.study(fed.input.from).ok_or(GONE)?;
        if fed.fields.skin.nodes != like.fields.skin.nodes {
            return Err(AnalysisError::Condition(format!(
                "{} was computed on another mesh than the random vibration: give both the same mesh",
                study.name
            )));
        }
        let (StudyKind::Harmonic(sweep), Values::Response(values)) =
            (study.kind, &fed.solution.values)
        else {
            return Err(GONE);
        };
        let step = fed.fields.steps.first().ok_or(GONE)?;
        let nodes = fed.fields.skin.nodes.len();
        let whole = |all: &'a [f64]| Some(all).filter(|s| s.len() == nodes);
        let kept =
            |form: &'static FieldForm| step.form(FieldId(form)).and_then(|f| whole(&f.sizes));
        let run = match sweep.hours() {
            None => None,
            Some(hours) => {
                let all: Option<Vec<&[f64]>> = SWEPT_CYCLES.iter().map(kept).collect();
                let cycles = all.and_then(|a| a.try_into().ok()).ok_or_else(|| {
                    AnalysisError::Condition(format!(
                        "{} did not keep the cycles of its run: compute it again",
                        study.name
                    ))
                })?;
                Some((hours, cycles))
            }
        };
        let frequency = values.worst.filter(|f| *f > 0.0 || run.is_some());
        Ok(Swung {
            size: whole(&step.von_mises).ok_or(GONE)?,
            frequency: frequency.ok_or_else(|| {
                AnalysisError::Condition(format!(
                    "{} moves most at 0 Hz, where nothing swings: begin its frequencies above 0",
                    study.name
                ))
            })?,
            run,
        })
    }

    /// Does its frequency run through a range?
    pub fn runs(&self) -> bool {
        self.run.is_some()
    }

    /// The damage of an hour of runs, up and down without a pause.
    pub fn each_hour(
        &self,
        on: Range<usize>,
        strength: &Strength,
        going: &mut dyn FnMut(f64) -> bool,
    ) -> Result<Vec<f64>, FatigueError> {
        let Some((hours, cycles)) = &self.run else {
            return Err(FatigueError::BadInput("the values of a swept sine"));
        };
        let run = SweptSine {
            size: &self.size[on.clone()],
            cycles: cycles.map(|c| &c[on.clone()]),
        };
        let each = swept_damage(&run, strength, going)?;
        Ok(each.into_iter().map(|d| d / hours).collect())
    }

    pub fn said(&self, in_random: bool) -> &'static str {
        match (self.runs(), in_random) {
            (true, _) => {
                "The frequency runs up and down through its range without a pause; the cycles near \
                 each natural frequency are counted at every place, and the damage is added after \
                 Miner."
            }
            (false, true) => {
                "Cycles of a sine in a random stress after Rice, the random part as of a narrow \
                 band. The sine stays where the part moves most, every place has its largest stress \
                 of all frequencies, and both pull the same way: on the safe side; damage added \
                 after Miner."
            }
            (false, false) => {
                "The sine stays where the part moves most, and every place has its largest stress \
                 of all frequencies: on the safe side; damage added after Miner."
            }
        }
    }
}
