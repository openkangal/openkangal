// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds the nearest of many points: a tree that halves them along the
//! longest side of their box.

use glam::DVec3;

pub(crate) struct PointTree {
    /// In the order of the tree: the middle one of a range parts it.
    points: Vec<(DVec3, u32)>,
    /// The axis each range is parted along, at its middle.
    axis: Vec<u8>,
}

impl PointTree {
    pub fn new(points: &[DVec3]) -> PointTree {
        let mut points: Vec<(DVec3, u32)> = points
            .iter()
            .enumerate()
            .map(|(i, p)| (*p, i as u32))
            .collect();
        let mut axis = vec![0; points.len()];
        part(&mut points, &mut axis);
        PointTree { points, axis }
    }

    /// The nearest point and its distance; `None` without points.
    pub fn nearest(&self, p: DVec3) -> Option<(usize, f64)> {
        let mut best = (usize::MAX, f64::INFINITY);
        self.search(0..self.points.len(), p, &mut best);
        (best.0 != usize::MAX).then(|| (best.0, best.1.sqrt()))
    }

    /// Every point nearer than `radius`.
    pub fn within(&self, p: DVec3, radius: f64) -> Vec<usize> {
        let mut out = Vec::new();
        let limit = radius * radius;
        self.collect(0..self.points.len(), p, limit, &mut out);
        out
    }

    fn search(&self, range: std::ops::Range<usize>, p: DVec3, best: &mut (usize, f64)) {
        if range.is_empty() {
            return;
        }
        let mid = range.start + range.len() / 2;
        let (q, id) = self.points[mid];
        let d = q.distance_squared(p);
        if d < best.1 {
            *best = (id as usize, d);
        }
        let k = self.axis[mid] as usize;
        let off = p[k] - q[k];
        let (near, far) = if off < 0.0 {
            (range.start..mid, mid + 1..range.end)
        } else {
            (mid + 1..range.end, range.start..mid)
        };
        self.search(near, p, best);
        if off * off < best.1 {
            self.search(far, p, best);
        }
    }

    fn collect(&self, range: std::ops::Range<usize>, p: DVec3, limit: f64, out: &mut Vec<usize>) {
        if range.is_empty() {
            return;
        }
        let mid = range.start + range.len() / 2;
        let (q, id) = self.points[mid];
        if q.distance_squared(p) < limit {
            out.push(id as usize);
        }
        let k = self.axis[mid] as usize;
        let off = p[k] - q[k];
        if off < 0.0 || off * off < limit {
            self.collect(range.start..mid, p, limit, out);
        }
        if off >= 0.0 || off * off < limit {
            self.collect(mid + 1..range.end, p, limit, out);
        }
    }
}

fn part(points: &mut [(DVec3, u32)], axis: &mut [u8]) {
    if points.len() < 2 {
        return;
    }
    let (mut lo, mut hi) = (points[0].0, points[0].0);
    for (p, _) in points.iter() {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let size = hi - lo;
    let k = if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    };
    let mid = points.len() / 2;
    points.select_nth_unstable_by(mid, |a, b| a.0[k].total_cmp(&b.0[k]));
    axis[mid] = k as u8;
    let (left, right) = points.split_at_mut(mid);
    let (left_axis, right_axis) = axis.split_at_mut(mid);
    part(left, left_axis);
    part(&mut right[1..], &mut right_axis[1..]);
}

/// Of `points` those that keep their distance: a point nearer to one kept
/// before it than `gap` of it is left out. Gives their numbers.
pub(super) fn apart(points: &[DVec3], gap: impl Fn(DVec3) -> f64) -> Vec<usize> {
    let tree = PointTree::new(points);
    let mut gone = vec![false; points.len()];
    let mut kept = Vec::new();
    for (i, p) in points.iter().enumerate() {
        if gone[i] {
            continue;
        }
        kept.push(i);
        for j in tree.within(*p, gap(*p)) {
            gone[j] = true;
        }
    }
    kept
}

/// Small shifts that are the same in every run.
pub(super) struct Jitter(u64);

impl Jitter {
    pub fn new() -> Jitter {
        Jitter(0x2545_f491_4f6c_dd1d)
    }

    /// Between -1 and 1 along each axis.
    pub fn next(&mut self) -> DVec3 {
        let mut one = || {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        };
        DVec3::new(one(), one(), one())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tree_finds_what_a_search_of_all_finds() {
        let mut jitter = Jitter::new();
        let points: Vec<DVec3> = (0..500).map(|_| jitter.next()).collect();
        let tree = PointTree::new(&points);
        for _ in 0..200 {
            let p = jitter.next() * 1.3;
            let best = (0..points.len())
                .min_by(|a, b| points[*a].distance(p).total_cmp(&points[*b].distance(p)))
                .unwrap();
            let (found, d) = tree.nearest(p).unwrap();
            assert_eq!(found, best);
            assert!((d - points[best].distance(p)).abs() < 1e-12);
            let mut near = tree.within(p, 0.4);
            near.sort_unstable();
            let all: Vec<usize> = (0..points.len())
                .filter(|i| points[*i].distance_squared(p) < 0.4 * 0.4)
                .collect();
            assert_eq!(near, all);
        }
    }

    #[test]
    fn points_kept_apart_keep_their_distance() {
        let mut jitter = Jitter::new();
        let points: Vec<DVec3> = (0..400).map(|_| jitter.next()).collect();
        let kept = apart(&points, |_| 0.3);
        assert!(kept.len() > 20 && kept.len() < 400);
        for (n, i) in kept.iter().enumerate() {
            for j in &kept[..n] {
                assert!(points[*i].distance(points[*j]) >= 0.3);
            }
        }
    }
}
