// SPDX-License-Identifier: AGPL-3.0-or-later
//! How deep a drill goes, and in which order holes are made
//! (docs/design/tool-paths.md, "Holes").

use glam::DVec2;

/// The height of the tip of a drill; `tip` is its angle, radians.
pub fn tip(diameter: f64, tip: f64) -> f64 {
    0.5 * diameter / (0.5 * tip).tan()
}

/// What the depth of a hole is measured to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Depth {
    /// The hole is so deep at its whole width.
    #[default]
    Full,
    /// To the point of the drill.
    Tip,
    /// It goes through: the whole width comes out by so much.
    Through(f64),
}

/// How far below the top of a hole of `depth` the tip of the drill goes.
pub fn to_drive(depth: f64, diameter: f64, angle: f64, to: Depth) -> f64 {
    match to {
        Depth::Tip => depth,
        Depth::Full => depth + tip(diameter, angle),
        Depth::Through(by) => depth + tip(diameter, angle) + by,
    }
}

/// The way from hole to hole along `order`.
pub fn way(places: &[DVec2], order: &[usize]) -> f64 {
    let pairs = order.windows(2);
    pairs.map(|p| places[p[0]].distance(places[p[1]])).sum()
}

/// Always the nearest hole that is left, beginning with the first.
fn nearest_first(places: &[DVec2]) -> Vec<usize> {
    let mut left: Vec<usize> = (1..places.len()).collect();
    let mut out: Vec<usize> = (0..places.len().min(1)).collect();
    while let Some(last) = out.last().copied().filter(|_| !left.is_empty()) {
        let far = |i: &usize| places[last].distance(places[*i]);
        let next = (0..left.len())
            .min_by(|a, b| {
                let (a, b) = (left[*a], left[*b]);
                far(&a).total_cmp(&far(&b)).then(a.cmp(&b))
            })
            .unwrap_or(0);
        out.push(left.remove(next));
    }
    out
}

/// An order with a short way, every hole once: the nearest first, then
/// stretches are turned round as long as that shortens it. It begins with the
/// first hole. Not always the shortest there is.
pub fn order(places: &[DVec2]) -> Vec<usize> {
    let mut t = nearest_first(places);
    let n = t.len();
    let far = |a: usize, b: usize| places[a].distance(places[b]);
    let mut better = n > 2;
    while better {
        better = false;
        for i in 0..n - 2 {
            for j in i + 2..n {
                let mut gain = far(t[i], t[j]) - far(t[i], t[i + 1]);
                if j + 1 < n {
                    gain += far(t[i + 1], t[j + 1]) - far(t[j], t[j + 1]);
                }
                if gain < -1e-9 {
                    t[i + 1..=j].reverse();
                    better = true;
                }
            }
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_of_a_drill_goes_deeper_than_the_hole() {
        let close = |a: f64, b: f64| assert!((a - b).abs() < 5e-5, "{a} {b}");
        let angle = |d: f64| d.to_radians();
        close(tip(10.0, angle(118.0)), 3.0043);
        close(tip(10.0, angle(140.0)), 1.8199);
        close(
            to_drive(25.0, 10.0, angle(118.0), Depth::Through(1.0)),
            29.0043,
        );
        close(to_drive(25.0, 10.0, angle(118.0), Depth::Tip), 25.0);
    }

    /// 40 holes on a grid of 20, given in a mixed order: every one once, and no
    /// two ways cross. The least possible is 39 x 20.
    #[test]
    fn every_hole_is_made_once_on_a_short_way() {
        let grid: Vec<DVec2> = (0..40)
            .map(|k| k * 17 % 40)
            .map(|k| DVec2::new(f64::from(k / 5), f64::from(k % 5)) * 20.0)
            .collect();
        let found = order(&grid);
        let mut once = found.clone();
        once.sort_unstable();
        assert_eq!(once, (0..40).collect::<Vec<_>>());
        assert_eq!(found[0], 0);
        let long = way(&grid, &found);
        assert!((780.0 - 1e-9..=way(&grid, &nearest_first(&grid)) + 1e-9).contains(&long));
        // No single turn shortens it.
        for i in 0..38 {
            for j in i + 2..40 {
                let mut other = found.clone();
                other[i + 1..=j].reverse();
                assert!(way(&grid, &other) > long - 1e-6);
            }
        }
        assert!(order(&[]).is_empty());
        assert_eq!(order(&grid[..1]), [0]);
    }
}
