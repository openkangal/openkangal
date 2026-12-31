// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study computed for one state after the other (docs/design/design-loop.md,
//! "States"): a speed that changes over time, a list of temperatures, a wall
//! pressure for each of several flows. Every state is a study of its own; what
//! comes out is one value for each.

use crate::analysis::{ItemId, LeafValue};
use crate::material::Material;
use kangal_artisan::{Handle, Value};
use kangal_loop::Outputs;

/// More states than this are refused: each is a whole computation, and all
/// of them are kept.
const MOST: usize = 200;

/// What one state has of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    Setting(String, LeafValue),
    Condition(ItemId, String, LeafValue),
    Material(Box<Material>),
    /// Of results over time, s.
    Moment(f64),
    /// Which of the places of a body results of another analysis are for,
    /// from 1.
    Place(usize),
    /// A result led in as this.
    Result(String, Handle),
}

/// An input with a value for each state.
#[derive(Clone, Debug)]
pub(crate) struct Varied {
    pub name: String,
    pub each: Vec<Change>,
}

/// A value of a support or load that follows a table: times, s, and values
/// as the document has them.
#[derive(Clone, Debug)]
pub(crate) struct Follows {
    pub item: ItemId,
    pub path: String,
    pub rows: Vec<[f64; 2]>,
}

impl Follows {
    /// The value at time `t`, between two rows in proportion; before the
    /// first and after the last it stays. Where it jumps, the later one.
    fn at(&self, t: f64) -> Option<f64> {
        let after = self.rows.partition_point(|r| r[0] <= t);
        let before = after.checked_sub(1).and_then(|i| self.rows.get(i));
        match (before, self.rows.get(after)) {
            (Some(a), Some(b)) => Some(a[1] + (t - a[0]) / (b[0] - a[0]) * (b[1] - a[1])),
            (Some(only), None) | (None, Some(only)) => Some(only[1]),
            (None, None) => None,
        }
    }
}

/// The states of a study.
#[derive(Clone, Debug, Default)]
pub(crate) struct States {
    /// What each is at: a time, s, or its number from 1; empty when the
    /// study has only one.
    pub at: Vec<f64>,
    /// What each one changes; at least one.
    pub changes: Vec<Vec<Change>>,
}

/// The states that `follows` and `varied` make together. Where tables give
/// times, results over time are taken at these unless `moment_given`.
pub(crate) fn states(
    follows: &[Follows],
    varied: Vec<Varied>,
    moment_given: bool,
) -> Result<States, String> {
    for f in follows {
        if f.rows.windows(2).any(|w| w[0][0] > w[1][0]) {
            return Err("the times of a table led in do not rise".into());
        }
    }
    let mut times: Vec<f64> = follows.iter().flat_map(|f| &f.rows).map(|r| r[0]).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let n = count(&times, &varied)?;
    let Some(n) = n else {
        return Ok(States {
            at: Vec::new(),
            changes: vec![Vec::new()],
        });
    };
    if n > MOST {
        return Err(format!(
            "{n} states are led in, at most {MOST} are computed"
        ));
    }
    let mut changes: Vec<Vec<Change>> = vec![Vec::new(); n];
    for (own, t) in changes.iter_mut().zip(&times) {
        if !moment_given {
            own.push(Change::Moment(*t));
        }
        for f in follows {
            let v = f.at(*t).ok_or("a table led in is empty")?;
            own.push(Change::Condition(
                f.item,
                f.path.clone(),
                LeafValue::Number(v),
            ));
        }
    }
    for v in varied {
        for (own, c) in changes.iter_mut().zip(v.each) {
            own.push(c);
        }
    }
    let at = match times.is_empty() {
        true => (1..=n).map(|i| i as f64).collect(),
        false => times,
    };
    Ok(States { at, changes })
}

/// How many states: all that vary have to agree. None: nothing varies.
fn count(times: &[f64], varied: &[Varied]) -> Result<Option<usize>, String> {
    let of_times = (!times.is_empty()).then_some(("the times of the tables", times.len()));
    let lists = varied.iter().map(|v| (v.name.as_str(), v.each.len()));
    let mut all = of_times.into_iter().chain(lists);
    let Some((first, n)) = all.next() else {
        return Ok(None);
    };
    match all.find(|(_, other)| *other != n) {
        Some((name, other)) => Err(format!(
            "'{first}' has {n} values and '{name}' {other}: every state needs one of each"
        )),
        None => Ok(Some(n)),
    }
}

/// The outputs of all states in one: a list with a value for each where each
/// has one, else a branch for each. What one of them lacks is left out, or
/// the lists would not belong together.
pub(crate) fn together(all: Vec<Outputs>) -> Outputs {
    let Some(first) = all.first() else {
        return Outputs::new();
    };
    let mut out = Outputs::new();
    for name in first.keys() {
        let own: Option<Vec<&Vec<Vec<Value>>>> = all.iter().map(|o| o.get(name)).collect();
        let Some(own) = own else {
            continue;
        };
        let single = own.iter().all(|b| b.len() == 1 && b[0].len() == 1);
        let branches = own.into_iter().flatten().cloned();
        let branches: Vec<Vec<Value>> = match single {
            true => vec![branches.flatten().collect()],
            false => branches.collect(),
        };
        out.insert(name.clone(), branches);
    }
    out
}

/// The results `handles` as they belong together: those of one study in
/// several states vary, the others go in side by side.
pub(crate) fn of_results(what: &str, handles: Vec<Handle>) -> (Vec<Handle>, Vec<Varied>) {
    let mut groups: Vec<Vec<Handle>> = Vec::new();
    for h in handles {
        match groups.iter_mut().find(|g| g[0].stamp == h.stamp) {
            Some(own) => own.push(h),
            None => groups.push(vec![h]),
        }
    }
    let (one, several): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.len() == 1);
    let vary = |g: Vec<Handle>| Varied {
        name: what.to_owned(),
        each: (g.into_iter())
            .map(|h| Change::Result(what.to_owned(), h))
            .collect(),
    };
    (
        one.into_iter().flatten().collect(),
        several.into_iter().map(vary).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed(rows: &[[f64; 2]]) -> Follows {
        Follows {
            item: ItemId::default(),
            path: "Rotation.speed".into(),
            rows: rows.to_vec(),
        }
    }

    fn list(name: &str, n: u32) -> Varied {
        Varied {
            name: name.into(),
            each: (0..n).map(|i| Change::Moment(f64::from(i))).collect(),
        }
    }

    fn value(c: &Change) -> f64 {
        match c {
            Change::Condition(_, _, LeafValue::Number(v)) | Change::Moment(v) => *v,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn two_tables_are_read_at_the_times_of_both() {
        let tables = [
            speed(&[[0.0, 0.0], [10.0, 1000.0]]),
            speed(&[[0.0, 5.0], [4.0, 9.0]]),
        ];
        let all = states(&tables, Vec::new(), false).unwrap();
        assert_eq!(all.at, [0.0, 4.0, 10.0]);
        let at_4: Vec<f64> = all.changes[1].iter().map(value).collect();
        assert_eq!(at_4, [4.0, 400.0, 9.0], "the moment, then both");
        assert_eq!(value(&all.changes[2][2]), 9.0, "it stays at its end");
        let own = states(&tables, Vec::new(), true).unwrap();
        assert_eq!(own.changes[0].len(), 2);
    }

    #[test]
    fn a_jump_has_the_later_value() {
        let f = speed(&[[0.0, 1.0], [2.0, 1.0], [2.0, 7.0], [3.0, 7.0]]);
        assert_eq!(f.at(2.0), Some(7.0));
        assert_eq!(f.at(1.0), Some(1.0));
        assert!(states(&[speed(&[[1.0, 0.0], [0.0, 0.0]])], Vec::new(), false).is_err());
    }

    #[test]
    fn lists_have_to_agree() {
        let one = states(&[], Vec::new(), false).unwrap();
        assert!(one.at.is_empty() && one.changes == [Vec::new()]);
        let both = states(&[], vec![list("a", 3), list("b", 3)], false).unwrap();
        assert_eq!((both.at, both.changes[2].len()), (vec![1.0, 2.0, 3.0], 2));
        let why = states(&[], vec![list("a", 3), list("b", 2)], false).unwrap_err();
        assert!(why.contains("'a' has 3") && why.contains("'b' 2"), "{why}");
        assert!(states(&[], vec![list("a", 201)], false).is_err());
    }

    #[test]
    fn what_comes_out_is_one_list() {
        let of = |stress: f64, modes: &[f64]| {
            let list = |v: &[f64]| vec![v.iter().map(|v| Value::Number(*v)).collect()];
            let mut out = Outputs::new();
            out.insert("stress".into(), list(&[stress]));
            out.insert("modes".into(), list(modes));
            out
        };
        let mut second = of(2.0, &[5.0, 7.0]);
        second.insert("only here".into(), Vec::new());
        let all = together(vec![of(1.0, &[4.0, 6.0]), second]);
        assert_eq!(all["stress"], [[Value::Number(1.0), Value::Number(2.0)]]);
        assert_eq!(all["modes"].len(), 2, "a branch for each state");
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn states_of_one_study_vary_and_two_studies_add() {
        let h = |stamp, state| Handle {
            of: String::new(),
            what: String::new(),
            stamp,
            state,
        };
        let (beside, vary) = of_results("pressure", vec![h(1, 0), h(2, 0), h(2, 1)]);
        assert_eq!(beside, [h(1, 0)]);
        assert_eq!((vary.len(), vary[0].each.len()), (1, 2));
    }
}
