// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the static cases come and go: one repeat of the loading as steps,
//! each with a factor for every case.

use crate::error::FatigueError;
use crate::events::{Event, Meeting};
use crate::rainflow::turning_points;

/// Cycles of one size in a load spectrum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    /// The two factors of the static case it goes between.
    pub max: f64,
    pub min: f64,
    /// How often in one repeat of the spectrum.
    pub cycles: f64,
}

/// One repeat of the loading. The first five act on a single static case.
#[derive(Clone, Debug, PartialEq)]
pub enum Loading {
    /// From the static case to its opposite and back.
    Reversed,
    /// From nothing to the static case and back.
    ZeroToMax,
    /// Between the static case and this many times of it (lowest over
    /// highest load, below 1): -1 is [`Loading::Reversed`], 0 is
    /// [`Loading::ZeroToMax`].
    Ratio(f64),
    /// Factors of the static case one after the other, counted by rainflow.
    History(Vec<f64>),
    /// A load spectrum. The step from one block to the next is not counted.
    Blocks(Vec<Block>),
    /// Any number of static cases: each step has a factor for each of them.
    /// Two steps are a cycle between two load states.
    Combined(Vec<Vec<f64>>),
    /// Histories of any number of static cases that come so often each.
    Events(Vec<Event>, Meeting),
}

/// Steps that follow each other, and how often they are run in one repeat.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub steps: Vec<Vec<f64>>,
    pub times: f64,
}

impl Loading {
    /// A cycle between two static cases: first one, then the other.
    pub fn between_two() -> Loading {
        Loading::Combined(vec![vec![1.0, 0.0], vec![0.0, 1.0]])
    }

    /// Do its groups meet as badly as they can?
    pub(crate) fn meets(&self) -> bool {
        matches!(self, Loading::Events(all, Meeting::Worst) if all.len() > 1)
    }

    /// The loading as groups of steps for `cases` static cases.
    pub(crate) fn groups(&self, cases: usize) -> Result<Vec<Group>, FatigueError> {
        let single = |factors: &[f64], times: f64| Group {
            steps: factors.iter().map(|&f| vec![f]).collect(),
            times,
        };
        let groups = match self {
            Loading::Reversed => vec![single(&[1.0, -1.0], 1.0)],
            Loading::ZeroToMax => vec![single(&[1.0, 0.0], 1.0)],
            Loading::Ratio(r) => {
                if !(r.is_finite() && *r < 1.0) {
                    return Err(FatigueError::BadInput("a load ratio below 1"));
                }
                vec![single(&[1.0, *r], 1.0)]
            }
            Loading::History(factors) => {
                let turns = turning_points(factors);
                let factors: Vec<f64> = turns.into_iter().map(|i| factors[i]).collect();
                vec![single(&factors, 1.0)]
            }
            Loading::Blocks(blocks) => blocks
                .iter()
                .map(|b| single(&[b.max, b.min], b.cycles))
                .collect(),
            Loading::Combined(steps) => vec![Group {
                steps: steps.clone(),
                times: 1.0,
            }],
            Loading::Events(events, Meeting::InOrder) => in_order(events)?,
            Loading::Events(events, _) => {
                let group = |e: &Event| Group {
                    steps: e.steps.clone(),
                    times: e.times,
                };
                events.iter().map(group).collect()
            }
        };
        check(&groups, cases)?;
        Ok(groups)
    }
}

/// Each event so many times and then the next: what an event closes between
/// two of its own comings, and once the way through all of them.
fn in_order(events: &[Event]) -> Result<Vec<Group>, FatigueError> {
    if events.iter().any(|e| !e.times.is_finite() || e.times < 1.0) {
        return Err(FatigueError::BadInput(
            "events in the order they stand, each at least once",
        ));
    }
    let more = events.iter().filter(|e| e.times > 1.0);
    let mut out: Vec<Group> = more
        .map(|e| Group {
            steps: e.steps.clone(),
            times: e.times - 1.0,
        })
        .collect();
    out.push(Group {
        steps: events.iter().flat_map(|e| e.steps.clone()).collect(),
        times: 1.0,
    });
    Ok(out)
}

fn check(groups: &[Group], cases: usize) -> Result<(), FatigueError> {
    if groups.is_empty() || groups.iter().any(|g| g.steps.len() < 2) {
        return Err(FatigueError::BadInput(
            "a loading with at least two different steps",
        ));
    }
    if groups
        .iter()
        .any(|g| !(g.times.is_finite() && g.times > 0.0))
    {
        return Err(FatigueError::BadInput("the number of cycles of a block"));
    }
    for step in groups.iter().flat_map(|g| &g.steps) {
        if step.len() != cases {
            return Err(FatigueError::Factors {
                cases,
                given: step.len(),
            });
        }
        if step.iter().any(|f| !f.is_finite()) {
            return Err(FatigueError::BadInput("a factor of the loading"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rainflow::repeating;

    /// A pull three times, then a push twice, against the whole history
    /// written out.
    #[test]
    fn events_in_order_count_as_their_history() {
        let steps = |v: &[f64]| v.iter().map(|f| vec![*f]).collect::<Vec<_>>();
        let (pull, push) = ([0.0, 10.0, 4.0, 7.0], [0.0, -5.0]);
        let events = vec![
            Event {
                steps: steps(&pull),
                times: 3.0,
            },
            Event {
                steps: steps(&push),
                times: 2.0,
            },
        ];
        let loading = Loading::Events(events.clone(), Meeting::InOrder);
        let mut counted = Vec::new();
        for g in loading.groups(1).unwrap() {
            let values: Vec<f64> = g.steps.iter().map(|s| s[0]).collect();
            let own = repeating(&values).into_iter();
            counted.extend(own.map(|c| (c.min, c.max, c.count * g.times)));
        }
        let mut whole = [pull, pull, pull].concat();
        whole.extend([push, push].concat());
        let damage = |all: &[(f64, f64, f64)]| -> f64 {
            all.iter().map(|(a, b, n)| n * (b - a).powi(5)).sum()
        };
        let all: Vec<_> = (repeating(&whole).iter())
            .map(|c| (c.min, c.max, c.count))
            .collect();
        assert!((damage(&counted) / damage(&all) - 1.0).abs() < 1e-12);
        let mut rare = events;
        rare[1].times = 0.5;
        assert!(Loading::Events(rare, Meeting::InOrder).groups(1).is_err());
    }
}
