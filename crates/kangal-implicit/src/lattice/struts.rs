// SPDX-License-Identifier: AGPL-3.0-or-later
//! Struts one by one as a leaf: the distance to the nearest of their middles.

use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use glam::DVec3;
use std::collections::HashMap;

/// The distance to the nearest of many lines. It is never told as more than
/// one `cell`: a strut that far off changes nothing.
#[derive(Debug)]
pub struct Struts {
    name: String,
    lines: Vec<(DVec3, DVec3)>,
    cell: f64,
    /// The lines that touch each cube of `cell`.
    near: HashMap<[i32; 3], Vec<u32>>,
}

impl Struts {
    pub fn new(name: impl Into<String>, lines: Vec<(DVec3, DVec3)>, cell: f64) -> Struts {
        let mut near: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (n, (a, b)) in lines.iter().enumerate() {
            let (lo, hi) = (cube(a.min(*b), cell), cube(a.max(*b), cell));
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        near.entry([x, y, z]).or_default().push(n as u32);
                    }
                }
            }
        }
        Struts {
            name: name.into(),
            lines,
            cell,
            near,
        }
    }

    pub fn lines(&self) -> &[(DVec3, DVec3)] {
        &self.lines
    }

    /// The nearest place on a line, and how far it is.
    fn nearest(&self, p: DVec3) -> (f64, Option<DVec3>) {
        let mut best = (self.cell, None);
        let own = cube(p, self.cell);
        for x in own[0] - 1..=own[0] + 1 {
            for y in own[1] - 1..=own[1] + 1 {
                for z in own[2] - 1..=own[2] + 1 {
                    for n in self.near.get(&[x, y, z]).into_iter().flatten() {
                        let (a, b) = self.lines[*n as usize];
                        let q = foot(p, a, b);
                        let far = p.distance(q);
                        if far < best.0 {
                            best = (far, Some(q));
                        }
                    }
                }
            }
        }
        best
    }
}

fn cube(p: DVec3, cell: f64) -> [i32; 3] {
    [p.x, p.y, p.z].map(|v| (v / cell).floor() as i32)
}

/// The place of the line `a b` nearest to `p`.
pub(super) fn foot(p: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let d = b - a;
    let long = d.length_squared();
    if long == 0.0 {
        return a;
    }
    a + d * ((p - a).dot(d) / long).clamp(0.0, 1.0)
}

impl DistanceLeaf for Struts {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Bound
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.nearest(p).0
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let (far, at) = self.nearest(p);
        let slope = at.map_or(DVec3::ZERO, |q| (p - q).normalize_or_zero());
        (far, slope)
    }
}
