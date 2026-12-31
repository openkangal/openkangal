// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which equation gives which unknown, which equations have to be
//! differentiated for that, and in what order they are solved. After
//! Pantelides (1988) as told in arXiv 1908.01514, algorithms 1 and 2.

use crate::expr::{by_time, fits, within, E};
use crate::flat::{slope_of, Unknown};
use crate::EquationError;
use std::collections::BTreeSet;

/// One equation is differentiated so often at most.
const MOST_TIMES: usize = 20;
/// Parts of all equations with those that were differentiated.
const MOST_PARTS: u64 = 20_000_000;
/// So many equations more than unknowns are looked at one by one, to name them.
const SURPLUS: usize = 100;
/// Parts looked at for one round in a block: each of its equations by each unknown.
const MOST_IN_BLOCK: u64 = 2_000_000_000;

#[derive(Clone, Debug)]
pub struct Row {
    pub e: E,
    pub name: String,
    /// How often it was differentiated to come to this.
    pub times: usize,
    /// The equation its derivative is.
    pub next: Option<usize>,
    uses: Vec<usize>,
}

/// Equations that give as many unknowns, together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub rows: Vec<usize>,
    pub unknowns: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Sorted {
    pub rows: Vec<Row>,
    pub blocks: Vec<Block>,
    /// Unknowns with a derivative.
    pub states: Vec<usize>,
    /// Equations that were differentiated: the states have to obey them.
    pub kept_to: Vec<usize>,
}

fn row(e: E, name: String, times: usize) -> Row {
    let mut uses = BTreeSet::new();
    within(&e, &mut uses);
    Row {
        e,
        name,
        times,
        next: None,
        uses: uses.into_iter().collect(),
    }
}

/// Seeks an unknown for each of some equations, by ways that change what the
/// others have.
struct Search<'a> {
    /// The unknowns each equation may give.
    of: &'a dyn Fn(usize) -> Vec<usize>,
    taken: &'a mut Vec<Option<usize>>,
    rows: BTreeSet<usize>,
    unknowns: BTreeSet<usize>,
}

impl Search<'_> {
    fn finds(&mut self, row: usize) -> bool {
        // The way down to the row in hand: rows with their unknowns, and how many of these
        // were tried. A list, as it can be as long as the model.
        let mut way: Vec<(usize, Vec<usize>, usize)> = Vec::new();
        let mut row = row;
        loop {
            self.rows.insert(row);
            let all = (self.of)(row);
            if let Some(free) = all.iter().find(|u| self.taken[**u].is_none()) {
                self.taken[*free] = Some(row);
                // Each gets the unknown of the one below it, which has another now.
                for (above, all, tried) in &way {
                    self.taken[all[tried - 1]] = Some(*above);
                }
                return true;
            }
            way.push((row, all, 0));
            row = loop {
                let Some((_, all, tried)) = way.last_mut() else {
                    return false;
                };
                let Some(u) = all.get(*tried).copied() else {
                    way.pop();
                    continue;
                };
                *tried += 1;
                if !self.unknowns.insert(u) {
                    continue;
                }
                if let Some(other) = self.taken[u] {
                    break other;
                }
            };
        }
    }
}

/// Are there as many equations as unknowns, each with its own?
fn counted(rows: &[Row], unknowns: &[Unknown]) -> Result<(), EquationError> {
    if rows.len() > unknowns.len() + SURPLUS {
        return EquationError::model(format!(
            "there are {} equations for {} unknowns",
            rows.len(),
            unknowns.len()
        ));
    }
    // An unknown and its derivatives are one here.
    let mut base: Vec<usize> = (0..unknowns.len()).collect();
    for (i, u) in unknowns.iter().enumerate() {
        if let Some(s) = u.slope {
            base[s] = i;
        }
    }
    let first = |mut i: usize| {
        while base[i] != i {
            i = base[i];
        }
        i
    };
    let is_free = |i: usize| !unknowns[i].is_input && !unknowns[i].is_gone;
    let of = |r: usize| -> Vec<usize> {
        let all: BTreeSet<usize> = rows[r].uses.iter().map(|u| first(*u)).collect();
        all.into_iter().filter(|u| is_free(*u)).collect()
    };
    let mut taken = vec![None; unknowns.len()];
    let mut surplus = Vec::new();
    for r in 0..rows.len() {
        let mut search = Search {
            of: &of,
            taken: &mut taken,
            rows: BTreeSet::new(),
            unknowns: BTreeSet::new(),
        };
        if !search.finds(r) {
            surplus.push(rows[r].name.as_str());
        }
    }
    let open = (0..unknowns.len()).filter(|i| base[*i] == *i && is_free(*i) && taken[*i].is_none());
    let open: Vec<&str> = open.map(|i| unknowns[i].name.as_str()).collect();
    let some = |all: &[&str]| {
        let mut out = all[..all.len().min(5)].join(", ");
        if all.len() > 5 {
            out += &format!(" and {} more", all.len() - 5);
        }
        out
    };
    match (surplus.is_empty(), open.is_empty()) {
        (true, true) => Ok(()),
        (true, false) => EquationError::model(format!(
            "an equation is missing: nothing decides {}",
            some(&open)
        )),
        (false, true) => {
            EquationError::model(format!("there is an equation too many: {}", some(&surplus)))
        }
        (false, false) => EquationError::model(format!(
            "nothing decides {}, and there is nothing left to decide for {}",
            some(&open),
            some(&surplus)
        )),
    }
}

/// Unknowns may get derivatives by this.
pub fn sort(
    equations: Vec<(E, String)>,
    unknowns: &mut Vec<Unknown>,
) -> Result<Sorted, EquationError> {
    let mut rows: Vec<Row> = equations.into_iter().map(|(e, n)| row(e, n, 0)).collect();
    counted(&rows, unknowns)?;
    let count = rows.len();
    let mut parts: u64 = rows.iter().map(|r| r.e.size).sum();
    let mut taken = vec![None; unknowns.len()];
    for first in 0..count {
        let mut at = first;
        loop {
            taken.resize(unknowns.len(), None);
            let of = |r: usize| -> Vec<usize> {
                let own = |u: &usize| {
                    let u = &unknowns[*u];
                    u.slope.is_none() && !u.is_input
                };
                rows[r].uses.iter().copied().filter(own).collect()
            };
            let mut search = Search {
                of: &of,
                taken: &mut taken,
                rows: BTreeSet::new(),
                unknowns: BTreeSet::new(),
            };
            if search.finds(at) {
                break;
            }
            let (marked, seen) = (search.rows, search.unknowns);
            for u in &seen {
                slope_of(unknowns, *u)?;
            }
            for r in &marked {
                let times = rows[*r].times + 1;
                if times > MOST_TIMES {
                    return EquationError::model(format!(
                        "the model has no solution of this form: {} would have to be \
                         differentiated without end",
                        rows[*r].name
                    ));
                }
                let own = by_time(&rows[*r].e, &mut |u| slope_of(unknowns, u))?;
                fits(&own)?;
                parts += own.size;
                if parts > MOST_PARTS {
                    return EquationError::model(
                        "the model becomes too large when its equations are differentiated",
                    );
                }
                let name = rows[*r].name.clone();
                rows[*r].next = Some(rows.len());
                rows.push(row(own, name, times));
            }
            taken.resize(unknowns.len(), None);
            for u in seen {
                let of_slope = taken[u].and_then(|r: usize| rows[r].next);
                if let Some(s) = unknowns[u].slope {
                    taken[s] = of_slope;
                }
            }
            match rows[at].next {
                Some(next) => at = next,
                None => return EquationError::model("the equations cannot be sorted"),
            }
        }
    }
    let is_state = |u: &usize| unknowns[*u].slope.is_some() && !unknowns[*u].is_gone;
    let blocks = blocks(&rows, unknowns, &taken);
    let work = |b: &Block| {
        let own = b.rows.iter().map(|r| rows[*r].e.size);
        own.sum::<u64>() * b.unknowns.len() as u64
    };
    if let Some(b) = blocks.iter().find(|b| work(b) > MOST_IN_BLOCK) {
        return EquationError::model(format!(
            "{} equations hang on each other: that is more than can be solved together",
            b.rows.len()
        ));
    }
    Ok(Sorted {
        blocks,
        states: (0..unknowns.len()).filter(is_state).collect(),
        kept_to: (0..rows.len())
            .filter(|r| rows[*r].next.is_some())
            .collect(),
        rows,
    })
}

/// Tarjan's strong components, those that are needed first in front.
struct Knots<'a> {
    to: &'a [Vec<usize>],
    number: Vec<usize>,
    low: Vec<usize>,
    on: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    out: Vec<Vec<usize>>,
}

impl Knots<'_> {
    fn enter(&mut self, v: usize) {
        self.next += 1;
        (self.number[v], self.low[v]) = (self.next, self.next);
        self.stack.push(v);
        self.on[v] = true;
    }

    /// All that is reached from `first`, by a list instead of calls of itself: a chain
    /// can be as long as the model.
    fn visit(&mut self, first: usize) {
        self.enter(first);
        // Each with how many of those it needs were looked at.
        let mut way = vec![(first, 0)];
        while let Some((v, seen)) = way.last_mut() {
            let v = *v;
            if let Some(w) = self.to[v].get(*seen).copied() {
                *seen += 1;
                if self.number[w] == 0 {
                    self.enter(w);
                    way.push((w, 0));
                } else if self.on[w] {
                    self.low[v] = self.low[v].min(self.number[w]);
                }
                continue;
            }
            way.pop();
            self.close(v);
            if let Some((above, _)) = way.last() {
                self.low[*above] = self.low[*above].min(self.low[v]);
            }
        }
    }

    /// All that `v` needs was looked at: is it the first of a component?
    fn close(&mut self, v: usize) {
        if self.low[v] == self.number[v] {
            let mut own = Vec::new();
            while let Some(w) = self.stack.pop() {
                self.on[w] = false;
                own.push(w);
                if w == v {
                    break;
                }
            }
            own.sort_unstable();
            self.out.push(own);
        }
    }
}

fn blocks(rows: &[Row], unknowns: &[Unknown], taken: &[Option<usize>]) -> Vec<Block> {
    let is_highest = |u: usize| unknowns[u].slope.is_none() && !unknowns[u].is_input;
    let given: Vec<(usize, usize)> = (0..unknowns.len())
        .filter(|u| is_highest(*u) && !unknowns[*u].is_gone)
        .filter_map(|u| Some((u, taken[u]?)))
        .filter(|(_, r)| rows[*r].next.is_none())
        .collect();
    let mut place = vec![None; unknowns.len()];
    for (k, (u, _)) in given.iter().enumerate() {
        place[*u] = Some(k);
    }
    let needs = |r: usize| -> Vec<usize> {
        let all = rows[r].uses.iter();
        all.filter_map(|u| place[*u]).collect()
    };
    let to: Vec<Vec<usize>> = given.iter().map(|(_, r)| needs(*r)).collect();
    let n = given.len();
    let mut knots = Knots {
        to: &to,
        number: vec![0; n],
        low: vec![0; n],
        on: vec![false; n],
        stack: Vec::new(),
        next: 0,
        out: Vec::new(),
    };
    for v in 0..n {
        if knots.number[v] == 0 {
            knots.visit(v);
        }
    }
    let block = |own: Vec<usize>| Block {
        rows: own.iter().map(|k| given[*k].1).collect(),
        unknowns: own.iter().map(|k| given[*k].0).collect(),
    };
    knots.out.into_iter().map(block).collect()
}
