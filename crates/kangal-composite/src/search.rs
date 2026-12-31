// SPDX-License-Identifier: AGPL-3.0-or-later
//! An order of layers that keeps the rules, looked for when the quick one of
//! [`arrange`] breaks one (docs/design/composites.md, "From numbers to an
//! order").
//!
//! What the numbers alone decide (balance, shares) no order changes: those
//! rules are left to [`Rules::check`].

use crate::error::CompositeError;
use crate::laminate::Laminate;
use crate::material::{Kind, PlyMaterial};
use crate::order::{arrange, Count};
use crate::rules::Rules;
use crate::stack::{between, direction, same_direction, Layer, Stack, SAME_ANGLE};

/// Layers put down before the search gives up.
pub const TRIES: usize = 200_000;

/// A rule about the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Symmetric,
    Together,
    Outer45,
    Neighbours,
}

impl Rule {
    pub const ALL: [Rule; 4] = [
        Rule::Symmetric,
        Rule::Together,
        Rule::Outer45,
        Rule::Neighbours,
    ];

    fn without(self, rules: &Rules) -> Rules {
        let mut out = *rules;
        match self {
            Rule::Symmetric => out.symmetric = false,
            Rule::Together => out.together = None,
            Rule::Outer45 => out.outer_45 = false,
            Rule::Neighbours => out.neighbours = None,
        }
        out
    }

    fn is_on(self, rules: &Rules) -> bool {
        self.without(rules) != *rules
    }
}

/// Why there is no order.
#[derive(Clone, Debug, PartialEq)]
pub enum NoOrder {
    /// Odd numbers in these directions: only one layer can lie in the middle.
    Odd(Vec<f64>),
    /// Without any one of these rules there is an order; empty: more than one
    /// of them would have to go.
    Rules(Vec<Rule>),
    /// The search was given up.
    TooMany,
}

enum Found {
    Order(Stack),
    None,
    GivenUp,
}

struct Search<'a> {
    kinds: Vec<Layer>,
    whole: Vec<usize>,
    left: Vec<usize>,
    /// Lies in the middle, once.
    middle: Option<Layer>,
    laid: Vec<usize>,
    rules: &'a Rules,
    materials: &'a [PlyMaterial],
    tries: usize,
    mirrored: bool,
}

impl Search<'_> {
    fn is_fibre(&self, layer: &Layer) -> bool {
        matches!(
            self.materials[layer.material].kind,
            Kind::OneDirection | Kind::Fabric
        )
    }

    /// Does a rule that looks only outwards break when `n` comes next?
    fn breaks(&self, n: usize) -> bool {
        let next = &self.kinds[n];
        if !self.is_fibre(next) {
            return false;
        }
        let Some(last) = self.laid.last() else {
            return self.rules.outer_45 && !same_direction(next.angle.abs(), 45.0);
        };
        let row = self.laid.iter().rev().take_while(|k| **k == n).count();
        let long = self.rules.together.is_some_and(|most| row + 1 > most);
        let apart = between(self.kinds[*last].angle, next.angle);
        let far = self.rules.neighbours.is_some_and(|m| {
            let both = [last, &n].map(|k| self.materials[self.kinds[*k].material].kind);
            both == [Kind::OneDirection; 2] && apart > m + SAME_ANGLE
        });
        long || far
    }

    fn whole_stack(&self) -> Stack {
        let lower: Vec<Layer> = self.laid.iter().map(|n| self.kinds[*n]).collect();
        let mut all = lower.clone();
        all.extend(self.middle);
        if self.mirrored {
            all.extend(lower.iter().rev());
        }
        Stack::new(all)
    }

    fn go(&mut self) -> Result<Found, CompositeError> {
        if self.left.iter().all(|l| *l == 0) {
            let stack = self.whole_stack();
            let own = Rules {
                balanced: false,
                least_share: None,
                largest_share: None,
                ..*self.rules
            };
            let kept = own.check(&Laminate::new(&stack, self.materials)?)?;
            return Ok(match kept.is_empty() {
                true => Found::Order(stack),
                false => Found::None,
            });
        }
        // The largest share that still waits first, the one just laid last.
        let mut next: Vec<usize> = (0..self.left.len()).filter(|n| self.left[*n] > 0).collect();
        let last = self.laid.last().copied();
        let rank = |n: &usize| {
            let waits = self.left[*n] as f64 / self.whole[*n] as f64;
            (Some(*n) == last, -waits)
        };
        next.sort_by(|a, b| {
            let (a, b) = (rank(a), rank(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        for n in next {
            if self.breaks(n) {
                continue;
            }
            self.tries += 1;
            if self.tries > TRIES {
                return Ok(Found::GivenUp);
            }
            self.laid.push(n);
            self.left[n] -= 1;
            let found = self.go()?;
            self.laid.pop();
            self.left[n] += 1;
            if !matches!(found, Found::None) {
                return Ok(found);
            }
        }
        Ok(Found::None)
    }
}

fn search(
    counts: &[Count],
    materials: &[PlyMaterial],
    rules: &Rules,
) -> Result<Found, CompositeError> {
    let per = if rules.symmetric { 2 } else { 1 };
    let layer = |c: &Count| Layer::new(c.material, direction(c.angle));
    let middle = counts.iter().find(|c| c.layers % per == 1).map(layer);
    let (kinds, whole): (Vec<Layer>, Vec<usize>) =
        (counts.iter().map(|c| (layer(c), c.layers / per))).unzip();
    let mut own = Search {
        kinds,
        left: whole.clone(),
        whole,
        middle,
        laid: Vec::new(),
        rules,
        materials,
        tries: 0,
        mirrored: rules.symmetric,
    };
    own.go()
}

/// The layers of `counts` in an order that keeps the rules about the order:
/// that of [`arrange`] when it does, else one that is looked for from the
/// outside in.
pub fn ordered(
    counts: &[Count],
    materials: &[PlyMaterial],
    rules: &Rules,
) -> Result<Result<Stack, NoOrder>, CompositeError> {
    let quick = arrange(counts);
    // Refuses a material that is not there before the search asks for it.
    let laminate = Laminate::new(&quick, materials)?;
    let by_order = Rules {
        balanced: false,
        least_share: None,
        largest_share: None,
        ..*rules
    };
    if by_order.check(&laminate)?.is_empty() {
        return Ok(Ok(quick));
    }
    if rules.symmetric {
        let odd = counts.iter().filter(|c| c.layers % 2 == 1);
        let odd: Vec<f64> = odd.map(|c| direction(c.angle)).collect();
        if odd.len() > 1 {
            return Ok(Err(NoOrder::Odd(odd)));
        }
    }
    match search(counts, materials, &by_order)? {
        Found::Order(stack) => return Ok(Ok(stack)),
        Found::GivenUp => return Ok(Err(NoOrder::TooMany)),
        Found::None => {}
    }
    let mut to_blame = Vec::new();
    for rule in Rule::ALL.into_iter().filter(|r| r.is_on(&by_order)) {
        if let Found::Order(_) = search(counts, materials, &rule.without(&by_order))? {
            to_blame.push(rule);
        }
    }
    Ok(Err(NoOrder::Rules(to_blame)))
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
