// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the cases of a fatigue study come and go: the ways of its settings,
//! its table and its load events (docs/design/study-kinds.md, "Fatigue").

use super::fatigue::stresses;
use super::{Fed, Job};
use crate::analysis::{
    EventsMeet, Item, Load, Repeating, Repeats, EVENT_CASES, FOURTH, LOAD_EVENT, SECOND, SOLUTION,
    THIRD,
};
use kangal_analysis::fatigue::rainflow::without_small;
use kangal_analysis::fatigue::{Block, Event, Loading, Meeting};
use kangal_analysis::AnalysisError;

/// The cases that can come and go, in the columns of an event.
const CASES: [(&str, &str); EVENT_CASES] = [
    (SOLUTION, "first"),
    (SECOND, "second"),
    (THIRD, "third"),
    (FOURTH, "fourth"),
];

/// The loads of a study: which cases, and what becomes of them.
pub(super) struct Coming<'a> {
    pub loading: Loading,
    /// So many times on top of the loading.
    pub scale: f64,
    /// The stresses of the cases that take part.
    pub cases: Vec<&'a [[f64; 6]]>,
    /// The names of the events, in their order.
    pub events: Vec<&'a str>,
    /// The history as it was typed, when small turns were left out.
    pub before: Option<Loading>,
    /// How many cycles come in one repeat, where it is said.
    pub cycles: f64,
    pub notes: Vec<String>,
}

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// The loads of the study of `job`, whose first case is `fed`.
pub(super) fn coming<'a>(
    job: &'a Job,
    fed: &'a Fed,
    asked: Repeating,
) -> Result<Coming<'a>, AnalysisError> {
    let mut given = Vec::with_capacity(EVENT_CASES);
    for (what, _) in CASES {
        given.push(stresses(job, what, fed)?);
    }
    let first = given[0].ok_or(AnalysisError::BadInput("the stresses of the other case"))?;
    if job.study.lacks_curve() {
        return Err(why("the table of the loads is empty"));
    }
    let curve = &job.study.curve;
    let times = fed.input.factor;
    let mut out = Coming {
        loading: Loading::ZeroToMax,
        scale: times,
        cases: vec![first],
        events: Vec::new(),
        before: None,
        cycles: 1.0,
        notes: Vec::new(),
    };
    let mut used = vec![0];
    match asked.comes {
        Repeats::ZeroToMax => {}
        Repeats::Reversed => out.loading = Loading::Reversed,
        Repeats::Ratio(ratio) => out.loading = Loading::Ratio(ratio),
        Repeats::Levels(ratio) => {
            let block = |&[size, cycles]: &[f64; 2]| Block {
                max: size,
                min: ratio * size,
                cycles,
            };
            out.loading = Loading::Blocks(curve.iter().map(block).collect());
            out.cycles = curve.iter().map(|p| p[1]).sum();
        }
        Repeats::History => {
            let values: Vec<f64> = curve.iter().map(|p| p[1]).collect();
            if asked.clean > 0.0 {
                let kept = without_turns(&values, asked.clean);
                out.notes.push(format!(
                    "turns smaller than {:.3} % of the range of the history are left out: {} of its {} values are left",
                    100.0 * asked.clean,
                    kept.len(),
                    values.len()
                ));
                out.before = Some(Loading::History(values));
                out.loading = Loading::History(kept);
            } else {
                out.loading = Loading::History(values);
            }
        }
        Repeats::Between => {
            let other =
                given[1].ok_or_else(|| why("the loads go to a second case, but none is chosen"))?;
            out.cases.push(other);
            used.push(1);
            // Of two cases only the first is taken so many times.
            out.scale = 1.0;
            out.loading = Loading::Combined(vec![vec![times, 0.0], vec![0.0, 1.0]]);
        }
        Repeats::Events => {
            let items: Vec<&Item<Load>> = (job.study.loads.iter())
                .filter(|l| l.what.is_form(LOAD_EVENT.id))
                .collect();
            let here = std::array::from_fn(|c| given[c].is_some());
            let (events, columns) = events(&items, here, times)?;
            out.cases = columns.iter().filter_map(|&c| given[c]).collect();
            used = columns;
            out.scale = 1.0;
            out.cycles = events.iter().map(|e| e.times).sum();
            out.events = items.iter().map(|i| i.name.as_str()).collect();
            out.loading = Loading::Events(
                events,
                match asked.meet {
                    EventsMeet::Worst => Meeting::Worst,
                    EventsMeet::Never => Meeting::Never,
                    EventsMeet::InOrder => Meeting::InOrder,
                },
            );
        }
    }
    for (c, (_, name)) in CASES.iter().enumerate() {
        if given[c].is_some() && !used.contains(&c) {
            out.notes.push(format!(
                "the {name} case is not used: its loads are not asked to come"
            ));
        }
    }
    Ok(out)
}

/// A history without its turns smaller than `part` of its range.
fn without_turns(values: &[f64], part: f64) -> Vec<f64> {
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let kept = without_small(values, part * (most - least));
    // One that never changes stays what it is.
    match kept.is_empty() {
        true => values.to_vec(),
        false => kept,
    }
}

/// The load events with the columns that are used: a case no event asks for
/// takes no part. `here` are the cases that were chosen, `times` is how many
/// times the first one counts.
fn events(
    items: &[&Item<Load>],
    here: [bool; EVENT_CASES],
    times: f64,
) -> Result<(Vec<Event>, Vec<usize>), AnalysisError> {
    if items.is_empty() {
        return Err(why(
            "the loads come as Load Events, but there is none: insert one",
        ));
    }
    let mut columns = Vec::new();
    for (c, (_, name)) in CASES.iter().enumerate() {
        let uses = |i: &&&Item<Load>| i.rows.iter().any(|r| r[c] != 0.0);
        let Some(item) = items.iter().find(uses) else {
            continue;
        };
        if !here[c] {
            return Err(why(format!(
                "{} takes the {name} case, but none is chosen",
                item.name
            )));
        }
        columns.push(c);
    }
    if columns.is_empty() {
        return Err(why("the Load Events take every case zero times"));
    }
    let event = |i: &&Item<Load>| {
        let Load::Form(form) = i.what else {
            return Err(why("a Load Event"));
        };
        if i.rows.len() < 2 {
            return Err(why(format!(
                "{} has no table: type its states, two or more",
                i.name
            )));
        }
        let own = |r: &Vec<f64>, c: usize| r[c] * if c == 0 { times } else { 1.0 };
        let step = |r: &Vec<f64>| columns.iter().map(|&c| own(r, c)).collect();
        Ok(Event {
            steps: i.rows.iter().map(step).collect(),
            times: form.settings.get("times"),
        })
    };
    let all = items.iter().map(event).collect::<Result<Vec<_>, _>>()?;
    Ok((all, columns))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, ItemId};

    fn item(rows: &[[f64; 4]]) -> Item<Load> {
        Item {
            id: ItemId::default(),
            name: "Start".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::Form(Filled::usual(&LOAD_EVENT)),
            over_time: Vec::new(),
            rows: rows.iter().map(|r| r.to_vec()).collect(),
            varies: None,
        }
    }

    #[test]
    fn events_take_only_the_cases_they_use() {
        let start = item(&[[0.0; 4], [2.0, 0.0, -1.0, 0.0]]);
        let here = [true, false, true, true];
        let (all, columns) = events(&[&start], here, 1.5).unwrap();
        assert_eq!(columns, [0, 2]);
        assert_eq!(all[0].steps, [vec![0.0, 0.0], vec![3.0, -1.0]]);
        assert_eq!(all[0].times, 1.0);
        // A case that is used and not chosen is refused, not taken as nothing.
        let e = events(&[&start], [true, true, false, false], 1.0).unwrap_err();
        assert!(e.to_string().contains("Start takes the third case"), "{e}");
        assert!(events(&[], here, 1.0).is_err());
        assert!(events(&[&item(&[[0.0; 4]; 2])], here, 1.0).is_err());
        let short = item(&[[1.0, 0.0, 0.0, 0.0]]);
        assert!(events(&[&short], here, 1.0).is_err());
    }

    #[test]
    fn a_history_is_cleaned_by_its_range() {
        let values = [0.0, 10.0, 9.6, 10.0, 0.0];
        assert_eq!(without_turns(&values, 0.05), [10.0, 0.0, 10.0]);
        assert_eq!(without_turns(&[3.0, 3.0], 0.05), [3.0, 3.0]);
    }
}
