// SPDX-License-Identifier: AGPL-3.0-or-later
//! The front as lines: the edges of the elements on it put in order, and the
//! places at which it is looked at.

use crate::meshed::FrontPiece;
use glam::DVec3;
use std::collections::BTreeMap;

/// A connected piece of the front.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// In order; of a closed one the first point is not repeated.
    pub points: Vec<LinePoint>,
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePoint {
    pub place: DVec3,
    /// Where it is along the outline.
    pub along: f64,
    /// mm from the start of the line.
    pub way: f64,
}

/// The lines of the front, the longest one first.
pub fn lines(front: &[FrontPiece]) -> Vec<Line> {
    let mut at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, p) in front.iter().enumerate() {
        p.nodes
            .iter()
            .for_each(|n| at.entry(*n).or_default().push(i));
    }
    let mut left = vec![true; front.len()];
    let mut out = Vec::new();
    // Lines with ends first, from an end; what is left then is closed.
    let ends = at.iter().filter(|(_, p)| p.len() == 1).map(|(n, _)| *n);
    let starts: Vec<u32> = ends.chain(at.keys().copied()).collect();
    for start in starts {
        let mut node = start;
        let mut points: Vec<LinePoint> = Vec::new();
        let mut way = 0.0;
        while let Some(&i) = at[&node].iter().find(|i| left[**i]) {
            left[i] = false;
            let p = &front[i];
            let from = usize::from(p.nodes[0] != node);
            let point = |side: usize, way: f64| LinePoint {
                place: p.ends[side],
                along: p.along[side],
                way,
            };
            if points.is_empty() {
                points.push(point(from, 0.0));
            }
            way += p.ends[0].distance(p.ends[1]);
            node = p.nodes[1 - from];
            points.push(point(1 - from, way));
        }
        if points.is_empty() {
            continue;
        }
        let closed = node == start;
        if closed {
            points.pop();
        }
        out.push(Line { points, closed });
    }
    let long = |l: &Line| l.points.last().map_or(0.0, |p| p.way);
    out.sort_by(|a, b| long(b).total_cmp(&long(a)));
    out
}

impl Line {
    /// At most about `most` of the points, spread evenly, with both ends.
    pub(super) fn thinned(&self, most: usize) -> Vec<LinePoint> {
        let count = self.points.len();
        let most = most.max(2);
        if count <= most {
            return self.points.clone();
        }
        // Of a closed line the last one would lie next to the first.
        let spaces = if self.closed { most } else { most - 1 };
        let last = if self.closed { count } else { count - 1 };
        let step = |i: usize| self.points[(i * last + spaces / 2) / spaces];
        (0..most).map(step).collect()
    }
}
