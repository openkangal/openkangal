// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of the design (docs/design/adjoint.md, "From the surface to
//! the parameters"): a copy of it is made with each a little larger and a
//! little smaller. How far the surface moves then, place by place, times what
//! that does to the result is the change with the parameter. Nothing is
//! solved for it.

use super::places::Places;
use super::refuse;
use crate::analysis_source::Source;
use crate::doc::FeatureId;
use crate::engines::{BodyOf, Job};
use crate::i18n::Lang;
use crate::params::{ParamKind, ParamRef, ParamRow};
use crate::progress;
use crate::workspace::design_trial::{DesignChange, DesignTrial};
use kangal_analysis::AnalysisError;
use kangal_kernel::brep::Solid;
use kangal_kernel::parallel;
use kangal_kernel::solid_distance::SolidDistance;

/// A step moves the surface by about this part of the size of the bodies, and
/// is made smaller when it moves it by more than [`FAR`].
const STEP: f64 = 1e-3;
const FAR: f64 = 5e-3;
/// Of a length also no more than this part of itself: a thin wall stays one.
const OF_LENGTH: f64 = 0.02;
/// Less than this is the accuracy of the shape, not a movement, mm.
const STILL: f64 = 1e-6;
/// There and back differ by more than this part: the surface does not follow
/// evenly.
const UNEVEN: f64 = 0.1;
/// A held face that goes along by more than this part of the way is said.
const ALONG: f64 = 1e-3;
/// Two that differ by less than this part do equally much: they are found by
/// small steps.
const ALIKE: f64 = 1e-3;
const HELD_TOO: &str = "moves held faces too, which is not in the numbers";

/// What a parameter does.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Effect {
    pub(super) name: String,
    /// Where it is: the document and its place there.
    pub(super) document: String,
    pub(super) target: ParamRef,
    pub(super) kind: ParamKind,
    /// mm, radians or the number.
    pub(super) now: f64,
    /// The change of the result for 1 more of it.
    pub(super) of_one: f64,
    /// The farthest a place moves for 1 more of it, mm.
    pub(super) way: f64,
    pub(super) doubts: Vec<&'static str>,
}

/// What came of all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Trials {
    /// The one that does most for each mm of movement first.
    pub(super) effects: Vec<Effect>,
    /// The names of those that do not move the surface where it counts.
    pub(super) still: Vec<String>,
    /// Those of which no other design can be made, and why.
    pub(super) failed: Vec<(String, String)>,
    /// So many more were not looked at.
    pub(super) left: usize,
    /// The design itself is not at hand to be changed.
    pub(super) closed: bool,
}

/// How far the places moved, mm outward: the free ones, then the held.
struct Ways {
    free: Vec<f64>,
    held: Vec<f64>,
}

/// The farthest way there or back; one that is no number is the farthest.
fn farthest(all: &[f64]) -> f64 {
    kangal_field::largest(all.iter().map(|v| v.abs()))
}

struct Bench<'a> {
    trial: DesignTrial,
    /// Under what the bodies are shown, in the order of the study.
    shown: Vec<FeatureId>,
    places: &'a Places,
    /// The distances to the bodies as they are, which are not quite 0.
    before: Ways,
    /// The size of the bodies, mm.
    size: f64,
}

/// The distance of every place to its body, negative inside.
fn distances(solids: &[&Solid], places: &Places) -> Result<Ways, String> {
    let made = solids.iter().map(|s| SolidDistance::new(s));
    let made: Vec<SolidDistance> = made.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let free = parallel::map(places.free.len(), |i| {
        let p = &places.free[i];
        made[p.body as usize].signed_distance(p.at)
    });
    let held = parallel::map(places.held.len(), |i| {
        let (body, at) = places.held[i];
        made[body as usize].signed_distance(at)
    });
    match farthest(&free).is_finite() && farthest(&held).is_finite() {
        true => Ok(Ways { free, held }),
        false => Err("how far the surface is cannot be told".into()),
    }
}

/// The bodies `shown` stand for in `source`.
fn solids<'s>(source: &'s Source, shown: &[FeatureId]) -> Option<Vec<&'s Solid>> {
    let own = |id: &FeatureId| source.solid(Some(*id)).map(|s| &s.solid);
    shown.iter().map(own).collect()
}

impl<'a> Bench<'a> {
    /// None: the design itself is not at hand to be changed.
    fn of(
        job: &Job,
        bodies: &[BodyOf],
        places: &'a Places,
        size: f64,
    ) -> Result<Option<Bench<'a>>, AnalysisError> {
        // Steps are parts of it.
        if !(size > 0.0 && size.is_finite()) {
            return Err(refuse("the surface of the study has no size"));
        }
        let Some(trial) = progress::apart(|| DesignTrial::of(job.source)) else {
            return Ok(None);
        };
        let failed = |e: String| AnalysisError::Condition(format!("the bodies: {e}"));
        let own: Vec<&Solid> = bodies.iter().map(|b| &b.solid.solid).collect();
        Ok(Some(Bench {
            trial,
            shown: bodies.iter().map(|b| b.solid.feature).collect(),
            places,
            before: distances(&own, places).map_err(failed)?,
            size,
        }))
    }

    /// How far the surface goes when `change` is made.
    fn moved(&mut self, change: DesignChange) -> Result<Ways, String> {
        let source = progress::apart(|| self.trial.with(&[change], Lang::default()))?;
        let own = solids(&source, &self.shown);
        let own = own.ok_or_else(|| "a body is not there any more".to_owned())?;
        let after = distances(&own, self.places)?;
        let less = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a - b).collect();
        Ok(Ways {
            free: less(&self.before.free, &after.free),
            held: less(&self.before.held, &after.held),
        })
    }

    fn first_step(&self, row: &ParamRow) -> f64 {
        let even = STEP * self.size;
        match row.kind {
            ParamKind::Length if row.value != 0.0 => even.min(OF_LENGTH * row.value.abs()),
            ParamKind::Length => even,
            ParamKind::Angle => 2.0 * STEP,
            _ => STEP * row.value.abs().max(1.0),
        }
    }

    /// None: it does not move the surface where it counts.
    fn effect(&mut self, document: &str, row: &ParamRow) -> Result<Option<Effect>, String> {
        let to = |value: f64| DesignChange {
            document: document.to_owned(),
            parameter: row.target.clone(),
            value,
        };
        // Never so small that the value stays the same number.
        let mut step = self.first_step(row).max(1e-9 * row.value.abs());
        if !(step > 0.0 && step.is_finite()) {
            return Err(format!("{} has no value that could be changed", row.name));
        }
        let mut both = [1.0, -1.0].map(|s| self.moved(to(row.value + s * step)));
        let far = both.iter().flatten().map(|w| farthest(&w.free));
        let far = far.fold(0.0, kangal_field::larger);
        if far > FAR * self.size {
            step = (step * STEP * self.size / far).max(1e-9 * row.value.abs());
            both = [1.0, -1.0].map(|s| self.moved(to(row.value + s * step)));
        }
        // Outward ways for 1 more, from both sides where there are two.
        let (ways, doubt) = match both {
            [Ok(up), Ok(down)] => {
                let mean = |a: &[f64], b: &[f64]| -> Vec<f64> {
                    a.iter()
                        .zip(b)
                        .map(|(a, b)| (a - b) / (2.0 * step))
                        .collect()
                };
                let bend = up.free.iter().zip(&down.free).map(|(a, b)| a + b);
                let bend = farthest(&bend.collect::<Vec<_>>());
                let far = farthest(&up.free).max(farthest(&down.free));
                let ways = Ways {
                    free: mean(&up.free, &down.free),
                    held: mean(&up.held, &down.held),
                };
                let uneven = far > STILL && bend > UNEVEN * far + STILL;
                (ways, uneven.then_some("the surface does not follow evenly"))
            }
            [Ok(up), Err(_)] => (one_side(up, step), Some("tried larger only")),
            [Err(_), Ok(down)] => (one_side(down, -step), Some("tried smaller only")),
            [Err(why), Err(_)] => return Err(why),
        };
        let way = farthest(&ways.free);
        if !way.is_finite() {
            return Err(format!("the surface is lost when {} changes", row.name));
        }
        if way * step < STILL {
            return Ok(None);
        }
        let mut doubts: Vec<&'static str> = doubt.into_iter().collect();
        if farthest(&ways.held) > ALONG * way {
            doubts.push(HELD_TOO);
        }
        let all = self.places.free.iter().zip(&ways.free);
        Ok(Some(Effect {
            name: row.name.clone(),
            document: document.to_owned(),
            target: row.target.clone(),
            kind: row.kind,
            now: row.value,
            of_one: all.map(|(p, way)| p.effect * way).sum(),
            way,
            doubts,
        }))
    }
}

/// The ways for 1 more of the parameter from one step alone.
fn one_side(w: Ways, step: f64) -> Ways {
    let per = |all: Vec<f64>| all.into_iter().map(|v| v / step).collect();
    Ways {
        free: per(w.free),
        held: per(w.held),
    }
}

impl Effect {
    /// The change of the result for each mm the surface goes where the
    /// parameter moves it farthest: what lengths and angles compare by.
    pub(super) fn of_way(&self) -> f64 {
        self.of_one / self.way
    }
}

/// The change of the result for 1 more of each of `by`, a dimension of the
/// document with this id.
pub(super) fn along(
    job: &Job,
    bodies: &[BodyOf],
    places: &Places,
    by: &[(String, ParamRef)],
    size: f64,
) -> Result<Vec<f64>, AnalysisError> {
    let closed = || refuse("the design is not at hand to be changed");
    let mut bench = Bench::of(job, bodies, places, size)?.ok_or_else(closed)?;
    let rows = job.source.free_params();
    let mut out = Vec::with_capacity(by.len());
    for (document, parameter) in by {
        if job.source.designs.iter().all(|d| d.meta.id != *document) && !document.is_empty() {
            // Of another design: it does nothing here.
            out.push(0.0);
            continue;
        }
        let mut own = rows.iter();
        let own = own.find(|(d, r)| d.meta.id == *document && r.target == *parameter);
        let own = own.filter(|(_, r)| r.kind != ParamKind::Integer);
        let (_, row) = own.ok_or_else(|| {
            refuse(
                "a dimension cannot be followed: it is a whole number, a formula gives it, or it \
                 belongs to the analysis itself",
            )
        })?;
        let done = bench.effect(document, row);
        if progress::cancelled() {
            return Err(AnalysisError::Stopped);
        }
        let done = done.map_err(|why| refuse(format!("{}: {why}", row.name)))?;
        let held = done.as_ref().is_some_and(|e| e.doubts.contains(&HELD_TOO));
        if held {
            return Err(refuse(format!("{} {HELD_TOO}", row.name)));
        }
        out.push(done.map_or(0.0, |e| e.of_one));
    }
    Ok(out)
}

/// Looks at `most` parameters of the design of `job`.
pub(super) fn look(
    job: &Job,
    bodies: &[BodyOf],
    places: &Places,
    most: usize,
    size: f64,
) -> Result<Trials, AnalysisError> {
    let mut out = Trials::default();
    if most == 0 {
        return Ok(out);
    }
    let Some(mut bench) = Bench::of(job, bodies, places, size)? else {
        out.closed = true;
        return Ok(out);
    };
    let several = job.source.designs.len() > 1;
    // A whole number has no small step.
    let rows = job.source.free_params().into_iter();
    let rows: Vec<_> = rows.filter(|r| r.1.kind != ParamKind::Integer).collect();
    out.left = rows.len().saturating_sub(most);
    let count = rows.len().min(most);
    for (n, (document, row)) in rows.into_iter().take(most).enumerate() {
        if !job.telling.part(n as f64 / count as f64, 1) {
            return Err(AnalysisError::Stopped);
        }
        let mut row = row;
        if several {
            row.name = format!("{}: {}", document.state.name, row.name);
        }
        let done = bench.effect(&document.meta.id, &row);
        // After a stop a design that was not finished means nothing.
        if progress::cancelled() {
            return Err(AnalysisError::Stopped);
        }
        match done {
            Ok(Some(effect)) => out.effects.push(effect),
            Ok(None) => out.still.push(row.name),
            Err(why) => out.failed.push((row.name, why)),
        }
    }
    by_strength(&mut out.effects);
    Ok(out)
}

/// The one that does most first. Of those that do equally much one that is 0
/// comes last: nobody can make it smaller, and few think of it.
fn by_strength(effects: &mut [Effect]) {
    let strength = |e: &Effect| e.of_way().abs();
    effects.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let mut left = effects;
    while let Some(first) = left.first() {
        let least = (1.0 - ALIKE) * strength(first);
        let alike = left.iter().take_while(|e| strength(e) >= least).count();
        // What is no number is like nothing.
        let (group, others) = std::mem::take(&mut left).split_at_mut(alike.max(1));
        group.sort_by_key(|e| e.now == 0.0);
        left = others;
    }
}

#[cfg(test)]
pub(super) fn effect_for_tests(kind: ParamKind, of_one: f64) -> Effect {
    Effect {
        name: "Length.1".into(),
        document: String::new(),
        target: ParamRef::feature(FeatureId(1), "length"),
        kind,
        now: 20.0,
        of_one,
        way: 1.0,
        doubts: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(name: &str, now: f64, of_one: f64) -> Effect {
        Effect {
            name: name.into(),
            now,
            ..effect_for_tests(ParamKind::Length, of_one)
        }
    }

    #[test]
    fn a_way_that_is_no_number_is_not_stepped_over() {
        assert_eq!(farthest(&[1.0, -3.0, 2.0]), 3.0);
        assert!(farthest(&[1.0, f64::NAN, 2.0]).is_nan());
        assert_eq!(farthest(&[]), 0.0);
    }

    /// The top and the bottom limit of a pad lengthen it alike; only the
    /// first is not 0.
    #[test]
    fn of_equals_the_one_that_is_not_0_comes_first() {
        let mut all = [
            effect("Width", 20.0, 0.5),
            effect("Second limit", 0.0, -2.000_000_1),
            effect("Offset", 0.0, 0.5),
            effect("Length", 60.0, -2.0),
            effect("Lost", 1.0, f64::NAN),
            effect("Strongest", 0.0, 3.0),
        ];
        by_strength(&mut all);
        let names = all.each_ref().map(|e| e.name.as_str());
        let want = [
            "Lost",
            "Strongest",
            "Length",
            "Second limit",
            "Width",
            "Offset",
        ];
        assert_eq!(names, want);
    }
}
