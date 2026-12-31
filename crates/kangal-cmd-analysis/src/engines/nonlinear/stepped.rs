// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of steps of a nonlinear case as stages of the engine, and going
//! on from the state an earlier run ended in (docs/design/nonlinear-case.md,
//! "Steps" and "Going on").

use crate::analysis::{asks_for_motion, ItemId, LoadStep, NonlinearValues, StepCell, Study};
use crate::analysis_fields::{Fields, GoingOn, Step};
use crate::point_holds;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{HistoryPoint, Paused, Present, Stage};
use kangal_analysis::AnalysisError;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A larger state is not kept: 1 GB.
const MOST_BYTES: usize = 1 << 30;
/// Less than this of a step is rounding.
const NONE_OF_IT: f64 = 1e-9;

/// The stages, and how many steps are done at the end of each.
#[derive(Default)]
pub(super) struct Stepped {
    pub stages: Vec<Stage>,
    pub ends: Vec<f64>,
    /// What is there in them; none: everything in all of them.
    pub present: Vec<Present>,
}

impl Stepped {
    /// What is there in stage `i`; `None`: everything.
    fn there(&self, i: usize) -> Option<&Present> {
        let own = self.present.get(self.stages[i].there)?;
        let lists = [&own.bodies, &own.joints, &own.restraints];
        let whole = lists.into_iter().flatten().all(|there| *there);
        let own_cold = own.free_at.iter().any(Option::is_some);
        (!whole || own_cold).then_some(own)
    }
}

/// The items of the document the structure is made of, in its order.
pub(super) struct Made<'a> {
    /// By bolt: its connection and the tension it is tightened to.
    pub bolts: Vec<(ItemId, Option<f64>)>,
    pub bodies: &'a [ItemId],
    /// By joint; those of supports from a point stand behind them.
    pub connections: &'a [ItemId],
    /// The strain a body takes when it is so warm, °C.
    pub warm: &'a dyn Fn(usize, f64) -> Result<f64, String>,
}

/// What is there from step to step.
struct Coming<'a> {
    made: &'a Made<'a>,
    /// Those that hold their faces themselves, as the engine has them.
    restraints: Vec<ItemId>,
    /// How many hold from a point: joints that stay.
    at_points: usize,
    there: BTreeMap<ItemId, bool>,
}

impl<'a> Coming<'a> {
    /// Before the first step: what comes in its first change is not there.
    fn new(study: &Study, made: &'a Made<'a>) -> Result<Coming<'a>, AnalysisError> {
        let mut there = BTreeMap::new();
        for change in study.steps_taken().iter().flat_map(|s| &s.changes) {
            there.entry(change.item).or_insert(!change.there);
        }
        let from_point =
            (study.restraints.iter()).find(|r| r.what.is_of_point() && there.contains_key(&r.id));
        if let Some(r) = from_point {
            return refuse(format!(
                "{} holds from a point and cannot come or go in a step: hold the faces themselves",
                r.name
            ));
        }
        let restraints: Vec<ItemId> = point_holds::on_faces(study).map(|r| r.id).collect();
        let known = |id: &ItemId| {
            made.bodies.contains(id) || made.connections.contains(id) || restraints.contains(id)
        };
        if !there.keys().all(known) {
            return refuse(
                "a step names a body, connection or restraint that takes no part: take it out of \
                 the step or switch it on"
                    .into(),
            );
        }
        Ok(Coming {
            made,
            at_points: study.restraints.len() - restraints.len(),
            restraints,
            there,
        })
    }

    /// Takes the changes of a step over; `false`: there are none.
    fn follow(&mut self, step: &LoadStep) -> bool {
        let mut any = false;
        for c in &step.changes {
            any |= self.there.insert(c.item, c.there) != Some(c.there);
        }
        any
    }

    fn present(&self, step: Option<&LoadStep>) -> Result<Present, AnalysisError> {
        let of = |list: &[ItemId]| -> Vec<bool> {
            let is = |id: &ItemId| self.there.get(id).copied().unwrap_or(true);
            list.iter().map(is).collect()
        };
        let mut free_at = Vec::with_capacity(self.made.bodies.len());
        for (b, id) in self.made.bodies.iter().enumerate() {
            let celsius = step.and_then(|s| s.change(*id)?.free_at);
            let strain = celsius.map(|t| (self.made.warm)(b, t)).transpose();
            free_at.push(strain.map_err(AnalysisError::Condition)?);
        }
        let mut joints = of(self.made.connections);
        joints.resize(joints.len() + self.at_points, true);
        Ok(Present {
            bodies: of(self.made.bodies),
            joints,
            restraints: of(&self.restraints),
            free_at,
        })
    }
}

fn refuse<T>(why: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why))
}

/// The stages of `study` for `loads` loads, of which its own come first, on
/// what is `made` of it.
pub(super) fn stages(study: &Study, loads: usize, made: &Made) -> Result<Stepped, AnalysisError> {
    let bolts = &made.bolts;
    let steps = study.steps_taken();
    if steps.is_empty() {
        return refuse("its loads go by steps, but there are none: add them in Load Steps".into());
    }
    let named = |item: ItemId| steps.iter().any(|s| s.times(item).is_some());
    if let Some(l) = study.acting_loads().find(|l| !named(l.id)) {
        return refuse(format!(
            "{} is in no step: give it a value in one of them, or switch it off",
            l.name
        ));
    }
    let own: Vec<ItemId> = study.acting_loads().map(|l| l.id).collect();
    if loads > own.len() && !named(StepCell::GIVEN) {
        return refuse(
            "what other studies and analyses load it with is in no step: give it a value in one \
             of them"
                .into(),
        );
    }
    if asks_for_motion(study) && steps.iter().all(|s| s.moved.is_none()) {
        return refuse("its restraints ask for a displacement, but no step moves them".into());
    }
    let item = |i: usize| own.get(i).copied().unwrap_or(StepCell::GIVEN);

    let mut out = Stepped::default();
    let mut coming = Coming::new(study, made)?;
    if !coming.there.is_empty() {
        out.present.push(coming.present(None)?);
    }
    let mut factors = vec![0.0; loads];
    let mut moved = 0.0;
    // Those a step leads wait loose; the others are tightened before all.
    let mut loose: Vec<bool> = bolts.iter().map(|b| named(b.0)).collect();
    let first: Vec<Option<f64>> = (bolts.iter().zip(&loose))
        .map(|((_, preload), waits)| match waits {
            true => preload.map(|_| 0.0),
            false => *preload,
        })
        .collect();
    if loose.iter().any(|waits| !waits) && first.iter().any(Option::is_some) {
        out.stages
            .push(Stage::all("Bolts", loads, 0.0).pulling(first));
        out.ends.push(0.0);
    }
    for (number, step) in steps.iter().enumerate() {
        let to: Vec<f64> = (0..loads)
            .map(|i| step.times(item(i)).unwrap_or(factors[i]))
            .collect();
        let moved_to = step.moved.unwrap_or(moved);
        let pulls: Vec<Option<f64>> = (bolts.iter().zip(&mut loose))
            .map(|(&(id, preload), loose)| {
                let preload = preload?;
                match step.times(id) {
                    Some(times) => {
                        *loose = times == 0.0;
                        Some(times * preload)
                    }
                    None => loose.then_some(0.0),
                }
            })
            .collect();
        let changes = coming.follow(step);
        if changes {
            out.present.push(coming.present(Some(step))?);
        }
        for i in 1..=step.kept {
            let part = f64::from(i) / f64::from(step.kept);
            let mix = |a: f64, b: f64| {
                if i == step.kept {
                    b
                } else {
                    a + part * (b - a)
                }
            };
            let name = match step.kept {
                1 => step.name.clone(),
                all => format!("{} ({i} of {all})", step.name),
            };
            out.stages.push(Stage {
                loads: factors.iter().zip(&to).map(|(a, b)| mix(*a, *b)).collect(),
                moved: mix(moved, moved_to),
                hours: step.hours / f64::from(step.kept),
                pulls: pulls.clone(),
                // Of the way that is left to the tension.
                pulled: 1.0 / f64::from(step.kept - i + 1),
                pause: i == step.kept,
                there: out.present.len().saturating_sub(1),
                comes: if changes { mix(0.0, 1.0) } else { 1.0 },
                ..Stage::all(&name, loads, 0.0)
            });
            out.ends.push(number as f64 + part);
        }
        (factors, moved) = (to, moved_to);
    }
    Ok(out)
}

/// How many steps are done at `h`.
pub(super) fn done(h: &HistoryPoint, ends: &[f64]) -> f64 {
    let before = h.at.stage.checked_sub(1).map_or(0.0, |i| ends[i]);
    before + h.at.part * (ends[h.at.stage] - before)
}

/// The triangles of each kept state that belong to bodies which are not there
/// in it. `at` are the stages of the states, `skins` the triangles of the bodies.
pub(super) fn hidden(
    present: &[Present],
    stages: &[Stage],
    at: usize,
    skins: impl Iterator<Item = std::ops::Range<usize>>,
) -> Vec<u32> {
    let Some(own) = stages.get(at).and_then(|s| present.get(s.there)) else {
        return Vec::new();
    };
    let gone = skins.enumerate().filter(|(b, _)| !own.body(*b));
    gone.flat_map(|(_, own)| own.map(|t| t as u32)).collect()
}

/// What an earlier run of the same study with fewer steps left behind.
#[derive(Clone)]
pub(crate) struct Earlier<'a> {
    pub values: &'a NonlinearValues,
    pub fields: Arc<Fields>,
    pub state: Arc<GoingOn>,
}

/// The state to go on from. `None`: from the beginning. `before` are the
/// stages of the steps it has done alone: a bolt that only a later step names
/// was tightened before the first then, and would wait loose now.
pub(super) fn state(from: &Earlier, before: &Stepped, now: &Stepped) -> Option<Arc<Paused>> {
    let state = match Paused::from_bytes(&from.state.state) {
        Ok(state) => state,
        Err(why) => {
            log::warn!(target: "kangal_core::analysis", "a kept state is not used: {why}");
            return None;
        }
    };
    let done = state.stages;
    let same = before.stages.len() == done
        && now.stages.get(..done)? == before.stages
        && (0..done).all(|i| before.there(i) == now.there(i));
    (same && now.stages.len() > done).then(|| Arc::new(state))
}

/// What `state` is for the results file; `Err`: it is too large.
pub(super) fn kept(state: &Paused, ends: &[f64]) -> Result<Arc<GoingOn>, String> {
    let bytes = state.to_bytes();
    if bytes.len() > MOST_BYTES {
        return Err(
            "its state at the end is too large to be kept: more steps begin from the first one"
                .into(),
        );
    }
    let steps = ends[state.stages - 1].round() as usize;
    Ok(Arc::new(GoingOn {
        steps,
        // The run knows it (analysis_run.rs).
        stamp: String::new(),
        state: bytes,
    }))
}

/// Puts the states of the earlier run in front of those found now. The first
/// of these can be the one it went on from.
pub(super) fn behind(from: &Earlier, values: &mut NonlinearValues, steps: &mut Vec<Step>) {
    let old = from.values;
    let last = from.state.steps as f64 + NONE_OF_IT;
    let count = old.states.iter().take_while(|s| s.factor <= last).count();
    let count = count.min(from.fields.steps.len());
    let known = values.states.iter().take_while(|s| s.factor <= last);
    let known = known.count();
    let without = |s: &Step| Step {
        going_on: None,
        ..s.clone()
    };
    let all = from.fields.steps[..count].iter().map(without);
    *steps = all.chain(steps.drain(known..)).collect();
    let states = old.states[..count].iter().copied();
    values.states = states.chain(values.states.drain(known..)).collect();
    if !values.joints.is_empty() {
        let joints = old.joints.iter().take(count).cloned();
        values.joints = joints.chain(values.joints.drain(known..)).collect();
    }
    for room in &mut values.rooms {
        let before = old.rooms.iter().find(|r| r.name == room.name);
        let before = before.map_or(&[][..], |r| &r.points);
        let before = before.iter().filter(|p| p[0] <= last).copied();
        let after = room.points.iter().filter(|p| p[0] > last).copied();
        room.points = before.chain(after).collect();
    }
    // The place that moves most may be another one now.
    let nodes = |s: &Step| s.displacement.clone().into_iter().enumerate();
    let farthest = steps.iter().flat_map(nodes);
    let farthest = farthest.max_by(|a, b| a.1.length_squared().total_cmp(&b.1.length_squared()));
    let Some((node, way)) = farthest.map(|(n, d)| (n, d.normalize_or_zero())) else {
        return;
    };
    for (state, step) in values.states.iter_mut().zip(&*steps) {
        let at = step.displacement.get(node).copied();
        state.path = at.map_or(0.0, |d: DVec3| d.dot(way));
    }
}

#[cfg(test)]
#[path = "stepped_tests.rs"]
mod tests;
