// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces of a skin in groups that lie together, halved again and again,
//! and the pairs of groups that are far enough apart for a short sum to say
//! what one does to the other. Design: `docs/design/sound.md`, "Large skins".

use super::Skin;
use kangal_field::vec3::{norm, V3};
use std::ops::Range;

/// Groups are not halved below this size.
const LEAF: usize = 48;

pub(super) struct Cluster {
    /// Places in [`Tree::order`].
    pub own: Range<usize>,
    low: V3,
    high: V3,
    halves: Option<[usize; 2]>,
}

pub(super) struct Tree {
    /// The number of the piece in each place.
    pub order: Vec<usize>,
    pub clusters: Vec<Cluster>,
}

/// What the second cluster does to the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub to: usize,
    pub from: usize,
    pub is_far: bool,
}

impl Tree {
    pub(super) fn of(skin: &Skin) -> Tree {
        let count = skin.pieces.len();
        let mut tree = Tree {
            order: (0..count).collect(),
            clusters: Vec::with_capacity(4 * count.div_ceil(LEAF)),
        };
        tree.add(skin, 0..count);
        tree
    }

    fn add(&mut self, skin: &Skin, own: Range<usize>) -> usize {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in &self.order[own.clone()] {
            for corner in skin.pieces[*i].corners {
                for k in 0..3 {
                    low[k] = low[k].min(corner[k]);
                    high[k] = high[k].max(corner[k]);
                }
            }
        }
        let at = self.clusters.len();
        self.clusters.push(Cluster {
            own: own.clone(),
            low,
            high,
            halves: None,
        });
        if own.len() > LEAF {
            let long = |a: &usize, b: &usize| (high[*a] - low[*a]).total_cmp(&(high[*b] - low[*b]));
            let axis = (0..3).max_by(long).unwrap_or(0);
            let middle = own.len() / 2;
            let along = |i: &usize| skin.pieces[*i].centre[axis];
            self.order[own.clone()]
                .select_nth_unstable_by(middle, |a, b| along(a).total_cmp(&along(b)));
            let between = own.start + middle;
            let first = self.add(skin, own.start..between);
            let second = self.add(skin, between..own.end);
            self.clusters[at].halves = Some([first, second]);
        }
        at
    }

    /// All pairs that together say what every piece does to every other one.
    pub(super) fn pairs(&self, skin: &Skin) -> Vec<Pair> {
        let mut out = Vec::new();
        self.split(skin, 0, 0, &mut out);
        out
    }

    fn split(&self, skin: &Skin, to: usize, from: usize, out: &mut Vec<Pair>) {
        let (a, b) = (&self.clusters[to], &self.clusters[from]);
        let is_far = a.size().min(b.size()) <= self.apart(skin, a, b);
        let halved = if is_far {
            [None; 2]
        } else {
            [a.halves, b.halves]
        };
        match halved {
            [None, None] => out.push(Pair { to, from, is_far }),
            [Some(to), None] => to.iter().for_each(|t| self.split(skin, *t, from, out)),
            [None, Some(from)] => from.iter().for_each(|f| self.split(skin, to, *f, out)),
            [Some(to), Some(from)] => {
                for t in to {
                    from.iter().for_each(|f| self.split(skin, t, *f, out));
                }
            }
        }
    }

    /// The least distance of the boxes, also of the image in the floor.
    fn apart(&self, skin: &Skin, a: &Cluster, b: &Cluster) -> f64 {
        let straight = between((a.low, a.high), (b.low, b.high));
        let Some((plane, _)) = &skin.mirror else {
            return straight;
        };
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for corner in 0..8 {
            let at = |k: usize| {
                if corner >> k & 1 == 0 {
                    b.low[k]
                } else {
                    b.high[k]
                }
            };
            let image = plane.image([at(0), at(1), at(2)]);
            for k in 0..3 {
                low[k] = low[k].min(image[k]);
                high[k] = high[k].max(image[k]);
            }
        }
        straight.min(between((a.low, a.high), (low, high)))
    }
}

impl Cluster {
    fn size(&self) -> f64 {
        norm([0, 1, 2].map(|k| self.high[k] - self.low[k]))
    }

    pub(super) fn is_leaf(&self) -> bool {
        self.halves.is_none()
    }
}

/// The least distance of two boxes.
fn between(a: (V3, V3), b: (V3, V3)) -> f64 {
    norm([0, 1, 2].map(|k| (b.0[k] - a.1[k]).max(a.0[k] - b.1[k]).max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radiation::{ball, Around};

    #[test]
    fn every_pair_of_pieces_comes_once() {
        let floor = Around::Plane {
            point: [0.0, 0.0, -1.2],
            normal: [0.0, 0.0, 1.0],
            hard: true,
        };
        for around in [Around::Free, floor] {
            let skin = Skin::of(&ball([0.0; 3], 1.0, 3), around).unwrap();
            let n = skin.pieces.len();
            let tree = Tree::of(&skin);
            let mut seen = vec![0; n * n];
            let pairs = tree.pairs(&skin);
            for p in &pairs {
                for i in tree.clusters[p.to].own.clone() {
                    for j in tree.clusters[p.from].own.clone() {
                        seen[tree.order[i] * n + tree.order[j]] += 1;
                    }
                }
            }
            assert!(seen.iter().all(|s| *s == 1));
            assert!(pairs.iter().any(|p| p.is_far));
        }
    }
}
