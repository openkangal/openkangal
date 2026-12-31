// SPDX-License-Identifier: AGPL-3.0-or-later
//! The designs computed so far, so that none is computed twice.

use crate::world::{Answers, Ask, Setting, Slopes};
use kangal_artisan::exec::is_finite;
use kangal_artisan::Value;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Design {
    settings: Vec<Setting>,
    /// The answers, or why the design cannot be made.
    made: Result<Answers, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    slopes: Vec<Along>,
}

/// How an answer changes with the dimensions `by`, or why that is not known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Along {
    ask: Ask,
    by: Vec<String>,
    found: Result<Vec<f64>, String>,
}

/// Designs with what they gave, while the documents stay as they were.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Designs {
    /// What they were computed from ([`crate::World::stamp`]).
    stamp: u64,
    all: Vec<Design>,
}

/// What is known of a design.
pub(crate) enum Known {
    /// It cannot be made.
    Not(String),
    /// It can, as far as it is known; these questions are open.
    Open(Vec<Ask>),
}

/// An answer that is no finite number is none: nothing can be computed from it,
/// and a file cannot hold it.
fn finite(found: Result<Vec<Value>, String>) -> Result<Vec<Value>, String> {
    let values = found?;
    match values.iter().find(|v| !is_finite(v)) {
        Some(v) => Err(format!("the result, {v}, is no finite number")),
        None => Ok(values),
    }
}

impl Designs {
    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Forgets all designs when they were computed from something else.
    pub(crate) fn hold(&mut self, stamp: u64) {
        if self.stamp != stamp {
            self.all.clear();
            self.stamp = stamp;
        }
    }

    /// Forgets what failed, to try it again.
    pub(crate) fn forget_failures(&mut self) {
        self.all.retain(|d| d.made.is_ok());
        for d in &mut self.all {
            d.slopes.retain(|s| s.found.is_ok());
            if let Ok(answers) = &mut d.made {
                answers.retain(|(_, found)| found.is_ok());
            }
        }
    }

    fn find(&self, settings: &[Setting]) -> Option<&Design> {
        self.all.iter().find(|d| d.settings == settings)
    }

    pub(crate) fn known(&self, settings: &[Setting], asks: &[Ask]) -> Known {
        match self.find(settings).map(|d| &d.made) {
            Some(Err(why)) => Known::Not(why.clone()),
            Some(Ok(answers)) => {
                let is_open = |a: &&Ask| !answers.iter().any(|(own, _)| own == *a);
                Known::Open(asks.iter().filter(is_open).cloned().collect())
            }
            None => Known::Open(asks.to_vec()),
        }
    }

    /// Adds what a computation of the design gave.
    pub(crate) fn add(&mut self, settings: &[Setting], made: Result<Answers, String>) {
        let checked = |all: Answers| -> Answers {
            let all = all.into_iter();
            all.map(|(ask, found)| (ask, finite(found))).collect()
        };
        let made = made.map(checked);
        let own = self.all.iter_mut().find(|d| d.settings == settings);
        match (own, made) {
            (Some(own), Ok(new)) => match &mut own.made {
                Ok(answers) => {
                    answers.retain(|(a, _)| !new.iter().any(|(b, _)| a == b));
                    answers.extend(new);
                }
                made => *made = Ok(new),
            },
            (Some(own), made) => own.made = made,
            (None, made) => self.all.push(Design {
                settings: settings.to_vec(),
                made,
                slopes: Vec::new(),
            }),
        }
    }

    /// Those of `asks` whose changes with the dimensions `by` were not asked
    /// for yet.
    pub(crate) fn unfollowed(&self, settings: &[Setting], by: &[String], asks: &[Ask]) -> Vec<Ask> {
        let known = self.find(settings).map_or(&[][..], |d| &d.slopes);
        let is_open = |a: &&Ask| !known.iter().any(|s| s.ask == **a && s.by == by);
        asks.iter().filter(is_open).cloned().collect()
    }

    /// Adds what the world said of `asks`; of one it left out nothing is known.
    pub(crate) fn add_slopes(
        &mut self,
        settings: &[Setting],
        by: &[String],
        asks: &[Ask],
        found: Slopes,
    ) {
        let Some(own) = self.all.iter_mut().find(|d| d.settings == settings) else {
            return;
        };
        for ask in asks {
            let said = found.iter().find(|(a, _)| a == ask).map(|(_, s)| s.clone());
            let said = said.unwrap_or_else(|| Err("its change cannot be followed".into()));
            let is_sound = |s: &Vec<f64>| s.len() == by.len() && s.iter().all(|v| v.is_finite());
            own.slopes.push(Along {
                ask: ask.clone(),
                by: by.to_vec(),
                found: said.and_then(|s| match is_sound(&s) {
                    true => Ok(s),
                    false => Err("its change is no finite number".into()),
                }),
            });
        }
    }

    /// How the answer to `ask` changes for 1 more of each of `by`.
    pub(crate) fn slopes(
        &self,
        settings: &[Setting],
        by: &[String],
        ask: &Ask,
    ) -> Result<Vec<f64>, String> {
        let mut known = self.find(settings).into_iter().flat_map(|d| &d.slopes);
        let own = known.find(|s| s.ask == *ask && s.by == by);
        own.map_or_else(|| Err("not computed".into()), |s| s.found.clone())
    }

    /// The answer to `ask` for a design.
    pub(crate) fn answer(&self, settings: &[Setting], ask: &Ask) -> Result<Vec<Value>, String> {
        let design = self.find(settings).ok_or("not computed")?;
        let answers = design.made.as_ref().map_err(String::clone)?;
        let own = answers.iter().find(|(a, _)| a == ask);
        own.map_or_else(|| Err("no answer".into()), |(_, found)| found.clone())
    }
}
