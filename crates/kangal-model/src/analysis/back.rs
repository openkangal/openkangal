// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies that answer each other (docs/design/study-loops.md): a result
//! that is led back into a study it was made with. The links of
//! [`Study::inputs`] stay without a circle; what leads back stands in
//! [`Study::back`] and says when the two agree.

use super::graph::Feed;
use super::{Analysis, Input, ItemId, Study, StudyKind, TEMPERATURE};
use serde::{Deserialize, Serialize};

/// How the values of the next round follow from those of the last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackWay {
    /// As they are while that is fast, else from all rounds before.
    #[default]
    Found,
    /// As they are.
    AsItIs,
    /// So large a part of the change ([`Back::part`]).
    Part,
    /// A part found from the last two rounds.
    OneNumber,
    /// From all rounds before.
    Rounds,
}

impl BackWay {
    pub const ALL: [BackWay; 5] = [
        BackWay::Found,
        BackWay::AsItIs,
        BackWay::Part,
        BackWay::OneNumber,
        BackWay::Rounds,
    ];
    /// The text key of each.
    pub const KEYS: &'static [&'static str] = &[
        "ana_back_found",
        "ana_back_as_is",
        "ana_back_part",
        "ana_back_one_number",
        "ana_back_rounds",
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|w| *w == self).unwrap_or(0)
    }

    fn is_usual(&self) -> bool {
        *self == BackWay::Found
    }
}

/// A result that comes back into the study it was made with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Back {
    /// The study it comes from, and which result.
    pub from: ItemId,
    pub what: String,
    /// They agree when it changes by less than this part of its size.
    #[serde(default = "limit", skip_serializing_if = "is_usual_limit")]
    pub limit: f64,
    /// So many rounds at most.
    #[serde(default = "most", skip_serializing_if = "is_usual_most")]
    pub most: u32,
    #[serde(default, skip_serializing_if = "BackWay::is_usual")]
    pub way: BackWay,
    /// Of [`BackWay::Part`]: how much of the change is taken; of those that
    /// find it: how much in the first round.
    #[serde(default = "part", skip_serializing_if = "is_usual_part")]
    pub part: f64,
    /// The first round has the values of the last run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goes_on: bool,
}

const LIMIT: f64 = 1e-3;
const MOST: u32 = 30;
const PART: f64 = 0.5;

fn limit() -> f64 {
    LIMIT
}

fn is_usual_limit(v: &f64) -> bool {
    *v == LIMIT
}

fn most() -> u32 {
    MOST
}

fn is_usual_most(v: &u32) -> bool {
    *v == MOST
}

fn part() -> f64 {
    PART
}

fn is_usual_part(v: &f64) -> bool {
    *v == PART
}

impl Back {
    /// The least and the most rounds that can be asked for.
    pub const ROUNDS: [u32; 2] = [2, 500];

    pub fn new(from: ItemId, what: &str) -> Back {
        Back {
            from,
            what: what.to_owned(),
            limit: LIMIT,
            most: MOST,
            way: BackWay::Found,
            part: PART,
            goes_on: false,
        }
    }

    /// The same as a result that goes in.
    pub fn input(&self) -> Input {
        Input::new(self.from, &self.what)
    }

    pub fn is_usable(&self) -> bool {
        let [least, most] = Back::ROUNDS;
        let small = self.limit > 0.0 && self.limit < 1.0;
        small && (least..=most).contains(&self.most) && self.part > 0.0 && self.part <= 1.0
    }
}

/// Can `from` lead back what `feed` takes? Values that no longer change, at
/// the nodes of a mesh that stays the same.
fn leads(feed: &Feed, from: &Study, to: &Study) -> bool {
    feed.what == TEMPERATURE
        && from.kind == StudyKind::HeatSteady
        && (feed.from)(from)
        && !feed.same_mesh
        && !to.kind.about().over_time
}

impl Analysis {
    /// The results of study `from`, which is made with study `to`, that can
    /// come back into it.
    pub fn leads_back(&self, from: ItemId, to: ItemId) -> Vec<&'static Feed> {
        let (Some(giver), Some(taker)) = (self.study(from), self.study(to)) else {
            return Vec::new();
        };
        if from == to || !self.depends(giver, to) {
            return Vec::new();
        }
        let feeds = taker.kind.about().feeds.iter();
        feeds.filter(|f| leads(f, giver, taker)).collect()
    }

    /// The studies that have to be computed together with study `id` because
    /// each needs what another one gives, itself among them, givers first. One
    /// that nothing answers is alone.
    pub fn ring_of(&self, id: ItemId) -> Vec<ItemId> {
        let given = |s: &Study| -> Vec<ItemId> {
            let back = s.back.iter().map(|b| b.from);
            s.inputs.iter().map(|i| i.from).chain(back).collect()
        };
        // All that goes into a study, back or not, and the study itself.
        let above = |id: ItemId| {
            let mut out = Vec::new();
            let mut next = vec![id];
            while let Some(id) = next.pop() {
                if !out.contains(&id) {
                    out.push(id);
                    next.extend(self.study(id).map(given).unwrap_or_default());
                }
            }
            out
        };
        if self.studies.iter().all(|s| s.back.is_empty()) {
            return vec![id];
        }
        let own = above(id);
        let ring: Vec<ItemId> = (own.into_iter())
            .filter(|other| *other == id || above(*other).contains(&id))
            .collect();
        // One goes before another when fewer of them go into it.
        let before = |id: &ItemId| {
            let study = self.study(*id);
            let into = ring.iter().filter(|o| {
                let goes = study.is_some_and(|s| self.depends(s, **o));
                **o != *id && goes
            });
            (into.count(), *id)
        };
        let mut placed: Vec<_> = ring.iter().map(|id| (before(id), *id)).collect();
        placed.sort_unstable();
        placed.into_iter().map(|p| p.1).collect()
    }

    /// This one with nothing led back, and without results: what a study is
    /// computed from, where the others would ask for each other for ever.
    pub fn without_back(&self) -> Analysis {
        let mut out = self.clone();
        for s in &mut out.studies {
            s.back.clear();
            s.solution = None;
            s.runs.clear();
            s.kept.clear();
        }
        out
    }

    /// `back` leads into study `to` from now on, in the place of what gave the
    /// same before.
    pub fn answer(&mut self, to: ItemId, back: Back) -> Result<(), &'static str> {
        let fits = self.leads_back(back.from, to);
        if !fits.iter().any(|f| f.what == back.what) {
            return Err("err_ana_back_nothing");
        }
        if !back.is_usable() {
            return Err("err_ana_back_values");
        }
        // Two loops, one in the other, would do the same work twice.
        if let Some(giver) = self.study_mut(back.from) {
            giver.inputs.iter_mut().for_each(|i| i.both_ways = false);
        }
        let study = self.study_mut(to).ok_or("err_ana_input_unknown")?;
        study.inputs.retain(|i| i.what != back.what);
        study.back.retain(|b| b.what != back.what);
        study.back.push(back);
        self.drop_unused();
        Ok(())
    }

    /// Takes out what no longer leads back: its study is gone, or is not made
    /// with the other one any more.
    pub(super) fn drop_lost_back(&mut self) {
        for at in 0..self.studies.len() {
            if self.studies[at].back.is_empty() {
                continue;
            }
            let own = self.studies[at].clone();
            let mut back = own.back.clone();
            back.retain(|b| self.back_holds(&own, b));
            self.studies[at].back = back;
        }
    }

    fn back_holds(&self, to: &Study, back: &Back) -> bool {
        let feeds = self.leads_back(back.from, to.id);
        let twice = self
            .study(back.from)
            .is_some_and(|s| s.inputs.iter().any(|i| i.both_ways));
        feeds.iter().any(|f| f.what == back.what) && to.input(&back.what).is_none() && !twice
    }

    /// Does all that leads back hold? Else the i18n key and what it is about.
    pub(super) fn check_back(&self) -> Result<(), (&'static str, String)> {
        for s in &self.studies {
            let once = |b: &Back| s.back.iter().filter(|o| o.what == b.what).count() == 1;
            let good = |b: &Back| b.is_usable() && once(b) && self.back_holds(s, b);
            if let Some(b) = s.back.iter().find(|b| !good(b)) {
                let from = self.study(b.from).map_or("", |f| f.name.as_str());
                let detail = format!("{} ({from}, {})", s.name, b.what);
                return Err(("err_ana_back_kind", detail));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "back_tests.rs"]
mod tests;
