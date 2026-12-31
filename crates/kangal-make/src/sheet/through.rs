// SPDX-License-Identifier: AGPL-3.0-or-later
//! Do two flat walls go through each other (docs/design/sheet-order.md, "Order
//! of bends")?

use glam::DVec3;

/// Lengths below this are none, mm.
const NONE: f64 = 1e-6;

/// Which side of the plane through `o` with normal `n` each corner is on;
/// `None` when `p` does not go through it.
fn through(p: &[DVec3], o: DVec3, n: DVec3) -> Option<Vec<f64>> {
    let d: Vec<f64> = p.iter().map(|q| (*q - o).dot(n)).collect();
    let on = |f: fn(f64) -> bool| d.iter().any(|v| f(*v));
    (on(|v| v > NONE) && on(|v| v < -NONE)).then_some(d)
}

/// The normal of a flat polygon, unit.
fn normal(p: &[DVec3]) -> Option<DVec3> {
    let next = p.iter().cycle().skip(1);
    let twice: DVec3 = p.iter().zip(next).map(|(a, b)| a.cross(*b)).sum();
    twice.try_normalize()
}

/// Where the line along `dir` in the plane of both lies inside `p`, whose
/// corners have the distances `d` from the other plane.
fn inside(p: &[DVec3], d: &[f64], dir: DVec3) -> Vec<[f64; 2]> {
    let mut at = Vec::new();
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        if (d[i] > NONE) != (d[j] > NONE) {
            let t = (d[i] / (d[i] - d[j])).clamp(0.0, 1.0);
            at.push(p[i].lerp(p[j], t).dot(dir));
        }
    }
    at.sort_by(f64::total_cmp);
    at.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}

/// Do two flat polygons go through each other? Touching is no crossing.
pub fn crossing(a: &[DVec3], b: &[DVec3]) -> bool {
    let (Some(na), Some(nb)) = (normal(a), normal(b)) else {
        return false;
    };
    let Some(dir) = na
        .cross(nb)
        .try_normalize()
        .filter(|_| na.cross(nb).length() > 1e-9)
    else {
        return false;
    };
    let (Some(da), Some(db)) = (through(a, b[0], nb), through(b, a[0], na)) else {
        return false;
    };
    let (own, other) = (inside(a, &da, dir), inside(b, &db, dir));
    own.iter()
        .any(|x| other.iter().any(|y| x[1].min(y[1]) - x[0].max(y[0]) > NONE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_is_no_crossing() {
        let square = |z: f64| {
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
                .map(|(x, y)| DVec3::new(x, y, z))
                .to_vec()
        };
        let upright = |low: f64| {
            vec![
                DVec3::new(5.0, 0.0, low),
                DVec3::new(5.0, 10.0, low),
                DVec3::new(5.0, 10.0, 20.0),
                DVec3::new(5.0, 0.0, 20.0),
            ]
        };
        assert!(!crossing(&square(0.0), &upright(0.0)));
        assert!(crossing(&square(0.0), &upright(-1.0)));
        assert!(!crossing(&square(0.0), &square(1.0)));
    }
}
