// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shaft while its speed changes, is hit or stands on something that
//! shakes (docs/design/unbalance-case.md, "Over the time").

use super::{AnalysisError, Asked, NONE};
use crate::analysis::{FormCell, FormValues, Item, Line, Load, Weight, UNBALANCE};
use crate::engines::rotor::{failed, nearest, per_minute, per_second, Turning};
use crate::engines::Job;
use kangal_rotor::{Blow, Passage, Rotor, RunUp, Shaken, Stretch, Unbalance};

/// The curves have so many points.
const KEPT: usize = 400;
/// m/s² in mm/s².
const METRE: f64 = 1000.0;
/// Name of the load in files.
const BLOW: &str = "unbalance_blow";

pub(super) struct Run {
    pub(super) own: RunUp,
    /// The stations whose way it keeps, with their names.
    watched: Vec<(String, usize)>,
}

/// The speed over the time, s and rad/s; `None`: it is not followed.
fn speeds(job: &Job) -> Result<Option<Vec<[f64; 2]>>, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == UNBALANCE.id);
    let s = own.ok_or(NONE)?.settings;
    let points = match s.chosen("passes") {
        "standing" => return Ok(None),
        "even" => vec![[0.0, s.get("from")], [s.get("seconds"), s.get("to")]],
        _ => job.study.course("passes").to_vec(),
    };
    let refused = |why: &str| Err(AnalysisError::Condition(why.to_owned()));
    if points.iter().all(|p| p[1] <= 0.0) {
        return refused("the shaft never turns: give a speed above zero");
    }
    if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return refused(
            "the speed over the time has two speeds at one time: a shaft needs time to change \
             its speed",
        );
    }
    let all = points.into_iter().map(|[t, v]| [t, per_second(v.max(0.0))]);
    Ok(Some(all.collect()))
}

/// The one blow of the study with its place along the shaft.
fn blow<'j>(
    job: &'j Job,
    turning: &Turning,
) -> Result<Option<(&'j Item<Load>, f64)>, AnalysisError> {
    let all = job.study.loads.iter().zip(&turning.loads);
    let mut blows = all.filter(|(l, _)| l.what.is_form(BLOW));
    let first = blows.next().map(|(l, along)| (l, *along));
    match blows.next() {
        Some((second, _)) => Err(AnalysisError::Condition(format!(
            "{}: a study takes one blow; put another one into a study of its own",
            second.name
        ))),
        None => Ok(first),
    }
}

/// The base that is shaken, when it is.
fn shaken(job: &Job) -> Option<Shaken> {
    let s = job.study.kind.form()?.settings;
    s.is_on("base").then(|| Shaken {
        acceleration: METRE * s.get("base_pull"),
        angle: s.get("base_angle"),
        start: s.get("base_start"),
        length: s.get("base_length"),
        half_waves: s.count("base_waves") as u32,
    })
}

impl Run {
    /// Follows `rotor` with `masses` off its axis; `None`: the study asks for
    /// steady running only. `names`: of what stands at the first stations
    /// watched, the bearings and the masses.
    pub(super) fn of(
        job: &Job,
        turning: &Turning,
        rotor: &Rotor,
        masses: &[Unbalance],
        names: Vec<String>,
        stopped: fn() -> bool,
    ) -> Result<Option<Run>, AnalysisError> {
        let blow = blow(job, turning)?;
        let Some(speeds) = speeds(job)? else {
            return match blow {
                Some((l, _)) => Err(AnalysisError::Condition(format!(
                    "{} acts at one moment: choose how the speed goes over the time",
                    l.name
                ))),
                None => Ok(None),
            };
        };
        let stations = rotor.bearings.iter().map(|b| b.station);
        let stations = stations.chain(masses.iter().map(|m| m.station));
        let mut watched: Vec<(String, usize)> = names.into_iter().zip(stations).collect();
        let blow = blow.and_then(|(l, along)| {
            let Load::Form(own) = l.what else { return None };
            let station = nearest(rotor, along);
            watched.push((l.name.clone(), station));
            Some(Blow {
                station,
                force: own.settings.get("force"),
                angle: own.settings.get("angle"),
                start: own.settings.get("start"),
                length: own.settings.get("length"),
            })
        });
        let at: Vec<usize> = watched.iter().map(|w| w.1).collect();
        let passage = Passage {
            speeds: &speeds,
            unbalances: masses,
            blow,
            shaken: shaken(job),
            watched: &at,
            kept: KEPT,
        };
        let own = rotor.run_up(&passage, &|| stopped()).map_err(failed)?;
        Ok(Some(Run { own, watched }))
    }

    fn lines<'n>(
        &self,
        names: impl Iterator<Item = &'n str>,
        of: impl Fn(&Stretch, usize) -> f64,
    ) -> Vec<Line> {
        let line = |(i, name): (usize, &str)| {
            let points = self.own.stretches.iter().map(|s| [s.time, of(s, i)]);
            (name.to_owned(), points.collect())
        };
        names.enumerate().map(line).collect()
    }

    /// `out` with its numbers, table and curves; `bearings`: their names.
    pub(super) fn into_values(&self, out: FormValues, bearings: &[&str]) -> FormValues {
        let run = &self.own;
        let row = |(name, [force, speed]): (&&str, &[f64; 2])| {
            vec![
                FormCell::from((*name).to_owned()),
                FormCell::from(*force),
                FormCell::from(per_minute(*speed)),
            ]
        };
        let forces = run.forces.iter().map(|f| f[0]);
        let watched = self.watched.iter().map(|w| w.0.as_str());
        let speed = self.lines(std::iter::once(""), |s, _| per_minute(s.speed));
        out.number("run_swing", run.swing)
            .number("run_at", per_minute(run.speed))
            .number("run_time", run.time)
            .number("run_force", forces.fold(0.0, kangal_field::larger))
            .table("run", bearings.iter().zip(&run.forces).map(row).collect())
            .chart("run_swing", self.lines(watched, |s, i| s.swings[i]))
            .chart(
                "run_force",
                self.lines(bearings.iter().copied(), |s, i| s.forces[i]),
            )
            .chart("run_speed", speed)
    }

    /// `standing`: the largest swing when each speed is held, when it has
    /// an end.
    pub(super) fn said(&self, asked: &Asked, standing: Option<f64>) -> Vec<(Weight, String)> {
        let run = &self.own;
        let mut out = vec![(
            Weight::Note,
            format!(
                "While it is followed the shaft swings by {:.4} mm at most, {:.4} s after the \
                 start of the time at {:.0} 1/min; the last picture is that moment.",
                run.swing,
                run.time,
                per_minute(run.speed)
            ),
        )];
        if let Some(held) = standing {
            out.push((
                Weight::Note,
                format!("If each speed were held it would swing by {held:.4} mm at the worst one."),
            ));
        }
        let room = asked.room;
        if room > 0.0 {
            let holds = run.swing < room;
            let weight = if holds {
                Weight::Good
            } else {
                Weight::Critical
            };
            let text = format!(
                "On its way the shaft swings by {:.4} mm; it has {room:.4} mm of room.",
                run.swing
            );
            out.push((weight, text));
        }
        out
    }
}
