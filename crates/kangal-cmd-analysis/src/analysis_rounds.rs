// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies that answer each other (docs/design/study-loops.md): all of a ring
//! are computed round by round, what comes back with the values the rounds
//! before lead to (`kangal_loop::Agreement`), until none of it moves any more.
//! Without agreement none of them has a result.

use super::{Run, Why};
use crate::analysis::{Analysis, Back, BackWay, Input, ItemId, Solution, Study};
use crate::analysis_fields::Fields;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::stamp;
use crate::apart;
use crate::commands::study_feeds::ROOM;
use crate::engines::Fed;
use kangal_loop::{Agreement, Verdict, Way, Wire};
use std::sync::Arc;

/// Warmer than the surroundings by less than this, K, counts as this much.
const LEAST: f64 = 1.0;
/// No temperature is lower, K.
const LOWEST: f64 = 1.0;

/// Is `study` computed without others that answer it?
pub(super) fn study_is_alone(a: &Analysis, study: &Study) -> bool {
    a.ring_of(study.id).len() < 2
}

/// `study` with those that answer it, givers first.
pub(crate) fn ring_with<'a>(a: &'a Analysis, study: &Study) -> Vec<&'a Study> {
    let ring = a.ring_of(study.id).into_iter();
    ring.filter_map(|id| a.study(id)).collect()
}

/// `ids` with all that answer one of them.
pub(super) fn whole_rings(a: &Analysis, ids: &[ItemId]) -> Vec<ItemId> {
    let mut out = ids.to_vec();
    for other in ids.iter().flat_map(|id| a.ring_of(*id)) {
        if !out.contains(&other) {
            out.push(other);
        }
    }
    out
}

fn way(back: &Back) -> Way {
    match back.way {
        BackWay::Found => Way::Found,
        BackWay::AsItIs => Way::AsItIs,
        BackWay::Part => Way::Part(back.part),
        BackWay::OneNumber => Way::Aitken(back.part),
        BackWay::Rounds => Way::Rounds(back.part),
    }
}

/// The temperatures a study of heat ended with, K.
fn last_of(fields: &Fields) -> Option<&Vec<f64>> {
    fields.steps.last().map(|s| &s.temperature)
}

/// `fields` as they would be with these temperatures.
fn with_temperatures(fields: &Fields, kelvin: &[f64]) -> Fields {
    let mut out = fields.clone();
    if let Some(step) = out.steps.last_mut() {
        step.temperature = kelvin.to_vec();
    }
    out
}

/// One result that comes back.
struct Led<'a> {
    into: &'a Study,
    from: &'a Study,
    back: &'a Back,
}

impl Led<'_> {
    /// How far it still moves, in words.
    fn said(&self, moved: f64, rate: Option<f64>) -> String {
        let mut text = format!(
            "the temperatures of {} in {} moved by {:.2} % in the last round, with {:.2} % allowed",
            self.from.name,
            self.into.name,
            100.0 * moved,
            100.0 * self.back.limit
        );
        if let Some(rate) = rate.filter(|r| r.is_finite()) {
            text += &format!("; each round left {rate:.2} of what the one before still had to go");
        }
        text
    }
}

impl<'a> Run<'a> {
    pub(super) fn ring(&self, study: &Study) -> Vec<&'a Study> {
        ring_with(self.a, study)
    }

    /// The studies whose values of the last run the first round of `ring`
    /// begins with; none when nothing answers.
    pub(super) fn goes_on_from(&self, ring: &[&Study]) -> Vec<ItemId> {
        if ring.len() < 2 {
            return Vec::new();
        }
        // Without those of all it begins anew.
        let back: Vec<&Back> = ring.iter().flat_map(|s| &s.back).collect();
        if back.iter().any(|b| !b.goes_on) {
            return Vec::new();
        }
        let mut out: Vec<ItemId> = back.iter().map(|b| b.from).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// What study `id` gave when it was computed last, whatever changed since.
    pub(super) fn last_of(&self, id: ItemId) -> Option<(&'a Solution, Arc<Fields>)> {
        let solution = self.a.study(id)?.solution.as_ref()?;
        let fields = self.sources.fields(id, &solution.stamp)?;
        Some((solution, fields))
    }

    /// What comes back into `study` by `input` in this round; nothing in one
    /// that has no values yet.
    pub(super) fn fed_back<'s>(
        &'s self,
        study: &Study,
        input: &'s Input,
    ) -> Option<Option<Fed<'s>>> {
        // Not answered at all: as any other result.
        if study_is_alone(self.a, study) {
            return Some(self.fed(input));
        }
        let own = |b: &&(ItemId, ItemId, Arc<Fields>)| (b.0, b.1) == (study.id, input.from);
        let fields = self.back.iter().find(own)?.2.clone();
        let done = self.done.iter().find(|d| d.study == input.from);
        let solution = match done {
            Some(done) => &done.solution,
            None => self.a.study(input.from)?.solution.as_ref()?,
        };
        Some(Some(Fed {
            input,
            solution,
            fields,
        }))
    }

    /// Every study of the ring of `study` failed because of `why`.
    pub(super) fn fail(&mut self, study: &Study, why: apart::Failed) {
        let now = stamp(self.a, study, self.source);
        self.fail_from(study, now, why);
    }

    /// The same; `study` had the stamp `was` when it began.
    pub(super) fn fail_from(&mut self, study: &Study, was: String, why: apart::Failed) {
        for s in self.ring(study) {
            let of = match s.id == study.id {
                true => was.clone(),
                false => stamp(self.a, s, self.source),
            };
            let why = apart::Failed {
                text: why.text.clone(),
                is_limit: why.is_limit,
            };
            self.failed.push((s, of, Why::Apart(why)));
        }
    }

    /// Computes all that answer each other with `study` here; false when the
    /// user stopped it.
    pub(super) fn compute_ring(&mut self, study: &'a Study) -> bool {
        let ring = self.ring(study);
        let led: Vec<Led<'a>> = ring
            .iter()
            .flat_map(|into| {
                let into: &'a Study = into;
                into.back.iter().map(move |back| (into, back))
            })
            .filter_map(|(into, back)| {
                let from = self.a.study(back.from)?;
                Some(Led { into, from, back })
            })
            .collect();
        let begin = self.before;
        let goes_on = led.iter().all(|l| l.back.goes_on);
        let mut said = self.rounds(&ring, &led, begin, goes_on);
        if goes_on && said.is_err() {
            // The last run may have had another mesh, or led astray.
            self.done.retain(|d| ring.iter().all(|s| s.id != d.study));
            self.failed.retain(|f| ring.iter().all(|s| s.id != f.0.id));
            self.back.clear();
            said = self.rounds(&ring, &led, begin, false);
        }
        self.round.clear();
        self.back.clear();
        let words = match said {
            Ok(Some(words)) => words,
            Ok(None) => return false,
            Err((why, is_limit)) => {
                // One that failed told why itself; the others wait for it.
                self.done.retain(|d| ring.iter().all(|s| s.id != d.study));
                for s in ring {
                    if self.failed.iter().any(|f| f.0.id == s.id) {
                        continue;
                    }
                    let now = stamp(self.a, s, self.source);
                    let text = why.clone();
                    let why = Why::Apart(apart::Failed { text, is_limit });
                    self.failed.push((s, now, why));
                }
                return true;
            }
        };
        for d in &mut self.done {
            if ring.iter().any(|s| s.id == d.study) {
                d.solution.notes.extend(words.iter().cloned());
            }
        }
        true
    }

    /// The rounds, the first one with the values of the last run when it
    /// `goes_on`: what to say of them, nothing when the user stopped them,
    /// or why there is no result and whether only a limit of memory or time was
    /// in the way.
    fn rounds(
        &mut self,
        ring: &[&'a Study],
        led: &[Led<'a>],
        begin: usize,
        goes_on: bool,
    ) -> Result<Option<Vec<String>>, (String, bool)> {
        let (Some(first), Some(most)) = (led.first(), led.iter().map(|l| l.back.most).max()) else {
            return Err(("nothing comes back in these studies".into(), false));
        };
        let around = self.a.temperature.unwrap_or(ROOM) + ZERO_CELSIUS;
        let wires = led.iter().map(|l| Wire {
            limit: l.back.limit,
            zero: around,
            least: LEAST,
            lowest: LOWEST,
        });
        let wires: Vec<Wire> = wires.collect();
        let mut agreement: Option<Agreement> = None;
        // The first round may begin with the values of the last run.
        let before = led.iter().map(|l| {
            let own = self.last_of(l.from.id).filter(|_| goes_on)?;
            last_of(&own.1).cloned().map(|kelvin| (own.1, kelvin))
        });
        if let Some(before) = before.collect::<Option<Vec<_>>>() {
            let pairs = led.iter().zip(&before);
            self.back = pairs
                .map(|(l, b)| (l.into.id, l.from.id, b.0.clone()))
                .collect();
            let values = before.into_iter().map(|b| b.1).collect();
            agreement = Some(Agreement::new(wires.clone(), way(first.back), values));
        }
        for round in 1..=most {
            self.before = begin;
            for &s in ring {
                self.round = format!(", round {round}{}", self.still(agreement.as_ref()));
                if !self.compute_once(s) {
                    return Ok(None);
                }
                if let Some(at) = self.failed.iter().position(|f| f.0.id == s.id) {
                    let is_limit = self.failed[at].2.is_limit();
                    let text = format!("{}, which answers it, failed in round {round}", s.name);
                    return Err((text, is_limit));
                }
            }
            let given = led.iter().map(|l| {
                let done = self.done.iter().find(|d| d.study == l.from.id)?;
                Some((done.fields.clone(), last_of(&done.fields)?.clone()))
            });
            let Some(given) = given.collect::<Option<Vec<_>>>() else {
                return Err((
                    "a study that answers another gave no temperatures".into(),
                    false,
                ));
            };
            let values: Vec<Vec<f64>> = given.iter().map(|g| g.1.clone()).collect();
            let next = match &mut agreement {
                // Nothing came back yet: this is what does next.
                None => {
                    let new = Agreement::new(wires.clone(), way(first.back), values);
                    agreement.insert(new).values().to_vec()
                }
                Some(own) => match own.round(values) {
                    Verdict::Met => return Ok(Some(agreed(led, own, round))),
                    Verdict::Again => own.values().to_vec(),
                    Verdict::Away(wire) => {
                        let l = led.get(wire).unwrap_or(first);
                        let rate = own.rates().get(wire).copied().flatten();
                        return Err((away(l, rate, round), false));
                    }
                    Verdict::Circles => {
                        let text = format!(
                            "{} and {} do not agree: after {round} rounds the same temperatures \
                             come again and again. Take a smaller part of the change, or let the \
                             next values be found from all rounds",
                            first.into.name, first.from.name
                        );
                        return Err((text, false));
                    }
                },
            };
            let handed = led.iter().zip(&given).zip(&next);
            self.back = handed
                .map(|((l, (fields, _)), kelvin)| {
                    let fields = Arc::new(with_temperatures(fields, kelvin));
                    (l.into.id, l.from.id, fields)
                })
                .collect();
        }
        let mut text = format!(
            "{} and {} did not agree within {most} rounds",
            first.into.name, first.from.name
        );
        if let Some(own) = &agreement {
            for (l, (m, r)) in led.iter().zip(own.moved().iter().zip(own.rates())) {
                if m.is_finite() {
                    text += &format!(": {}", l.said(*m, *r));
                }
            }
        }
        Err((text, false))
    }

    /// How far the last round still moved things, for the progress.
    fn still(&self, agreement: Option<&Agreement>) -> String {
        let moved = agreement.map_or(&[][..], |a| a.moved());
        let most = moved.iter().copied().fold(0.0, f64::max);
        match most > 0.0 && most.is_finite() {
            true => format!(", still moving by {:.2} %", 100.0 * most),
            false => String::new(),
        }
    }
}

fn agreed(led: &[Led], own: &Agreement, round: u32) -> Vec<String> {
    let mut out = Vec::new();
    for (l, (m, r)) in led.iter().zip(own.moved().iter().zip(own.rates())) {
        out.push(format!(
            "{} and {} were computed {round} times until they agreed: {}",
            l.into.name,
            l.from.name,
            l.said(*m, *r)
        ));
    }
    out
}

fn away(l: &Led, rate: Option<f64>, round: u32) -> String {
    let mut text = format!(
        "{} and {} run away from each other: after {round} rounds the temperatures only change more \
         and more",
        l.into.name, l.from.name
    );
    if let Some(rate) = rate.filter(|r| r.is_finite()) {
        text += &format!(", {rate:.2} times as much in each round");
    }
    text + ". There may be no state in which both can stay, or the next values have to be found \
            from all rounds"
}
