// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a stored selection to the entities the model has now, and what is
//! said when some of them are gone.
//! Design note: docs/design/analysis-conditions.md.

use super::entity::add_new;
use super::{EntityKind, EntityRef, NamedSelection, OnLoss, Rule, RuleProblem, Test};
use std::fmt;

/// What the host answers about its geometry.
pub trait SelectionHost {
    /// What a stored reference is now: nothing when it is lost, one entity, or
    /// several when the entity was split.
    fn follow(&self, entity: &EntityRef) -> Vec<EntityRef>;

    /// The entities of a kind that pass one test. The seeds in the test exist.
    /// The text of an error is shown to the user.
    fn find(&self, kind: EntityKind, test: &Test) -> Result<Vec<EntityRef>, String>;
}

/// What is wrong or doubtful with a selection.
#[derive(Clone, Debug, PartialEq)]
pub enum SelectionProblem {
    /// Members that no longer exist. `kept` says that the selection goes on
    /// with the others.
    Lost { labels: Vec<String>, kept: bool },
    /// A rule starts from an entity that no longer exists.
    SeedLost { labels: Vec<String> },
    /// The rule cannot be asked.
    Rule(RuleProblem),
    /// The host could not answer the rule.
    RuleFailed(String),
    /// A stored member is not of the selection's kind.
    WrongKind { label: String, kind: EntityKind },
    /// The number of members is not the one the user confirmed.
    CountChanged { expected: usize, found: usize },
    /// Nothing is left, or nothing was ever chosen.
    Empty,
}

impl SelectionProblem {
    /// Whether the selection cannot be used.
    pub fn blocks(&self) -> bool {
        !matches!(
            self,
            SelectionProblem::Lost { kept: true, .. } | SelectionProblem::CountChanged { .. }
        )
    }
}

impl fmt::Display for SelectionProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectionProblem::Lost {
                labels,
                kept: false,
            } => write!(f, "no longer in the model: {}", labels.join(", ")),
            SelectionProblem::Lost { labels, kept: true } => {
                write!(
                    f,
                    "no longer in the model and left out: {}",
                    labels.join(", ")
                )
            }
            SelectionProblem::SeedLost { labels } => {
                write!(
                    f,
                    "the rule starts from geometry no longer in the model: {}",
                    labels.join(", ")
                )
            }
            SelectionProblem::Rule(p) => p.fmt(f),
            SelectionProblem::RuleFailed(why) => write!(f, "the rule could not be answered: {why}"),
            SelectionProblem::WrongKind { label, kind } => {
                write!(f, "{label} is not of the kind {}", kind.word())
            }
            SelectionProblem::CountChanged { expected, found } => {
                write!(f, "{found} members instead of the {expected} confirmed")
            }
            SelectionProblem::Empty => write!(f, "nothing is selected"),
        }
    }
}

/// References followed to the model as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    /// The entities that exist, each once, in the order they were picked.
    pub found: Vec<EntityRef>,
    /// The references that lead nowhere.
    pub lost: Vec<EntityRef>,
}

/// Follows a list of references.
pub fn follow_all(refs: &[EntityRef], host: &dyn SelectionHost) -> Followed {
    let mut out = Followed::default();
    for e in refs {
        let now = host.follow(e);
        if now.is_empty() {
            out.lost.push(e.clone());
        }
        add_new(&mut out.found, now);
    }
    out
}

/// The members of a selection now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolved {
    pub members: Vec<EntityRef>,
    /// Picked members that no longer exist, whatever the policy.
    pub lost: Vec<EntityRef>,
    pub problems: Vec<SelectionProblem>,
}

impl Resolved {
    /// Whether the members can be used.
    pub fn usable(&self) -> bool {
        !self.problems.iter().any(SelectionProblem::blocks)
    }
}

impl NamedSelection {
    /// Members = (picked, and found by a rule) without the excluded ones.
    pub fn resolve(&self, host: &dyn SelectionHost) -> Resolved {
        let mut out = Resolved::default();
        for e in self.picked.iter().filter(|e| e.kind != self.kind) {
            let label = e.shown().to_string();
            out.problems.push(SelectionProblem::WrongKind {
                label,
                kind: self.kind,
            });
        }
        let followed = follow_all(&self.picked, host);
        out.members = followed.found;
        out.lost = followed.lost;
        if !out.lost.is_empty() {
            let kept = self.on_loss == OnLoss::KeepRest;
            out.problems.push(SelectionProblem::Lost {
                labels: labels(&out.lost),
                kept,
            });
        }
        for rule in &self.rules {
            match find(rule, self.kind, host) {
                Ok(found) => add_new(&mut out.members, found),
                Err(p) => out.problems.push(p),
            }
        }
        // An excluded entity that is gone needs no word: it is not there.
        let excluded = follow_all(&self.excluded, host).found;
        remove_all(&mut out.members, &excluded);
        if let Some(expected) = self.expected {
            if expected != out.members.len() {
                out.problems.push(SelectionProblem::CountChanged {
                    expected,
                    found: out.members.len(),
                });
            }
        }
        if out.members.is_empty() && out.usable() {
            out.problems.push(SelectionProblem::Empty);
        }
        out
    }
}

fn labels(refs: &[EntityRef]) -> Vec<String> {
    refs.iter().map(|e| e.shown().to_string()).collect()
}

fn remove_all(list: &mut Vec<EntityRef>, gone: &[EntityRef]) {
    let gone: std::collections::HashSet<_> = gone.iter().map(EntityRef::key).collect();
    list.retain(|e| !gone.contains(&e.key()));
}

/// Answers a rule: the tests by the host, the combinations here.
pub fn find(
    rule: &Rule,
    kind: EntityKind,
    host: &dyn SelectionHost,
) -> Result<Vec<EntityRef>, SelectionProblem> {
    if let Some(p) = rule.problem(kind) {
        return Err(SelectionProblem::Rule(p));
    }
    match rule {
        Rule::Test(test) => {
            let seeds = follow_all(test.seeds(), host);
            if !seeds.lost.is_empty() {
                return Err(SelectionProblem::SeedLost {
                    labels: labels(&seeds.lost),
                });
            }
            let mut found = Vec::new();
            let answer = host
                .find(kind, &test.with_seeds(seeds.found))
                .map_err(SelectionProblem::RuleFailed)?;
            add_new(&mut found, answer.into_iter().filter(|e| e.kind == kind));
            Ok(found)
        }
        Rule::AllOf(parts) => {
            let mut parts = parts.iter();
            let mut found = match parts.next() {
                Some(first) => find(first, kind, host)?,
                None => return Ok(Vec::new()),
            };
            for part in parts {
                let next = find(part, kind, host)?;
                let keep: std::collections::HashSet<_> = next.iter().map(EntityRef::key).collect();
                found.retain(|e| keep.contains(&e.key()));
            }
            Ok(found)
        }
        Rule::AnyOf(parts) => {
            let mut found = Vec::new();
            for part in parts {
                add_new(&mut found, find(part, kind, host)?);
            }
            Ok(found)
        }
        Rule::Except(from, without) => {
            let mut found = find(from, kind, host)?;
            remove_all(&mut found, &find(without, kind, host)?);
            Ok(found)
        }
    }
}
