// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which constraints cannot hold together (docs/design/solver.md §6, "Which
//! constraints clash"): smallest sets of them, one after the other, so that
//! two separate clashes in one connected piece are both found.

use crate::system::{sync, Options, System};

/// A set clashes only when the best point reached misses it by more than this
/// (mm or rad): a solve can also stop early without a clash.
const MISS: f64 = 1e-6;
/// From this many constraints on the search halves the list instead of
/// leaving them out one at a time.
const ONE_BY_ONE: usize = 60;
/// More clashes than this are not looked for.
const MOST: usize = 16;

impl System {
    /// Every smallest set of constraints (by tag) that cannot hold together,
    /// found one after the other: each is taken as solved by leaving out its
    /// youngest member, then the rest is tried again. Empty when nothing
    /// clashes. A higher tag is a younger constraint; the younger ones stay
    /// in a set when there is a choice.
    pub fn clashes(&self, options: &Options) -> Vec<Vec<u32>> {
        let all: Vec<usize> = (0..self.equations.len()).collect();
        self.plan(&all, options)
            .groups
            .iter()
            .flat_map(|g| {
                let own: Vec<usize> = g.equations.iter().chain(&g.equalities).copied().collect();
                self.clashes_among(&own, options)
            })
            .collect()
    }

    /// [`System::clashes`] of the equations of one connected piece.
    pub(crate) fn clashes_among(&self, equations: &[usize], options: &Options) -> Vec<Vec<u32>> {
        let mut rest: Vec<u32> = equations
            .iter()
            .filter(|&&i| !self.equations[i].is_soft())
            .map(|&i| self.equations[i].tag)
            .collect();
        rest.sort_unstable();
        rest.dedup();
        let search = Search {
            system: self,
            equations,
            options: Options {
                find_conflicts: false,
                diagnose: false,
                ..*options
            },
        };
        let mut out = Vec::new();
        while out.len() < MOST && !search.holds(&rest) {
            let clash = search.smallest(&rest);
            let Some(&youngest) = clash.last() else {
                break;
            };
            rest.retain(|t| *t != youngest);
            out.push(clash);
        }
        out
    }
}

/// Trials over the equations of one piece.
struct Search<'a> {
    system: &'a System,
    equations: &'a [usize],
    options: Options,
}

impl Search<'_> {
    /// Can the constraints `tags` hold together, from the values of now?
    fn holds(&self, tags: &[u32]) -> bool {
        let system = self.system;
        let chosen: Vec<usize> = self
            .equations
            .iter()
            .copied()
            .filter(|&i| !system.equations[i].is_soft() && tags.contains(&system.equations[i].tag))
            .collect();
        let plan = system.plan(&chosen, &self.options);
        let mut start = system.values().to_vec();
        sync(&plan.rep, &mut start);
        plan.groups.iter().all(|g| {
            if !g.clashes.is_empty() {
                return false;
            }
            let (x, ok, _) =
                system.iterate(&g.unknowns, &plan.rep, &g.equations, &start, &self.options);
            ok || system.hard_residual(&g.equations, &x) <= MISS
        })
    }

    /// A smallest clashing part of `tags` (in rising order), which clash.
    fn smallest(&self, tags: &[u32]) -> Vec<u32> {
        let mut set = tags.to_vec();
        if set.len() > ONE_BY_ONE {
            // The first of the list are kept by preference: the youngest.
            let young: Vec<u32> = set.iter().rev().copied().collect();
            let mut found = self.halves(&[], false, &young);
            found.sort_unstable();
            // The halving believes that a clash stays one when more is
            // added; a solve that stops early can deceive it.
            if !self.holds(&found) {
                set = found;
            }
        }
        // One at a time, the oldest first; what is needed stays.
        for tag in set.clone() {
            let without: Vec<u32> = set.iter().copied().filter(|t| *t != tag).collect();
            if !self.holds(&without) {
                set = without;
            }
        }
        set
    }

    /// The members of `tags` that clash with one another and with `kept`;
    /// `added`: something was put into `kept` since it was last tried.
    fn halves(&self, kept: &[u32], added: bool, tags: &[u32]) -> Vec<u32> {
        if added && !self.holds(kept) {
            return Vec::new();
        }
        if tags.len() <= 1 {
            return tags.to_vec();
        }
        let (one, other) = tags.split_at(tags.len() / 2);
        let from_other = self.halves(&[kept, one].concat(), true, other);
        let more = !from_other.is_empty();
        let mut found = self.halves(&[kept, &from_other].concat(), more, one);
        found.extend(from_other);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Affine, Equation, Kind, ParamId, Point};

    fn point(s: &mut System, x: f64, y: f64) -> Point {
        (s.param(x), s.param(y))
    }

    fn length(s: &mut System, a: Point, b: Point, d: f64, tag: u32) {
        let d = Affine::value(d);
        s.add(Equation::new(Kind::Distance { p: a, q: b, d }, tag));
    }

    /// `p = v`.
    fn at(s: &mut System, p: ParamId, v: f64, tag: u32) {
        let affine = Affine {
            terms: vec![(p, 1.0)],
            constant: -v,
        };
        s.add(Equation::new(Kind::Linear(affine), tag));
    }

    /// Two lines that share an end, each asked for two lengths. By hand: no
    /// single constraint left out helps, for the other line still clashes;
    /// the sets are {1, 2} and {3, 4}.
    #[test]
    fn two_clashes_in_one_piece_are_both_found() {
        let mut s = System::new();
        let a = point(&mut s, 0.0, 0.0);
        let b = point(&mut s, 10.0, 0.0);
        let c = point(&mut s, 10.0, 20.0);
        length(&mut s, a, b, 10.0, 1);
        length(&mut s, a, b, 12.0, 2);
        length(&mut s, b, c, 20.0, 3);
        length(&mut s, b, c, 25.0, 4);
        let options = Options::default();
        let mut sets = s.clashes(&options);
        sets.sort();
        assert_eq!(sets, vec![vec![1, 2], vec![3, 4]]);
        let report = s.solve(&options);
        assert!(!report.converged());
        assert_eq!(report.components.len(), 1, "one connected piece");
        assert_eq!(report.conflicting(), vec![1, 2, 3, 4]);
    }

    /// A triangle of 3, 4 and 8 cannot be; the place of a corner and the
    /// direction of a side have no part in it.
    #[test]
    fn only_the_needed_ones_stay() {
        let mut s = System::new();
        let a = point(&mut s, 0.0, 0.0);
        let b = point(&mut s, 3.0, 0.0);
        let c = point(&mut s, 3.0, 4.0);
        at(&mut s, a.0, 0.0, 1);
        at(&mut s, a.1, 0.0, 2);
        at(&mut s, b.1, 0.0, 3);
        length(&mut s, a, b, 3.0, 4);
        length(&mut s, b, c, 4.0, 5);
        length(&mut s, a, c, 8.0, 6);
        assert_eq!(s.clashes(&Options::default()), vec![vec![4, 5, 6]]);
    }

    #[test]
    fn a_long_chain_is_halved_to_the_same_answer() {
        let mut s = System::new();
        let mut before = point(&mut s, 0.0, 0.0);
        at(&mut s, before.0, 0.0, 1);
        at(&mut s, before.1, 0.0, 2);
        // 80 steps of 1 along x, each its own constraint.
        for k in 1..=80u32 {
            let next = point(&mut s, f64::from(k), 0.0);
            let along = Affine {
                terms: vec![(next.0, 1.0), (before.0, -1.0)],
                constant: -1.0,
            };
            s.add(Equation::new(Kind::Linear(along), 2 + k));
            before = next;
        }
        // The last point two ways: 80 is right, 81 is not.
        at(&mut s, before.0, 81.0, 90);
        at(&mut s, before.0, 80.0, 91);
        assert_eq!(
            s.clashes(&Options::default()),
            vec![vec![90, 91], {
                // Without the younger one the whole chain says 80.
                let mut chain = vec![1];
                chain.extend(3..=82);
                chain.push(90);
                chain
            }]
        );
    }

    #[test]
    fn what_holds_has_no_clash() {
        let mut s = System::new();
        let a = point(&mut s, 0.0, 0.0);
        let b = point(&mut s, 9.0, 0.0);
        length(&mut s, a, b, 10.0, 1);
        length(&mut s, a, b, 10.0, 2);
        assert!(s.clashes(&Options::default()).is_empty());
    }
}
