// SPDX-License-Identifier: AGPL-3.0-or-later
//! Balloons in even rows round a view (docs/design/drawing-sheets.md,
//! "Balloons"): places at one distance from each other on the four sides of a
//! box round the view, and the nearest free one for each balloon. Balloons
//! change places while that makes the leaders shorter; two leaders that cross
//! always can, so in the end none do.

use glam::DVec2;

/// The places round the box `lo`-`hi`, `step` apart, those `free` says no to
/// left out; at least `needed` of them, in rows further out when one does not
/// do.
pub fn places(
    (lo, hi): (DVec2, DVec2),
    step: f64,
    needed: usize,
    free: impl Fn(DVec2) -> bool,
) -> Vec<DVec2> {
    let mut out = Vec::new();
    // Beyond some rows there is no more paper.
    for row in 0..8 {
        let off = DVec2::splat(step * f64::from(row));
        let (lo, hi) = (lo - off, hi + off);
        let along = |a: f64, b: f64| {
            // As many as fit, spread evenly from corner to corner.
            let n = ((b - a) / step + 1e-9).floor().max(1.0) as usize;
            let gap = (b - a) / n as f64;
            (0..n).map(move |i| a + gap * (i as f64 + 0.5))
        };
        let mut ring: Vec<DVec2> = Vec::new();
        ring.extend(along(lo.x, hi.x).map(|x| DVec2::new(x, hi.y)));
        ring.extend(along(lo.x, hi.x).map(|x| DVec2::new(x, lo.y)));
        ring.extend(along(lo.y, hi.y).map(|y| DVec2::new(lo.x, y)));
        ring.extend(along(lo.y, hi.y).map(|y| DVec2::new(hi.x, y)));
        out.extend(ring.into_iter().filter(|p| free(*p)));
        if out.len() >= needed {
            break;
        }
    }
    out
}

/// The place of each of `ends`, the points the leaders go to; `None`: there
/// are fewer places than leaders.
pub fn arranged(ends: &[DVec2], places: &[DVec2]) -> Option<Vec<usize>> {
    if places.len() < ends.len() {
        return None;
    }
    let long = |i: usize, p: usize| ends[i].distance(places[p]);
    let nearest = |i: usize, taken: &[bool]| {
        let free = (0..places.len()).filter(|&p| !taken[p]);
        free.min_by(|&a, &b| long(i, a).total_cmp(&long(i, b)))
    };
    let mut taken = vec![false; places.len()];
    // The one that is furthest from any place first: the others have more to
    // choose from.
    let mut order: Vec<(usize, f64)> = Vec::new();
    for i in 0..ends.len() {
        let p = nearest(i, &taken)?;
        order.push((i, long(i, p)));
    }
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut at = vec![0; ends.len()];
    for (i, _) in order {
        let p = nearest(i, &taken)?;
        taken[p] = true;
        at[i] = p;
    }
    // Every change makes the sum shorter, so this ends.
    loop {
        let mut changed = false;
        for i in 0..ends.len() {
            if let Some(p) = nearest(i, &taken) {
                if long(i, p) < long(i, at[i]) - 1e-9 {
                    taken[at[i]] = false;
                    taken[p] = true;
                    at[i] = p;
                    changed = true;
                }
            }
            for j in i + 1..ends.len() {
                let now = long(i, at[i]) + long(j, at[j]);
                if long(i, at[j]) + long(j, at[i]) < now - 1e-9 {
                    at.swap(i, j);
                    changed = true;
                }
            }
        }
        if !changed {
            return Some(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look thrown, the same each time.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64
        }
    }

    fn cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
        let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
        side(a, b, c) * side(a, b, d) < -1e-9 && side(c, d, a) * side(c, d, b) < -1e-9
    }

    #[test]
    fn no_two_leaders_cross() {
        let around = (DVec2::splat(-15.0), DVec2::new(115.0, 75.0));
        let free = places(around, 15.0, 12, |_| true);
        assert_eq!(free.len(), 28);
        let mut dice = Dice(7);
        for _ in 0..200 {
            let ends: Vec<DVec2> = (0..12)
                .map(|_| DVec2::new(100.0 * dice.next(), 60.0 * dice.next()))
                .collect();
            let at = arranged(&ends, &free).unwrap();
            let mut once = at.clone();
            once.sort_unstable();
            once.dedup();
            assert_eq!(once.len(), 12, "one place each");
            for i in 0..12 {
                for j in 0..i {
                    let (p, q) = (free[at[i]], free[at[j]]);
                    assert!(!cross(ends[i], p, ends[j], q));
                }
            }
        }
    }

    #[test]
    fn a_second_row_is_taken_when_the_first_is_full() {
        let around = (DVec2::ZERO, DVec2::splat(10.0));
        assert_eq!(places(around, 10.0, 4, |_| true).len(), 4);
        assert!(places(around, 10.0, 5, |_| true).len() > 4);
        assert_eq!(arranged(&[DVec2::ZERO; 3], &[DVec2::ZERO; 2]), None);
    }
}
