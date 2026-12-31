// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ring a circle of holes stands on (docs/design/drawing-sheets.md,
//! "Centre lines"): the circle nearest to all their centres, and whether they
//! are spread evenly on it. Without evenness every plate with a hole in each
//! corner would have one.

use glam::DVec2;
use std::f64::consts::TAU;

/// How far a centre may lie beside the ring, mm.
const BESIDE: f64 = 1e-3;
/// How much two steps from hole to hole may differ, radians (1e-3 degrees).
const UNEVEN: f64 = 1e-3 * TAU / 360.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub center: DVec2,
    pub radius: f64,
}

/// The ring nearest to `points` by least squares; `None`: fewer than three, or
/// on one line.
pub fn fit(points: &[DVec2]) -> Option<Ring> {
    if points.len() < 3 {
        return None;
    }
    // From their middle, so that the numbers stay small.
    let mid = points.iter().sum::<DVec2>() / points.len() as f64;
    let (mut xx, mut xy, mut yy, mut xz, mut yz, mut z) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let p = *p - mid;
        let s = p.length_squared();
        xx += p.x * p.x;
        xy += p.x * p.y;
        yy += p.y * p.y;
        xz += p.x * s;
        yz += p.y * s;
        z += s;
    }
    let det = xx * yy - xy * xy;
    if det <= 1e-12 * (xx + yy) * (xx + yy) {
        return None;
    }
    let half = DVec2::new(yy * xz - xy * yz, xx * yz - xy * xz) / (2.0 * det);
    let radius = (z / points.len() as f64 + half.length_squared()).sqrt();
    Some(Ring {
        center: mid + half,
        radius,
    })
}

/// The ring of `points` when all lie on it, evenly spread.
pub fn even(points: &[DVec2]) -> Option<Ring> {
    let ring = fit(points)?;
    let off = |p: &DVec2| (p.distance(ring.center) - ring.radius).abs();
    if points.iter().any(|p| off(p) > BESIDE) {
        return None;
    }
    let turn = |p: &DVec2| (*p - ring.center).to_angle().rem_euclid(TAU);
    let mut at: Vec<f64> = points.iter().map(turn).collect();
    at.sort_by(f64::total_cmp);
    at.push(at[0] + TAU);
    let step = TAU / points.len() as f64;
    let steps = at.windows(2).map(|w| w[1] - w[0]);
    steps
        .into_iter()
        .all(|s| (s - step).abs() <= UNEVEN)
        .then_some(ring)
}

/// The holes among `all` (centre and radius) that stand on one ring with hole
/// `of`: those of its size, evenly spread. The ring with most holes wins, of
/// two alike the smaller. Empty: none.
pub fn around(all: &[(DVec2, f64)], of: usize) -> Vec<usize> {
    let Some(&(from, size)) = all.get(of) else {
        return Vec::new();
    };
    let alike: Vec<usize> = (0..all.len())
        .filter(|&i| i != of && (all[i].1 - size).abs() <= 1e-4 && all[i].0.distance(from) > 1e-6)
        .collect();
    let mut best: Option<(Vec<usize>, f64)> = None;
    // Two more holes give the ring; all of its size on it have to be even.
    for (k, &i) in alike.iter().enumerate() {
        for &j in &alike[k + 1..] {
            let Some(ring) = fit(&[from, all[i].0, all[j].0]) else {
                continue;
            };
            let on = |p: DVec2| (p.distance(ring.center) - ring.radius).abs() <= BESIDE;
            let mut holes: Vec<usize> = alike.iter().copied().filter(|&h| on(all[h].0)).collect();
            holes.push(of);
            holes.sort_unstable();
            let centres: Vec<DVec2> = holes.iter().map(|&h| all[h].0).collect();
            if even(&centres).is_none() {
                continue;
            }
            let better = best.as_ref().is_none_or(|(had, r)| {
                holes.len() > had.len() || (holes.len() == had.len() && ring.radius < r - BESIDE)
            });
            if better {
                best = Some((holes, ring.radius));
            }
        }
    }
    best.map(|b| b.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn six() -> Vec<DVec2> {
        let c = DVec2::new(80.0, 50.0);
        (0..6)
            .map(|i| c + DVec2::from_angle(0.3 + i as f64 * TAU / 6.0) * 45.0)
            .collect()
    }

    #[test]
    fn six_holes_on_a_circle_are_a_ring() {
        let ring = even(&six()).unwrap();
        assert!(ring.center.distance(DVec2::new(80.0, 50.0)) < 1e-9);
        assert!((ring.radius - 45.0).abs() < 1e-9);
    }

    #[test]
    fn four_corners_lie_on_a_circle_but_are_no_ring() {
        let corners = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)];
        let corners = corners.map(|(x, y)| DVec2::new(x, y));
        assert!((fit(&corners).unwrap().radius - 36.055513).abs() < 1e-6);
        assert_eq!(even(&corners), None);
        assert_eq!(fit(&[DVec2::ZERO, DVec2::X, DVec2::X * 2.0]), None);
    }

    #[test]
    fn one_hole_finds_the_others_of_its_ring() {
        let mut all: Vec<(DVec2, f64)> = six().into_iter().map(|p| (p, 4.0)).collect();
        // The bore in the middle, and a smaller hole on the same circle.
        all.push((DVec2::new(80.0, 50.0), 20.0));
        all.push((DVec2::new(125.0, 50.0), 2.0));
        assert_eq!(around(&all, 2), vec![0, 1, 2, 3, 4, 5]);
        assert!(around(&all, 6).is_empty());
    }
}
