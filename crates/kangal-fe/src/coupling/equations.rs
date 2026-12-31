// SPDX-License-Identifier: AGPL-3.0-or-later
//! A set of linear equations between freedoms and its resolution into
//! `u = T q + g`. Freedoms are plain numbers, so the same code serves
//! displacements, temperatures or any other field.
//!
//! The equations are eliminated one after the other. Each accepted one
//! makes a freedom dependent; one that says nothing new is redundant, one
//! that cannot hold is refused by name.
//! Design: `docs/design/mesh-connections.md`.

use super::error::CouplingError;
use super::transform::{Row, Transform};
use std::collections::{BTreeMap, BTreeSet};

/// Coefficients below this share of the largest one are rounding.
pub(crate) const ROUNDING: f64 = 1e-13;
/// An equation whose rest is below this share says nothing new.
const NOTHING_NEW: f64 = 1e-9;
/// Two values that agree to this share are the same value.
const SAME_VALUE: f64 = 1e-8;

pub(crate) const NONE: u32 = u32::MAX;

/// `Σ c u = value`.
#[derive(Clone, Debug)]
pub struct Equation {
    /// Index into the groups of the set: what the equation belongs to.
    pub group: u32,
    pub terms: Vec<(usize, f64)>,
    pub value: f64,
    /// Freedoms that should become dependent, if they still can.
    pub prefer: Vec<usize>,
    /// The equation was stated as "this freedom follows the others".
    pub dependent: Option<usize>,
}

/// Something the resolution met and dealt with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteKind {
    /// Follows from other equations already; left out.
    Redundant,
    /// Its dependent freedom was dependent already; another one was taken.
    ConstrainedTwice,
    /// The equations follow each other in a ring; solved together.
    Cycle,
}

/// Equal notes of one connection are counted together.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub kind: NoteKind,
    /// The connection or support the equations belong to.
    pub group: String,
    /// The others involved.
    pub with: Vec<String>,
    /// The first freedom met.
    pub example: String,
    pub count: usize,
}

/// Linear equations between freedoms, in named groups.
#[derive(Clone, Debug, Default)]
pub struct ConstraintSet {
    pub groups: Vec<String>,
    pub equations: Vec<Equation>,
}

impl ConstraintSet {
    /// A new group (a support, a connection) and its number.
    pub fn group(&mut self, name: impl Into<String>) -> u32 {
        self.groups.push(name.into());
        (self.groups.len() - 1) as u32
    }

    /// `u[freedom] = value`.
    pub fn fix(&mut self, group: u32, freedom: usize, value: f64) {
        self.follow(group, freedom, &[], value);
    }

    /// `u[freedom] = Σ c u + constant`.
    pub fn follow(&mut self, group: u32, freedom: usize, of: &[(usize, f64)], constant: f64) {
        let mut terms = Vec::with_capacity(of.len() + 1);
        terms.push((freedom, 1.0));
        terms.extend(of.iter().map(|&(i, c)| (i, -c)));
        self.equations.push(Equation {
            group,
            terms,
            value: constant,
            prefer: vec![freedom],
            dependent: Some(freedom),
        });
    }

    /// `Σ c u = value`, with the freedoms that should become dependent.
    pub fn relate(&mut self, group: u32, terms: Vec<(usize, f64)>, value: f64, prefer: Vec<usize>) {
        self.equations.push(Equation {
            group,
            terms,
            value,
            prefer,
            dependent: None,
        });
    }

    /// Resolves the set for `n` freedoms; `name` gives the text of a
    /// freedom for notes and errors.
    pub fn resolve(
        &self,
        n: usize,
        name: &dyn Fn(usize) -> String,
    ) -> Result<Transform, CouplingError> {
        let mut notes = Notes::default();
        self.find_cycles(name, &mut notes);
        let mut row_of = vec![NONE; n];
        let mut rows: Vec<Row> = Vec::with_capacity(self.equations.len());
        for (e, eq) in self.equations.iter().enumerate() {
            let group = &self.groups[eq.group as usize];
            let sound = eq.value.is_finite() && eq.terms.iter().all(|t| t.0 < n && t.1.is_finite());
            if !sound {
                return Err(CouplingError::BadReference(format!(
                    "an equation of {group}"
                )));
            }
            if let Some(k) = eq.dependent.and_then(|d| row_at(&row_of, d)) {
                let other = self.name_of_row(&rows[k]);
                let at = name(eq.terms[0].0);
                notes.add(NoteKind::ConstrainedTwice, group, vec![other], at);
            }
            let mut left = Remainder::new(eq, &row_of);
            left.substitute(&rows, &row_of);
            let Some((pivot, divisor)) = left.pivot(eq) else {
                let with: BTreeSet<String> = left
                    .steps
                    .iter()
                    .map(|&(k, _)| self.name_of_row(&rows[k]))
                    .collect();
                let with: Vec<String> = with.into_iter().collect();
                let at = eq.terms.first().map_or(String::new(), |t| name(t.0));
                if left.value.abs() > SAME_VALUE * left.value_scale {
                    return Err(CouplingError::Contradiction {
                        equation: format!("{group} ({at})"),
                        with,
                        off: left.value,
                    });
                }
                notes.add(NoteKind::Redundant, group, with, at);
                continue;
            };
            left.terms.remove(&pivot);
            row_of[pivot] = rows.len() as u32;
            rows.push(Row {
                pivot,
                terms: left.terms.iter().map(|(&i, c)| (i, -c / divisor)).collect(),
                value: left.value / divisor,
                equation: e,
                divisor,
                steps: left.steps,
            });
        }
        Ok(Transform::new(
            n,
            rows,
            &row_of,
            self.equations.len(),
            notes.into_list(),
        ))
    }

    /// The forces the equations put on the freedoms, `Cᵀ λ`, one call per
    /// term: `(group, freedom, force)`.
    pub fn each_force(&self, multipliers: &[f64], mut visit: impl FnMut(u32, usize, f64)) {
        for (eq, &l) in self.equations.iter().zip(multipliers) {
            if l != 0.0 {
                for &(i, c) in &eq.terms {
                    visit(eq.group, i, l * c);
                }
            }
        }
    }

    fn name_of_row(&self, row: &Row) -> String {
        self.groups[self.equations[row.equation].group as usize].clone()
    }

    /// Rings among the equations stated as "this follows those".
    fn find_cycles(&self, name: &dyn Fn(usize) -> String, notes: &mut Notes) {
        let mut stated: BTreeMap<usize, usize> = BTreeMap::new();
        for (e, eq) in self.equations.iter().enumerate() {
            if let Some(d) = eq.dependent {
                stated.entry(d).or_insert(e);
            }
        }
        // Depth first: 1 = on the current path, 2 = done.
        let mut state: BTreeMap<usize, u8> = BTreeMap::new();
        for &start in stated.keys() {
            if state.contains_key(&start) {
                continue;
            }
            state.insert(start, 1);
            // (freedom, its next term to follow)
            let mut path: Vec<(usize, usize)> = vec![(start, 0)];
            while let Some(&(at, next)) = path.last() {
                let eq = &self.equations[stated[&at]];
                let Some(&(to, c)) = eq.terms.get(next) else {
                    state.insert(at, 2);
                    path.pop();
                    continue;
                };
                if let Some(top) = path.last_mut() {
                    top.1 += 1;
                }
                // The first term is the dependent freedom itself.
                if next == 0 || c == 0.0 || !stated.contains_key(&to) {
                    continue;
                }
                match state.get(&to) {
                    None => {
                        state.insert(to, 1);
                        path.push((to, 0));
                    }
                    Some(1) => {
                        let from = path.iter().position(|p| p.0 == to).unwrap_or(0);
                        let ring: BTreeSet<String> = path[from..]
                            .iter()
                            .map(|p| {
                                let g = self.equations[stated[&p.0]].group;
                                self.groups[g as usize].clone()
                            })
                            .collect();
                        let group = &self.groups[eq.group as usize];
                        let with = ring.into_iter().filter(|g| g != group).collect();
                        notes.add(NoteKind::Cycle, group, with, name(to));
                    }
                    Some(_) => {}
                }
            }
        }
    }
}

fn row_at(row_of: &[u32], freedom: usize) -> Option<usize> {
    let k = row_of[freedom];
    (k != NONE).then_some(k as usize)
}

/// What is left of an equation once the rows found so far are put in.
struct Remainder {
    terms: BTreeMap<usize, f64>,
    value: f64,
    scale: f64,
    value_scale: f64,
    /// Rows still to put in, in their order: a row only holds freedoms
    /// that became dependent after it, so one pass is enough.
    pending: BTreeSet<usize>,
    /// (row, factor) of every row put in.
    steps: Vec<(usize, f64)>,
}

impl Remainder {
    fn new(eq: &Equation, row_of: &[u32]) -> Self {
        let mut terms = BTreeMap::new();
        let mut pending = BTreeSet::new();
        let mut scale = 0.0f64;
        for &(i, c) in &eq.terms {
            *terms.entry(i).or_insert(0.0) += c;
            scale = scale.max(c.abs());
            pending.extend(row_at(row_of, i));
        }
        Remainder {
            terms,
            value: eq.value,
            scale,
            value_scale: eq.value.abs(),
            pending,
            steps: Vec::new(),
        }
    }

    fn substitute(&mut self, rows: &[Row], row_of: &[u32]) {
        while let Some(k) = self.pending.pop_first() {
            let row = &rows[k];
            let factor = self.terms.remove(&row.pivot).unwrap_or(0.0);
            if factor.abs() <= ROUNDING * self.scale {
                continue;
            }
            for &(i, t) in &row.terms {
                *self.terms.entry(i).or_insert(0.0) += factor * t;
                self.scale = self.scale.max((factor * t).abs());
                self.pending.extend(row_at(row_of, i));
            }
            self.value -= factor * row.value;
            self.value_scale = self.value_scale.max((factor * row.value).abs());
            self.steps.push((k, factor));
        }
        let floor = ROUNDING * self.scale;
        self.terms.retain(|_, c| c.abs() > floor);
    }

    /// The freedom to make dependent and its coefficient; `None` when the
    /// equation has nothing left.
    fn pivot(&self, eq: &Equation) -> Option<(usize, f64)> {
        let largest = |found: Option<(usize, f64)>, (i, c): (usize, f64)| match found {
            Some((_, b)) if b.abs() >= c.abs() => found,
            _ => Some((i, c)),
        };
        let (at, most) = self
            .terms
            .iter()
            .map(|(&i, &c)| (i, c))
            .fold(None, largest)?;
        if most.abs() <= NOTHING_NEW * self.scale {
            return None;
        }
        // A stated freedom may have a small coefficient beside lever arms.
        let enough = if eq.dependent.is_some() { 1e-6 } else { 1e-2 };
        let wanted = eq
            .prefer
            .iter()
            .filter_map(|i| self.terms.get(i).map(|&c| (*i, c)))
            .fold(None, largest)
            .filter(|w| w.1.abs() >= enough * most.abs());
        Some(wanted.unwrap_or((at, most)))
    }
}

#[derive(Default)]
struct Notes(BTreeMap<(NoteKind, String, Vec<String>), (String, usize)>);

impl Notes {
    fn add(&mut self, kind: NoteKind, group: &str, with: Vec<String>, example: String) {
        let key = (kind, group.to_string(), with);
        self.0.entry(key).or_insert((example, 0)).1 += 1;
    }

    fn into_list(self) -> Vec<Note> {
        self.0
            .into_iter()
            .map(|((kind, group, with), (example, count))| Note {
                kind,
                group,
                with,
                example,
                count,
            })
            .collect()
    }
}
