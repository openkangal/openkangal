// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces a plane leaves of a solid that it meets in several places, such
//! as both legs of a frame, each with its area and its middle.

use std::collections::HashMap;

use glam::DVec3;

use crate::faces::nearest_weights;
use crate::section::Section;
use crate::sheet::{Key, Sheet};

/// The first of the numbers that hang together with `i`.
fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

impl Section {
    /// The parts of the section that hang together, as sections of their own.
    /// Two triangles do when they have a corner in common.
    pub fn pieces(&self) -> Vec<Section> {
        let triangles = &self.sheet().triangles;
        let mut up: Vec<usize> = (0..triangles.len()).collect();
        let mut at_corner: HashMap<Key, usize> = HashMap::new();
        for (i, t) in triangles.iter().enumerate() {
            for corner in &t.corners {
                let other = *at_corner.entry(corner.key).or_insert(i);
                let (a, b) = (root(&mut up, i), root(&mut up, other));
                up[a.max(b)] = a.min(b);
            }
        }
        let mut place: HashMap<usize, usize> = HashMap::new();
        let mut out: Vec<Sheet> = Vec::new();
        for (i, t) in triangles.iter().enumerate() {
            let own = *place.entry(root(&mut up, i)).or_insert(out.len());
            if own == out.len() {
                out.push(Sheet::default());
            }
            out[own].triangles.push(*t);
        }
        let of = |sheet| self.with_sheet(sheet);
        out.into_iter().map(of).collect()
    }

    /// The middle of the area; `None` for an empty section.
    pub fn middle(&self) -> Option<DVec3> {
        let (mut area, mut sum) = (0.0, DVec3::ZERO);
        for t in &self.sheet().triangles {
            let own = t.area_vector().length();
            area += own;
            sum += own * t.corners.iter().map(|c| c.point).sum::<DVec3>() / 3.0;
        }
        (area > 0.0).then(|| sum / area)
    }

    /// How far `p` is from it; infinitely far from an empty one.
    pub fn distance(&self, p: DVec3) -> f64 {
        let of = |[a, b, c]: [DVec3; 3]| {
            let w = nearest_weights(p, [a, b, c]);
            p.distance(a * w[0] + b * w[1] + c * w[2])
        };
        let all = self.sheet().triangles.iter();
        all.map(|t| of(t.corners.map(|c| c.point)))
            .fold(f64::INFINITY, f64::min)
    }
}
