// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shadow a part throws on the plate, as an outline to lay it by. Holes
//! are not used: nothing is laid in the opening of another part.

use super::contour::{thinned, Field};
use super::Tri3;
use crate::nest::{hull, Shape};
use glam::DVec2;
use kangal_kernel::profile::area;

/// Steps across the longer side of a shadow that is no convex one.
const STEPS: f64 = 400.0;

/// The outline of `tris` seen from above, `more` wider all round; `None`: it
/// throws none.
///
/// A convex shadow is exact. Any other is drawn on a grid so that nothing of
/// the part stands out of it; how far it may be too wide counts to the gap.
pub fn shadow(tris: &[Tri3], more: f64) -> Option<Shape> {
    let flat: Vec<[DVec2; 3]> = tris.iter().map(|t| t.map(|p| p.truncate())).collect();
    let around = hull(flat.iter().flatten().copied().collect());
    let whole = area(&around);
    if around.len() < 3 || !(whole > 1e-9) {
        return None;
    }
    let convex = |outer: Vec<DVec2>| Shape {
        outer,
        holes: Vec::new(),
        sag: more,
        hole_sag: 0.0,
        area: whole,
    };
    let (lo, hi) = bounds(&around);
    let step = (hi - lo).max_element() / STEPS;
    let mut field = Field::round(lo, hi, step, -1.0);
    for t in &flat {
        mark(&mut field, t);
    }
    fill(&mut field);
    let step = field.step;
    let own = field.values.iter().filter(|v| **v > 0.0).count() as f64 * step * step;
    // The grid is too wide by up to a step all round; what a convex shadow
    // has less than its hull is less than that.
    let border: f64 = (0..around.len())
        .map(|i| around[i].distance(around[(i + 1) % around.len()]))
        .sum();
    if whole - own < 0.25 * step * border {
        return Some(convex(around));
    }
    let mut lines = field.lines();
    // Pieces beside each other are laid as one.
    if lines.len() != 1 {
        return Some(convex(around));
    }
    let outer = thinned(&lines.swap_remove(0), step);
    let size = area(&outer);
    if outer.len() < 3 || size <= 0.0 {
        return Some(convex(around));
    }
    Some(Shape {
        outer,
        holes: Vec::new(),
        // What thinning and the corners of the grid may have cut off.
        sag: more + 1.5 * step,
        hole_sag: 0.0,
        area: size,
    })
}

fn bounds(points: &[DVec2]) -> (DVec2, DVec2) {
    points
        .iter()
        .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        })
}

/// Marks every point of the grid whose square the triangle reaches into.
fn mark(field: &mut Field, t: &[DVec2; 3]) {
    let [nx, ny] = field.size;
    let local = |p: DVec2| (p - field.origin) / field.step;
    let [a, b, c] = t.map(local);
    let mut on: Vec<usize> = Vec::new();
    // Along its sides, closely; then its inside.
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let n = (4.0 * p.distance(q)).ceil().max(1.0) as usize;
        for k in 0..=n {
            let at = p.lerp(q, k as f64 / n as f64);
            let (i, j) = (at.x.round() as usize, at.y.round() as usize);
            on.push(j.min(ny - 1) * nx + i.min(nx - 1));
        }
    }
    let twice = (b - a).perp_dot(c - a);
    if twice.abs() > 1e-12 {
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        for j in lo.y.ceil() as usize..=(hi.y.floor() as usize).min(ny - 1) {
            for i in lo.x.ceil() as usize..=(hi.x.floor() as usize).min(nx - 1) {
                let p = DVec2::new(i as f64, j as f64);
                let u = (p - a).perp_dot(c - a) / twice;
                let v = (b - a).perp_dot(p - a) / twice;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    on.push(j * nx + i);
                }
            }
        }
    }
    for k in on {
        field.values[k] = 1.0;
    }
}

/// Fills what cannot be reached from outside.
fn fill(field: &mut Field) {
    let [nx, ny] = field.size;
    let mut outside = vec![false; nx * ny];
    let mut open = vec![0];
    outside[0] = true;
    while let Some(k) = open.pop() {
        let (i, j) = (k % nx, k / nx);
        let mut go = |to: usize| {
            if !outside[to] && field.values[to] < 0.0 {
                outside[to] = true;
                open.push(to);
            }
        };
        if i > 0 {
            go(k - 1);
        }
        if i + 1 < nx {
            go(k + 1);
        }
        if j > 0 {
            go(k - nx);
        }
        if j + 1 < ny {
            go(k + nx);
        }
    }
    for (v, outside) in field.values.iter_mut().zip(outside) {
        *v = if outside { -1.0 } else { 1.0 };
    }
}
