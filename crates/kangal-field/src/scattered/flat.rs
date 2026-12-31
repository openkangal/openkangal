// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles between points of one plane, none with another point in its
//! circle: values go straight in each.

use super::smooth::spread;
use crate::vec3::{dot, norm, sub, V3};

/// Points this far off the plane, in parts of their size, still lie in it.
const OFF: f64 = 1e-3;
/// A place counts as inside a triangle by so much of its sides.
const EDGE: f64 = 1e-9;
/// The corners of the triangle around all points are this many sizes away, far
/// enough that the sides of the hull come out whole.
const FAR: f64 = 1e4;

type P2 = [f64; 2];

#[derive(Clone, Debug)]
pub(super) struct Triangles {
    middle: V3,
    along: [V3; 2],
    places: Vec<P2>,
    all: Vec<[u32; 3]>,
}

/// Twice the area of a triangle, above zero when it goes round to the left.
fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

struct Open {
    corners: [u32; 3],
    /// Of the circle through them.
    middle: P2,
    radius2: f64,
}

/// `None`: the three lie on a line.
fn open(places: &[P2], [i, j, k]: [u32; 3]) -> Option<Open> {
    let [a, b, c] = [i, j, k].map(|n| places[n as usize]);
    let t = turn(a, b, c);
    if t.abs() <= 1e-14 {
        return None;
    }
    let (b, c) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let (bb, cc) = (b[0] * b[0] + b[1] * b[1], c[0] * c[0] + c[1] * c[1]);
    let x = (c[1] * bb - b[1] * cc) / (2.0 * t);
    let y = (b[0] * cc - c[0] * bb) / (2.0 * t);
    Some(Open {
        corners: if t < 0.0 { [i, k, j] } else { [i, j, k] },
        middle: [a[0] + x, a[1] + y],
        radius2: x * x + y * y,
    })
}

/// Takes the points, none farther than 1 from the origin, by rising x. A
/// triangle whose circle lies wholly behind the point in hand is done.
fn triangles(places: &[P2]) -> Vec<[u32; 3]> {
    let count = places.len() as u32;
    let mut order: Vec<u32> = (0..count).collect();
    order.sort_by(|a, b| {
        let (p, q) = (places[*a as usize], places[*b as usize]);
        p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1]))
    });
    let mut all = places.to_vec();
    all.extend([[-FAR, -FAR], [FAR, -FAR], [0.0, FAR]]);
    let around = open(&all, [count, count + 1, count + 2]);
    let mut active: Vec<Open> = around.into_iter().collect();
    let mut done: Vec<[u32; 3]> = Vec::new();
    for &i in &order {
        let p = all[i as usize];
        let mut sides: Vec<[u32; 2]> = Vec::new();
        active.retain(|t| {
            let (x, y) = (p[0] - t.middle[0], p[1] - t.middle[1]);
            if x > 0.0 && x * x > t.radius2 * (1.0 + 1e-12) {
                done.push(t.corners);
                return false;
            }
            if x * x + y * y > t.radius2 * (1.0 - 1e-12) {
                return true;
            }
            let [a, b, c] = t.corners;
            sides.extend([[a, b], [b, c], [c, a]]);
            false
        });
        // A side of two of the triangles taken out lies inside.
        let twice = |s: &[u32; 2]| sides.contains(&[s[1], s[0]]);
        let rim = sides.iter().filter(|s| !twice(s));
        active.extend(rim.filter_map(|[a, b]| open(&all, [*a, *b, i])));
    }
    done.extend(active.into_iter().map(|t| t.corners));
    done.retain(|t| t.iter().all(|c| *c < count));
    done
}

impl Triangles {
    /// `None`: the points lie in no plane, or on a line.
    pub fn new(points: &[V3]) -> Option<Triangles> {
        let (middle, _, directions) = spread(points);
        let [u, v] = [*directions.first()?, *directions.get(1)?];
        let far = points.iter().map(|p| norm(sub(*p, middle)));
        let size = far.fold(0.0, f64::max);
        let off = |p: &V3| {
            let d = sub(*p, middle);
            let (a, b) = (dot(d, u), dot(d, v));
            norm([0, 1, 2].map(|k| d[k] - a * u[k] - b * v[k])) > OFF * size
        };
        if points.iter().any(off) {
            return None;
        }
        // In parts of the size, so the limits above hold for any of them.
        let along = [u, v].map(|d| d.map(|x| x / size));
        let place = |p: &V3| along.map(|d| dot(sub(*p, middle), d));
        let places: Vec<P2> = points.iter().map(place).collect();
        let all = triangles(&places);
        (!all.is_empty()).then_some(Triangles {
            middle,
            along,
            places,
            all,
        })
    }

    pub fn at(&self, p: V3, values: &[f64]) -> Option<f64> {
        let p = self.along.map(|d| dot(sub(p, self.middle), d));
        self.all.iter().find_map(|t| {
            let [a, b, c] = t.map(|i| self.places[i as usize]);
            let whole = turn(a, b, c);
            let shares = [turn(p, b, c), turn(a, p, c), turn(a, b, p)].map(|s| s / whole);
            let inside = shares.iter().all(|s| *s >= -EDGE);
            let own = t.iter().zip(shares).map(|(i, s)| s * values[*i as usize]);
            inside.then(|| own.sum())
        })
    }
}
