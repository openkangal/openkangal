// SPDX-License-Identifier: AGPL-3.0-or-later
//! An order of taking apart, found from what stands in the way of what
//! (docs/design/taking-apart.md, "The order"). Of the parts that are free the
//! one goes first that is out of its neighbours soonest; it then goes along
//! with the neighbour that moves furthest. Where no part is free by itself, the
//! smallest set that nothing outside it holds goes as one and is opened after.
//!
//! Only straight ways are tried.

use super::blocks::{blocks, touch, Piece};
use super::Step;
use crate::clash::thread::{on_part, rings_of, Ring};
use crate::clash::Threads;
use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::parallel;
use std::collections::{BTreeMap, BTreeSet};

/// The most parts that are looked at together.
pub const MOST_PARTS: usize = 300;
/// What touching parts may overlap by, mm: the band of a clash check.
pub const BAND: f64 = 2.0 * crate::clash::DEFAULT_SAG;
/// The gap left between parts, of the largest size of the product.
pub const GAP: f64 = 0.1;

/// A part and how it is in the way of the others.
pub struct Part {
    pub id: ComponentId,
    pub piece: Piece,
    /// It never moves.
    pub fixed: bool,
}

/// An order, and the parts that hold each other when it ends before all are
/// off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub steps: Vec<Step>,
    pub with: BTreeMap<ComponentId, ComponentId>,
    pub locked: Vec<ComponentId>,
}

/// Why there is no order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooMany,
    Nothing,
    Stopped,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Refusal::TooMany => "err_apart_too_many",
            Refusal::Nothing => "err_apart_nothing",
            Refusal::Stopped => "err_apart_stopped",
        }
    }
}

struct Scene<'a> {
    parts: &'a [Part],
    ways: Vec<DVec3>,
    /// `blocked[way][p]`: the parts in the way of `p`.
    blocked: Vec<Vec<BTreeSet<usize>>>,
    touching: Vec<BTreeSet<usize>>,
    gap: f64,
}

/// The order of `parts`, `gap` between them (`None`: a tenth of the size of
/// the whole). `solids`: the bodies of the parts, for the rings of `threads`.
pub fn find(
    parts: &[Part],
    shapes: &[crate::build::Shape],
    threads: &Threads,
    gap: Option<f64>,
) -> Result<Order, Refusal> {
    if parts.len() > MOST_PARTS {
        return Err(Refusal::TooMany);
    }
    if parts.len() < 2 {
        return Err(Refusal::Nothing);
    }
    let whole = parts.iter().fold(None, |b: Option<(DVec3, DVec3)>, p| {
        let own = (p.piece.lo, p.piece.hi);
        Some(b.map_or(own, |b| (b.0.min(own.0), b.1.max(own.1))))
    });
    let size = whole.map_or(0.0, |(lo, hi)| (hi - lo).max_element());
    let ways = ways(parts, threads);
    let n = parts.len();
    let pairs: Vec<(usize, usize)> = (0..n)
        .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
        .collect();
    let found = parallel::map(pairs.len(), |k| {
        if kangal_kernel::interrupt::stopped() {
            return None;
        }
        let (i, j) = pairs[k];
        let (p, q) = (&parts[i], &parts[j]);
        let near = touch(&p.piece, &q.piece, BAND);
        let rings: Vec<Ring> = match near {
            true => rings_of(shapes, threads, p.id, q.id),
            false => Vec::new(),
        };
        let of = |d: &DVec3| {
            [
                blocks(&p.piece, &q.piece, *d, BAND, &rings),
                blocks(&q.piece, &p.piece, *d, BAND, &rings),
            ]
        };
        Some((near, ways.iter().map(of).collect::<Vec<_>>()))
    });
    let mut scene = Scene {
        parts,
        blocked: vec![vec![BTreeSet::new(); n]; ways.len()],
        touching: vec![BTreeSet::new(); n],
        ways,
        gap: gap.unwrap_or(GAP * size),
    };
    for (&(i, j), found) in pairs.iter().zip(found) {
        let (near, by_way) = found.ok_or(Refusal::Stopped)?;
        if near {
            scene.touching[i].insert(j);
            scene.touching[j].insert(i);
        }
        for (w, [ij, ji]) in by_way.into_iter().enumerate() {
            if ij {
                scene.blocked[w][i].insert(j);
            }
            if ji {
                scene.blocked[w][j].insert(i);
            }
        }
    }
    let mut out = Order::default();
    let all: BTreeSet<usize> = (0..n).collect();
    let mut neighbours = BTreeMap::new();
    scene.open(&all, &scene.held(&all), &mut out, &mut neighbours);
    out.with = scene.links(&out.steps, neighbours);
    Ok(out)
}

/// The axes of the product, both ways, and those of the threads.
fn ways(parts: &[Part], threads: &Threads) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    let axes = [DVec3::Z, DVec3::X, DVec3::Y];
    let own = parts.iter().flat_map(|p| on_part(threads, p.id));
    let own = own.filter_map(|t| t.axis.try_normalize());
    for d in axes.into_iter().chain(own) {
        for d in [d, -d] {
            if !out.iter().any(|o| o.dot(d) > 1.0 - 1e-9) {
                out.push(d);
            }
        }
    }
    out
}

impl Scene<'_> {
    /// The parts of `set` that stay: the fixed ones, else the largest.
    fn held(&self, set: &BTreeSet<usize>) -> BTreeSet<usize> {
        let fixed: BTreeSet<usize> = (set.iter().copied())
            .filter(|&i| self.parts[i].fixed)
            .collect();
        if !fixed.is_empty() {
            return fixed;
        }
        let volume = |i: usize| {
            let tris = self.parts[i].piece.tris.iter();
            tris.map(|t| t[0].dot(t[1].cross(t[2])) / 6.0).sum::<f64>()
        };
        let largest = set.iter().copied();
        let largest = largest.max_by(|a, b| volume(*a).total_cmp(&volume(*b)));
        largest.into_iter().collect()
    }

    /// How far the parts `set` go along way `w` until their box is out of the
    /// boxes of those of `rest` they touch.
    fn out_of(&self, set: &BTreeSet<usize>, rest: &BTreeSet<usize>, w: usize) -> f64 {
        let d = self.ways[w];
        let span = |i: usize| self.parts[i].piece.span(d);
        let begins = set
            .iter()
            .map(|&i| span(i)[0])
            .fold(f64::INFINITY, f64::min);
        let ends = self.beside(set, rest).into_iter().map(|i| span(i)[1]);
        let ends = ends.fold(f64::NEG_INFINITY, f64::max);
        (ends - begins).max(0.0) + self.gap
    }

    fn beside(&self, set: &BTreeSet<usize>, rest: &BTreeSet<usize>) -> BTreeSet<usize> {
        let all = set.iter().flat_map(|&i| &self.touching[i]).copied();
        all.filter(|i| rest.contains(i) && !set.contains(i))
            .collect()
    }

    /// All that has to go with `p` along way `w`: what blocks it, what blocks
    /// that, and so on.
    fn reach(&self, p: usize, w: usize, among: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut out = BTreeSet::from([p]);
        let mut open = vec![p];
        while let Some(i) = open.pop() {
            for &j in self.blocked[w][i].intersection(among) {
                if out.insert(j) {
                    open.push(j);
                }
            }
        }
        out
    }

    /// Takes the parts `set` apart down to `held`. `neighbours`: whom each part
    /// touched when it left.
    fn open(
        &self,
        set: &BTreeSet<usize>,
        held: &BTreeSet<usize>,
        out: &mut Order,
        neighbours: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) {
        let mut left = set.clone();
        while left.len() > held.len() {
            // The least of: how many parts, how far, the way, the part.
            let mut best: Option<(usize, f64, BTreeSet<usize>, usize)> = None;
            for w in 0..self.ways.len() {
                for &p in left.difference(held) {
                    let group = self.reach(p, w, &left);
                    if group.intersection(held).next().is_some() {
                        continue;
                    }
                    let far = self.out_of(&group, &left, w);
                    let sooner = best.as_ref().is_none_or(|b| {
                        group.len() < b.0 || (group.len() == b.0 && far < b.1 - 1e-9)
                    });
                    if sooner {
                        best = Some((group.len(), far, group, w));
                    }
                }
            }
            let Some((_, far, group, w)) = best else {
                let locked = left.difference(held).map(|&i| self.parts[i].id);
                out.locked.extend(locked);
                return;
            };
            out.steps.push(Step {
                parts: group.iter().map(|&i| self.parts[i].id).collect(),
                along: self.ways[w].to_array(),
                by: far,
                seconds: 1.0,
                turn: None,
            });
            for i in &group {
                left.remove(i);
            }
            if group.len() == 1 {
                for &i in &group {
                    neighbours.insert(i, self.beside(&group, &left));
                }
                continue;
            }
            // The one that stays of the group goes with what the group
            // touched, the others with it.
            let stays = self.held(&group);
            let beside = self.beside(&group, &left);
            for &i in &stays {
                neighbours.insert(i, beside.clone());
            }
            self.open(&group, &stays, out, neighbours);
            for &i in &group {
                // One that is locked in, or touched none when it left.
                if neighbours.get(&i).is_none_or(BTreeSet::is_empty) {
                    neighbours.insert(i, stays.clone());
                }
            }
        }
    }

    /// Each part goes with the one of its neighbours that moves furthest. A
    /// neighbour left later, so the last ones are settled first.
    fn links(
        &self,
        steps: &[Step],
        neighbours: BTreeMap<usize, BTreeSet<usize>>,
    ) -> BTreeMap<ComponentId, ComponentId> {
        let own = |i: usize| -> f64 {
            let id = self.parts[i].id;
            let mine = steps.iter().filter(|s| s.parts.contains(&id));
            mine.map(|s| s.by).sum()
        };
        let last = |i: &usize| {
            let id = self.parts[*i].id;
            steps.iter().rposition(|s| s.parts.contains(&id))
        };
        let mut order: Vec<usize> = neighbours.keys().copied().collect();
        order.sort_by_key(|i| std::cmp::Reverse(last(i)));
        let mut far: BTreeMap<usize, f64> = BTreeMap::new();
        let mut out = BTreeMap::new();
        for i in order {
            let of = |j: &usize| far.get(j).copied().unwrap_or(0.0);
            // The first of those that move as far, none that stays.
            let best = (neighbours[&i].iter())
                .filter(|j| **j != i && of(j) > 0.0)
                .fold(None, |b: Option<usize>, j| match b {
                    Some(b) if of(&b) >= of(j) => Some(b),
                    _ => Some(*j),
                });
            let along = best.map_or(0.0, |j| of(&j));
            if let Some(j) = best {
                out.insert(self.parts[i].id, self.parts[j].id);
            }
            far.insert(i, own(i) + along);
        }
        out
    }
}
