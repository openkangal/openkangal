// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smaller triangles, so that pressure and wear are told place by place: a
//! flat side of a part is often drawn with two.

use glam::DVec3;
use std::collections::HashMap;

/// The triangles divided until no side is longer than `side`, and for each new
/// one the number of that it comes from; those of one stay together. No more
/// than about `most` are made: then `side` grows. A side two triangles share
/// is divided in the same places for both.
pub fn refined(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    side: f64,
    most: usize,
) -> (Vec<DVec3>, Vec<[u32; 3]>, Vec<u32>) {
    let mut side = side;
    // Counted first: cheap beside making them.
    while side > 0.0 && counted(points, triangles, side, most) > most {
        side *= 1.4;
    }
    let mut points = points.to_vec();
    let mut middles: HashMap<[u32; 2], u32> = HashMap::new();
    let (mut out, mut from) = (Vec::new(), Vec::new());
    let mut open = Vec::new();
    for (i, t) in triangles.iter().enumerate() {
        open.push(*t);
        while let Some(t) = open.pop() {
            let corners = t.map(|n| points[n as usize]);
            let Some(k) = longest(corners, side) else {
                out.push(t);
                from.push(i as u32);
                continue;
            };
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let middle = *middles.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                points.push(0.5 * (points[a as usize] + points[b as usize]));
                points.len() as u32 - 1
            });
            open.push([middle, b, c]);
            open.push([a, middle, c]);
        }
    }
    (points, out, from)
}

/// Which side is the longest one, when it is longer than `side`.
fn longest(t: [DVec3; 3], side: f64) -> Option<usize> {
    let long = [0, 1, 2].map(|k| t[k].distance_squared(t[(k + 1) % 3]));
    let k = (0..3).fold(0, |m, k| if long[k] > long[m] { k } else { m });
    (side > 0.0 && long[k] > side * side).then_some(k)
}

/// How many it would make, up to a little more than `most`.
fn counted(points: &[DVec3], triangles: &[[u32; 3]], side: f64, most: usize) -> usize {
    let mut open: Vec<[DVec3; 3]> = Vec::new();
    let mut count = 0;
    for t in triangles {
        open.push(t.map(|n| points[n as usize]));
        while let Some(t) = open.pop() {
            match longest(t, side) {
                None => count += 1,
                Some(k) => {
                    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let middle = 0.5 * (a + b);
                    open.push([middle, b, c]);
                    open.push([a, middle, c]);
                }
            }
            if count > most {
                return count;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_stays_and_the_sides_are_short() {
        let wall = super::super::plate(1.0, 0.5);
        let (points, triangles, from) = refined(&wall.points, &wall.triangles, 0.3, 100_000);
        let mut area = 0.0;
        for t in &triangles {
            let [a, b, c] = t.map(|n| points[n as usize]);
            let normal = (b - a).cross(c - a) / 2.0;
            assert!(normal.z > 0.0, "a triangle was turned over");
            area += normal.z;
            for (p, q) in [(a, b), (b, c), (c, a)] {
                assert!(p.distance(q) <= 0.3);
            }
        }
        assert!((area - 4.0).abs() < 1e-12);
        assert_eq!(from.len(), triangles.len());
        assert!(from.windows(2).all(|w| w[0] <= w[1]));
        // Every inner side belongs to two triangles: nothing gapes.
        let mut sides: HashMap<[u32; 2], usize> = HashMap::new();
        for t in &triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
            }
        }
        let on_rim = |s: &[u32; 2]| {
            let [a, b] = s.map(|n| points[n as usize]);
            (0..2).any(|k| a[k].abs() == 1.0 && a[k] == b[k])
        };
        assert!(sides.iter().all(|(s, n)| *n == 2 || on_rim(s)));
        let few = refined(&wall.points, &wall.triangles, 0.001, 500);
        assert!(few.1.len() <= 500 && few.1.len() > 100);
    }
}
