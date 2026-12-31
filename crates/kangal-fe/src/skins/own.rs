// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which facets of one body can come to touch each other.
//!
//! Facets near each other are most often neighbours, or the two sides of one
//! wall. A pair counts when
//! * its facets look at each other,
//! * the way from one to the other along the skin is longer than half a circle
//!   over the straight way, and leads over some facets: else a fillet would find
//!   itself, and
//! * it is not through the wall: a facet behind the other one is less deep than
//!   half the wall, and has come there from far away or lay in front without load.
//!
//! All of it is told from the shape without load and that of now, not from what
//! was found before, so the answer does not depend on the steps. Design:
//! `docs/design/mesh-connections.md`, "A body that touches itself".

use super::{Bounds, Facet, Grid};
use crate::coupling::vec3::{cross, dot, norm, sub, V3};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::f64::consts::FRAC_PI_2;

/// The largest cosine between the directions of two facets that look at each
/// other.
const FACING: f64 = -0.1;
/// Fewer facets than this lie between neighbours.
const RINGS: u32 = 3;
/// Deeper in each other than this part of a facet, or of the wall, a pair is not
/// one.
const DEEP: f64 = 0.5;
/// Parts of a facet below which a height is rounding.
const LEVEL: f64 = 1e-6;

/// The skin of a body, or a part of it, as it is without load.
#[derive(Clone, Debug)]
pub struct OwnSkin {
    facets: Vec<Facet>,
    /// By facet: those with a node in common.
    beside: Vec<Vec<u32>>,
    centres: Vec<V3>,
    normals: Vec<V3>,
    areas: Vec<f64>,
    /// By facet: how thick the wall under it is; walls thicker than the size of a
    /// facet count as that.
    thick: Vec<f64>,
    /// The mean side of a facet.
    size: f64,
}

/// The height of one facet over the other, seen half way between their
/// directions: on round faces it does not depend on how far they are beside each
/// other.
fn height(normals: [V3; 2], way: V3) -> f64 {
    dot(unit(sub(normals[0], normals[1])), way)
}

fn centre(t: [V3; 3]) -> V3 {
    [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0)
}

/// Twice the area, along the normal.
fn doubled([a, b, c]: [V3; 3]) -> V3 {
    cross(sub(b, a), sub(c, a))
}

fn unit(v: V3) -> V3 {
    let size = norm(v).max(f64::MIN_POSITIVE);
    v.map(|x| x / size)
}

/// How far along the skin a facet is from another one, in mm and in facets.
type Way = (f64, u32);

impl OwnSkin {
    /// `x`: the places of the nodes without load.
    pub fn new(facets: Vec<Facet>, x: &dyn Fn(u32) -> V3) -> OwnSkin {
        let mut at: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (i, f) in facets.iter().enumerate() {
            f.iter()
                .for_each(|n| at.entry(*n).or_default().push(i as u32));
        }
        let beside = |(i, f): (usize, &Facet)| {
            let mut out: Vec<u32> = f.iter().flat_map(|n| at[n].iter().copied()).collect();
            out.sort_unstable();
            out.dedup();
            out.retain(|j| *j != i as u32);
            out
        };
        let beside = facets.iter().enumerate().map(beside).collect();
        let places: Vec<[V3; 3]> = facets.iter().map(|f| f.map(x)).collect();
        let areas: Vec<f64> = places.iter().map(|t| 0.5 * norm(doubled(*t))).collect();
        let size = (2.3 * areas.iter().sum::<f64>() / facets.len().max(1) as f64).sqrt();
        let mut out = OwnSkin {
            beside,
            centres: places.iter().map(|t| centre(*t)).collect(),
            normals: places.iter().map(|t| unit(doubled(*t))).collect(),
            areas,
            thick: vec![size; facets.len()],
            size,
            facets,
        };
        out.thick = out.walls(x);
        out
    }

    fn walls(&self, x: &dyn Fn(u32) -> V3) -> Vec<f64> {
        let all = Bounds::of(self.centres.iter().copied()).grown(2.0 * self.size);
        let grid = Grid::new(&self.facets, x, 4.0 * self.size, 1.5 * self.size, &all);
        let of = |(f, from): (usize, &V3)| {
            let behind = grid.at(*from).filter_map(|g| {
                let g = g as usize;
                let normals = [self.normals[f], self.normals[g]];
                if dot(normals[0], normals[1]) > FACING {
                    return None;
                }
                let way = sub(self.centres[g], *from);
                let deep = -height(normals, way);
                let beside = (dot(way, way) - deep * deep).max(0.0).sqrt();
                (deep > LEVEL * self.size && beside <= self.size).then_some(deep)
            });
            behind.fold(self.size, f64::min)
        };
        self.centres.iter().enumerate().map(of).collect()
    }

    pub fn facets(&self) -> &[Facet] {
        &self.facets
    }

    /// The mean side of a facet without load.
    pub fn size(&self) -> f64 {
        self.size
    }

    /// The facets with a node in common with facet `f`.
    pub fn beside(&self, f: u32) -> &[u32] {
        &self.beside[f as usize]
    }

    /// The facets up to `limit` along the skin from facet `f`.
    fn around(&self, f: u32, limit: f64) -> BTreeMap<u32, Way> {
        let mut out = BTreeMap::new();
        // Ways rise from the top of the heap; as bits, since they are positive.
        let mut heap = BinaryHeap::from([Reverse((0u64, 0u32, f))]);
        while let Some(Reverse((way, rings, at))) = heap.pop() {
            let far = f64::from_bits(way);
            if out.contains_key(&at) {
                continue;
            }
            out.insert(at, (far, rings));
            for &next in self.beside(at) {
                let centres = [at, next].map(|i| self.centres[i as usize]);
                let far = far + norm(sub(centres[1], centres[0]));
                // The first rings belong to it however large the facets are.
                if (far <= limit || rings + 1 < RINGS) && !out.contains_key(&next) {
                    heap.push(Reverse((far.to_bits(), rings + 1, next)));
                }
            }
        }
        out
    }

    /// Pairs of facets up to `reach` apart that can touch, the lower number
    /// first, rising. `x`: the places of the nodes now.
    pub fn pairs(&self, x: &dyn Fn(u32) -> V3, reach: f64) -> Vec<[u32; 2]> {
        let places: Vec<[V3; 3]> = self.facets.iter().map(|f| f.map(x)).collect();
        let centres: Vec<V3> = places.iter().map(|t| centre(*t)).collect();
        let normals: Vec<V3> = places.iter().map(|t| unit(doubled(*t))).collect();
        let all = Bounds::of(places.iter().flatten().copied()).grown(self.size);
        // A centre stands for its facet.
        let wide = reach + self.size;
        let grid = Grid::new(&self.facets, x, self.size + 2.0 * wide, wide, &all);
        let around: RefCell<BTreeMap<u32, BTreeMap<u32, Way>>> = RefCell::default();
        let limit = FRAC_PI_2 * (reach + 2.0 * self.size);
        let is_far = |f: u32, g: u32, straight: f64| {
            let mut around = around.borrow_mut();
            let own = around.entry(f).or_insert_with(|| self.around(f, limit));
            (own.get(&g)).is_none_or(|(way, rings)| *rings >= RINGS && *way > FRAC_PI_2 * straight)
        };
        let mut out = Vec::new();
        for (f, &from) in centres.iter().enumerate() {
            for g in grid.at(from).filter(|g| *g as usize > f) {
                let other = g as usize;
                let both = [normals[f], normals[other]];
                if dot(both[0], both[1]) > FACING {
                    continue;
                }
                let way = sub(centres[other], from);
                let height = height(both, way);
                let straight = norm(way);
                let deepest = DEEP * self.thick[f].min(self.thick[other]);
                if height > reach
                    || height < -deepest
                    || straight > reach + 2.0 * self.size
                    || self.is_through(f, other, height, straight)
                {
                    continue;
                }
                if is_far(f as u32, g, straight) {
                    out.push([f as u32, g]);
                }
            }
        }
        out
    }

    /// Does the straight way of a pair go through the wall between them?
    fn is_through(&self, f: usize, g: usize, height: f64, straight: f64) -> bool {
        if height >= -LEVEL * self.size {
            return false;
        }
        let first = sub(self.centres[g], self.centres[f]);
        let both = [self.normals[f], self.normals[g]];
        // Without load they may not have looked at each other at all.
        let in_front =
            dot(both[0], both[1]) > FACING || self::height(both, first) >= -LEVEL * self.size;
        !in_front && norm(first) <= 2.0 * straight + self.size
    }

    /// The area of facet `f` without load.
    pub fn area(&self, f: u32) -> f64 {
        self.areas[f as usize]
    }

    /// How far parts of it that are not in [`OwnSkin::pairs`] of the reach
    /// `least` are apart at the least; looked for up to `most`.
    pub fn room(&self, x: &dyn Fn(u32) -> V3, least: f64, most: f64) -> f64 {
        let (mut sure, mut reach) = (least, least);
        while reach < most && self.pairs(x, reach).is_empty() {
            sure = reach;
            reach *= 2.0;
        }
        sure
    }

    /// Those of `pairs` whose way does not go through another wall: of several
    /// layers over a facet only the nearest counts.
    pub fn nearest_layers(&self, x: &dyn Fn(u32) -> V3, pairs: Vec<[u32; 2]>) -> Vec<[u32; 2]> {
        let place = |f: u32| self.facets[f as usize].map(x);
        let of = |f: u32, g: u32| {
            let [a, b] = [f, g].map(place);
            let normals = [a, b].map(|t| unit(doubled(t)));
            height(normals, sub(centre(b), centre(a))).abs()
        };
        let mut nearest: BTreeMap<u32, (f64, u32)> = BTreeMap::new();
        for &[f, g] in &pairs {
            let far = of(f, g);
            for (f, g) in [(f, g), (g, f)] {
                let best = nearest.entry(f).or_insert((far, g));
                if far < best.0 {
                    *best = (far, g);
                }
            }
        }
        let is_layer = |f: u32, g: u32| {
            let (_, best) = nearest[&f];
            let apart = norm(sub(centre(place(best)), centre(place(g))));
            best == g
                || self
                    .around(best, FRAC_PI_2 * apart + 2.0 * self.size)
                    .contains_key(&g)
        };
        let both = |p: &[u32; 2]| is_layer(p[0], p[1]) && is_layer(p[1], p[0]);
        pairs.into_iter().filter(both).collect()
    }
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
