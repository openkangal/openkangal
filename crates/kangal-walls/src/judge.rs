// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sums of loads, one number of each, and the limit it is held against. The
//! components are added first and the number is formed last: numbers of
//! parts do not add up.

use crate::rules::{Factor, Rules, Sum, Take};
use crate::Stress;
use kangal_field::larger;
use std::collections::BTreeMap;
use std::fmt;

/// The split stress of one load case at one line.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadCase {
    /// The group the sums of the file name.
    pub group: String,
    /// It comes from warmth or from ways that are forced.
    pub secondary: bool,
    pub mean: Stress,
    /// At the start and at the end of the line.
    pub bending: [Stress; 2],
    /// Mean along the line, °C.
    pub celsius: f64,
}

/// A line through a wall.
#[derive(Clone, Copy, Debug)]
pub struct Wall<'a> {
    pub material: &'a str,
    /// At a change of shape: the mean may be larger there, and the bending
    /// is one that goes away by yielding.
    pub at_change: bool,
    /// mm.
    pub thickness: f64,
    pub loads: &'a [LoadCase],
    /// The empty state counts among those a range is taken over.
    pub at_rest: bool,
}

/// What a formula of the file may read. MPa, °C and mm; not a number where
/// it does not apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Names {
    pub pm: f64,
    pub pl: f64,
    pub pl_pb: f64,
    pub pq: f64,
    pub strength: f64,
    pub k: f64,
    pub celsius: f64,
    pub thickness: f64,
}

/// Works out a formula over the names, in MPa.
pub type Formula<'a> = &'a dyn Fn(&str, &Names) -> Result<f64, String>;

/// The worst of a check over all sums.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub check: String,
    /// Which sum, or which two for a range.
    pub sum: String,
    /// It is the end of the line; else the start, or both alike.
    pub at_end: bool,
    /// MPa.
    pub value: f64,
    pub limit: f64,
}

impl Found {
    /// 1 is all that is allowed.
    pub fn share(&self) -> f64 {
        self.value / self.limit
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JudgeError {
    /// The file has no strength of this material.
    NoMaterial(String),
    /// Nor one at this temperature, °C.
    Outside(String, f64),
    NoCase(String),
    /// This formula has no value: why.
    Formula(String, String),
    /// This limit is not above zero.
    Limit(String),
}

impl fmt::Display for JudgeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            JudgeError::NoMaterial(name) => write!(f, "the file has no strength of \"{name}\""),
            JudgeError::Outside(name, t) => {
                write!(f, "no limit of \"{name}\" for {t:.0} \u{b0}C in the file")
            }
            JudgeError::NoCase(name) => write!(f, "the file has no case \"{name}\""),
            JudgeError::Formula(text, why) => write!(f, "\"{text}\": {why}"),
            JudgeError::Limit(check) => write!(f, "the limit of \"{check}\" is not above zero"),
        }
    }
}

impl std::error::Error for JudgeError {}

fn add(sum: &mut Stress, s: &Stress, times: f64) {
    sum.iter_mut().zip(s).for_each(|(a, b)| *a += times * b);
}

/// A sum of loads as tensors.
#[derive(Clone, Debug, Default)]
struct State {
    name: String,
    /// Of loads that must be borne.
    mean: Stress,
    bending: [Stress; 2],
    /// Of all loads.
    all: [Stress; 2],
    /// The lowest strength at the temperatures of its loads; the empty state
    /// has none of its own.
    strength: Option<f64>,
    celsius: f64,
}

impl State {
    /// What a check takes, at the start and the end; `None`: it does not
    /// apply to such a line.
    fn taken(&self, take: Take, at_change: bool) -> Option<[Stress; 2]> {
        match take {
            Take::Pm => (!at_change).then_some([self.mean; 2]),
            Take::Pl => at_change.then_some([self.mean; 2]),
            Take::PlPb => (!at_change).then(|| {
                self.bending.map(|b| {
                    let mut s = self.mean;
                    add(&mut s, &b, 1.0);
                    s
                })
            }),
            Take::Pq => Some(self.all),
        }
    }
}

/// `1.35 own + 1.5 use`, of the groups that are there.
fn said(factors: &BTreeMap<&str, f64>, loads: &[LoadCase]) -> String {
    let counts = |name: &str, f: f64| f != 0.0 && loads.iter().any(|l| l.group == name);
    let mut all = Vec::new();
    for (name, f) in factors {
        if counts(name, *f) {
            all.push(match *f == 1.0 {
                true => (*name).to_owned(),
                false => format!("{f} {name}"),
            });
        }
    }
    all.join(" + ")
}

/// The factors of every group, once for each choice of the two ends.
fn choices(sum: &Sum) -> Vec<BTreeMap<&str, f64>> {
    let mut out: Vec<BTreeMap<&str, f64>> = vec![BTreeMap::new()];
    for (group, factor) in &sum.factors {
        let ends = match factor {
            Factor::One(v) => vec![*v],
            Factor::Either([a, b]) => vec![*a, *b],
        };
        let before = std::mem::take(&mut out);
        for v in ends {
            for known in &before {
                let mut own = known.clone();
                own.insert(group.as_str(), v);
                out.push(own);
            }
        }
    }
    out
}

/// The groups the sums of `rules` name that none of `loads` has: they count
/// as nothing.
pub fn missing_groups<'a>(rules: &'a Rules, loads: &[LoadCase]) -> Vec<&'a str> {
    let named = rules.sums.iter().flat_map(|s| s.factors.keys());
    let mut out: Vec<&str> = named.map(String::as_str).collect();
    out.sort_unstable();
    out.dedup();
    out.retain(|name| loads.iter().all(|l| l.group != *name));
    out
}

fn state(
    rules: &Rules,
    wall: &Wall,
    name: String,
    factor: &dyn Fn(usize, &LoadCase) -> f64,
) -> Result<State, JudgeError> {
    let rows = rules.strengths.get(wall.material);
    let rows = rows.ok_or_else(|| JudgeError::NoMaterial(wall.material.to_owned()))?;
    let mut out = State {
        name,
        celsius: f64::NEG_INFINITY,
        ..State::default()
    };
    for (i, l) in wall.loads.iter().enumerate() {
        let times = factor(i, l);
        if times == 0.0 {
            continue;
        }
        let bending = l.bending.map(|b| rules.bending.of(&b));
        for (end, bending) in bending.iter().enumerate() {
            add(&mut out.all[end], &l.mean, times);
            add(&mut out.all[end], bending, times);
            if !l.secondary {
                add(&mut out.bending[end], bending, times);
            }
        }
        if !l.secondary {
            add(&mut out.mean, &l.mean, times);
        }
        let own = rows.at(l.celsius);
        let own = own.ok_or_else(|| JudgeError::Outside(wall.material.to_owned(), l.celsius))?;
        out.strength = Some(out.strength.map_or(own, |s| s.min(own)));
        out.celsius = out.celsius.max(l.celsius);
    }
    Ok(out)
}

/// The states of the sums that are `for` a check; without sums in the file
/// each load alone and all of them together.
fn states(rules: &Rules, wall: &Wall, check: &str) -> Result<Vec<State>, JudgeError> {
    let mut out = Vec::new();
    if rules.sums.is_empty() {
        for (n, l) in wall.loads.iter().enumerate() {
            let own = |i: usize, _: &LoadCase| f64::from(i == n);
            out.push(state(rules, wall, l.group.clone(), &own)?);
        }
        if wall.loads.len() > 1 {
            let names: Vec<&str> = wall.loads.iter().map(|l| l.group.as_str()).collect();
            out.push(state(rules, wall, names.join(" + "), &|_, _| 1.0)?);
        }
    }
    for sum in rules.sums.iter().filter(|s| s.is_for(check)) {
        for factors in choices(sum) {
            let name = format!("{}: {}", sum.name, said(&factors, wall.loads));
            let own = |_: usize, l: &LoadCase| factors.get(&*l.group).copied().unwrap_or(0.0);
            out.push(state(rules, wall, name, &own)?);
        }
    }
    // One of loads that are all missing says nothing.
    out.retain(|s| s.strength.is_some());
    Ok(out)
}

/// Holds the stresses of `wall` in the case called `case` against `rules`: the
/// worst of each check that applies to the line.
pub fn judge(
    rules: &Rules,
    case: &str,
    wall: &Wall,
    formula: Formula,
) -> Result<Vec<Found>, JudgeError> {
    let k = rules
        .k_of(case)
        .ok_or_else(|| JudgeError::NoCase(case.to_owned()))?;
    let work = |text: &str, names: &Names| {
        formula(text, names).map_err(|why| JudgeError::Formula(text.to_owned(), why))
    };
    let largest = |of: Option<[Stress; 2]>| {
        let of = of.map(|s| s.map(|s| rules.number.of(&s)));
        of.map_or(f64::NAN, |[a, b]| larger(a, b))
    };
    let names = |s: Option<&State>, strength: f64, celsius: f64| {
        let number = |take| largest(s.and_then(|s| s.taken(take, wall.at_change)));
        Names {
            pm: number(Take::Pm),
            pl: number(Take::Pl),
            pl_pb: number(Take::PlPb),
            pq: number(Take::Pq),
            strength,
            k,
            celsius,
            thickness: wall.thickness,
        }
    };
    let mut out: Vec<Found> = Vec::new();
    let mut keep = |found: Found| match out.iter_mut().find(|f| f.check == found.check) {
        Some(f) if f.share() >= found.share() => {}
        Some(f) => *f = found,
        None => out.push(found),
    };
    let positive = |limit: f64, check: &str| match limit > 0.0 {
        true => Ok(limit),
        false => Err(JudgeError::Limit(check.to_owned())),
    };
    for check in &rules.checks {
        let title = check.title();
        let mut all = states(rules, wall, title)?;
        if !check.range {
            for s in &all {
                let Some(taken) = s.taken(check.take, wall.at_change) else {
                    continue;
                };
                let [start, end] = taken.map(|s| rules.number.of(&s));
                let strength = s.strength.unwrap_or(f64::NAN);
                let limit = work(&check.limit, &names(Some(s), strength, s.celsius))?;
                keep(Found {
                    check: title.to_owned(),
                    sum: s.name.clone(),
                    at_end: end > start,
                    value: larger(start, end),
                    limit: positive(limit, title)?,
                });
            }
            continue;
        }
        if wall.at_rest {
            all.push(State {
                name: "0".into(),
                celsius: f64::NEG_INFINITY,
                ..State::default()
            });
        }
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let taken = a
                    .taken(check.take, wall.at_change)
                    .zip(b.taken(check.take, wall.at_change));
                let Some((x, y)) = taken else { continue };
                let swing = [0, 1].map(|end| {
                    let mut s = x[end];
                    add(&mut s, &y[end], -1.0);
                    rules.number.of(&s)
                });
                // The weaker of the two states.
                let strength = [a.strength, b.strength].into_iter().flatten();
                let strength = strength.reduce(f64::min).unwrap_or(f64::NAN);
                let warm = a.celsius.max(b.celsius);
                let limit = work(&check.limit, &names(None, strength, warm))?;
                keep(Found {
                    check: title.to_owned(),
                    sum: format!("{} - {}", a.name, b.name),
                    at_end: swing[1] > swing[0],
                    value: larger(swing[0], swing[1]),
                    limit: positive(limit, title)?,
                });
            }
        }
    }
    for own in &rules.own {
        for s in &states(rules, wall, &own.name)? {
            let strength = s.strength.unwrap_or(f64::NAN);
            let names = names(Some(s), strength, s.celsius);
            let value = work(&own.value, &names)?;
            // It asks for a part this line does not have.
            if value.is_nan() {
                continue;
            }
            keep(Found {
                check: own.name.clone(),
                sum: s.name.clone(),
                at_end: false,
                value,
                limit: positive(work(&own.limit, &names)?, &own.name)?,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "judge_tests.rs"]
mod tests;
