// SPDX-License-Identifier: AGPL-3.0-or-later
//! A search tree over boxes: which boxes hold a point, which item is nearest.

use glam::DVec3;

/// An axis-parallel box.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = DVec3>) -> Bounds {
        let empty = Bounds {
            lo: DVec3::INFINITY,
            hi: DVec3::NEG_INFINITY,
        };
        points.into_iter().fold(empty, |b, p| Bounds {
            lo: b.lo.min(p),
            hi: b.hi.max(p),
        })
    }

    pub fn size(&self) -> f64 {
        (self.hi - self.lo).length()
    }

    /// Distance from `p` to the box, zero inside.
    fn distance(&self, p: DVec3) -> f64 {
        p.distance(p.clamp(self.lo, self.hi))
    }
}

#[derive(Debug)]
struct Branch {
    bounds: Bounds,
    first: usize,
    count: usize,
    /// The two halves, or none for a leaf.
    halves: Option<[usize; 2]>,
}

const LEAF: usize = 6;

/// Boxes sorted into halves of equal count.
#[derive(Debug)]
pub(crate) struct Tree {
    boxes: Vec<Bounds>,
    items: Vec<u32>,
    branches: Vec<Branch>,
}

impl Tree {
    pub fn new(boxes: Vec<Bounds>) -> Tree {
        let mut tree = Tree {
            items: (0..boxes.len() as u32).collect(),
            boxes,
            branches: Vec::new(),
        };
        if !tree.boxes.is_empty() {
            tree.grow(0, tree.boxes.len());
        }
        tree
    }

    fn grow(&mut self, first: usize, count: usize) -> usize {
        let boxes = &self.boxes;
        let items = &mut self.items[first..first + count];
        let bounds = Bounds::of(items.iter().flat_map(|&i| {
            let b = boxes[i as usize];
            [b.lo, b.hi]
        }));
        let place = self.branches.len();
        self.branches.push(Branch {
            bounds,
            first,
            count,
            halves: None,
        });
        if count > LEAF {
            let axis = (bounds.hi - bounds.lo).max_position();
            let centre = |i: u32| boxes[i as usize].lo[axis] + boxes[i as usize].hi[axis];
            items.select_nth_unstable_by(count / 2, |&a, &b| {
                centre(a).total_cmp(&centre(b)).then(a.cmp(&b))
            });
            let left = self.grow(first, count / 2);
            let right = self.grow(first + count / 2, count - count / 2);
            self.branches[place].halves = Some([left, right]);
        }
        place
    }

    /// Items whose box comes within `reach` of `p`, in rising order.
    pub fn around(&self, p: DVec3, reach: f64) -> Vec<u32> {
        let mut found = Vec::new();
        let mut open = vec![0];
        while let Some(branch) = open.pop().and_then(|i| self.branches.get(i)) {
            if branch.bounds.distance(p) > reach {
                continue;
            }
            match branch.halves {
                Some(halves) => open.extend(halves),
                None => found.extend(
                    self.items[branch.first..branch.first + branch.count]
                        .iter()
                        .filter(|&&i| self.boxes[i as usize].distance(p) <= reach),
                ),
            }
        }
        found.sort_unstable();
        found
    }

    /// The item with the smallest `measure` no larger than `reach`, and what
    /// `measure` returned with it. The distance to an item must not be below
    /// the distance to its box.
    pub fn nearest<T>(
        &self,
        p: DVec3,
        reach: f64,
        mut measure: impl FnMut(u32) -> (f64, T),
    ) -> Option<(u32, f64, T)> {
        let mut best: Option<(u32, f64, T)> = None;
        let mut open = vec![0];
        while let Some(branch) = open.pop().and_then(|i| self.branches.get(i)) {
            let limit = best.as_ref().map_or(reach, |b| b.1);
            if branch.bounds.distance(p) > limit {
                continue;
            }
            if let Some(mut halves) = branch.halves {
                // The nearer half is looked at first, so it goes on last.
                halves.sort_by(|&a, &b| {
                    let far = |i: usize| self.branches[i].bounds.distance(p);
                    far(b).total_cmp(&far(a))
                });
                open.extend(halves);
                continue;
            }
            for &i in &self.items[branch.first..branch.first + branch.count] {
                let limit = best.as_ref().map_or(reach, |b| b.1);
                if self.boxes[i as usize].distance(p) > limit {
                    continue;
                }
                let (distance, extra) = measure(i);
                let better = match &best {
                    None => distance <= reach,
                    Some(b) => distance < b.1 || (distance == b.1 && i < b.0),
                };
                if better {
                    best = Some((i, distance, extra));
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small boxes scattered by a fixed rule, against looking at every one.
    #[test]
    fn agrees_with_looking_at_every_box() {
        let boxes: Vec<Bounds> = (0..500u32)
            .map(|i| {
                let c = DVec3::new(
                    f64::from(i * 37 % 101),
                    f64::from(i * 53 % 97),
                    f64::from(i * 71 % 89),
                );
                Bounds::of([c, c + DVec3::new(3.0, 5.0, 4.0)])
            })
            .collect();
        let tree = Tree::new(boxes.clone());
        for i in 0..60u32 {
            let p = DVec3::new(
                f64::from(i * 17 % 103),
                f64::from(i * 29 % 107),
                f64::from(i * 41 % 91),
            );
            let every: Vec<u32> = (0..500)
                .filter(|&k| boxes[k as usize].distance(p) <= 1.0)
                .collect();
            assert_eq!(tree.around(p, 1.0), every);
            let shortest = boxes.iter().map(|b| b.distance(p)).fold(1e9, f64::min);
            let (_, distance, ()) = tree
                .nearest(p, 1e9, |k| (boxes[k as usize].distance(p), ()))
                .unwrap();
            assert_eq!(distance, shortest);
        }
        assert!(Tree::new(Vec::new()).around(DVec3::ZERO, 1.0).is_empty());
    }
}
