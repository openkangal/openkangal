// SPDX-License-Identifier: AGPL-3.0-or-later
//! The common area of two groups of element faces whose meshes do not
//! match, as integration points known to the elements of both sides: each
//! flat piece of the first is cut with those of the second.
//! Design: `docs/design/heat.md`, "Contacts".

use crate::element::{Element, TRIANGLE};
use crate::vec3::{cross, dot, norm, sub, V3};
use kangal_field::Bary;
use std::collections::BTreeMap;

/// Pieces whose normals are less opposed than this (cosine) do not face
/// each other.
const FACING: f64 = -0.3;
/// Cuts smaller than this part of a piece are rounding.
const LEAST_CUT: f64 = 1e-10;

/// A flat piece of an element face.
pub(crate) struct Piece {
    /// The element: its body and its number there.
    pub element: (usize, usize),
    corners: [V3; 3],
    /// The corners in coordinates of the element.
    local: [Bary; 3],
    normal: V3,
    pub area: f64,
}

impl Piece {
    /// The pieces of face `face` of `shape`.
    pub fn of(element: (usize, usize), shape: &Element, face: usize) -> Vec<Piece> {
        let mut out = Vec::new();
        for local in shape.flat_pieces(face) {
            let corners = [0, 1, 2].map(|i| shape.place(&local[i]));
            let n = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
            let twice = norm(n);
            if twice > 0.0 {
                out.push(Piece {
                    element,
                    corners,
                    local,
                    normal: n.map(|v| v / twice),
                    area: 0.5 * twice,
                });
            }
        }
        out
    }

    fn local_at(&self, b: V3) -> Bary {
        std::array::from_fn(|k| (0..3).map(|i| b[i] * self.local[i][k]).sum())
    }

    fn at(&self, b: V3) -> V3 {
        std::array::from_fn(|k| (0..3).map(|i| b[i] * self.corners[i][k]).sum())
    }

    fn bounds(&self, reach: f64) -> [V3; 2] {
        let of = |k: usize| self.corners.iter().map(move |c| c[k]);
        [
            std::array::from_fn(|k| of(k).fold(f64::MAX, f64::min) - reach),
            std::array::from_fn(|k| of(k).fold(f64::MIN, f64::max) + reach),
        ]
    }
}

/// An integration point of the common area.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MeetingPoint {
    /// The places in the two elements.
    pub at: [Bary; 2],
    pub area: f64,
    /// Out of the first body.
    pub normal: V3,
    /// The distance between the faces.
    pub gap: f64,
}

/// The points that two elements have in common.
pub(crate) struct Meeting {
    pub elements: [(usize, usize); 2],
    pub points: Vec<MeetingPoint>,
}

/// The mean length of the edges of `pieces`.
pub(crate) fn piece_size(pieces: &[Piece]) -> f64 {
    let area: f64 = pieces.iter().map(|p| p.area).sum();
    (2.0 * area / pieces.len().max(1) as f64).sqrt()
}

/// Cuts `first` with `second` where they are at most `reach` apart.
pub(crate) fn meet(first: &[Piece], second: &[Piece], reach: f64) -> Vec<Meeting> {
    let grid = Grid::of(second, reach);
    let mut found: BTreeMap<[(usize, usize); 2], Vec<MeetingPoint>> = BTreeMap::new();
    for a in first {
        for k in grid.near(a.bounds(0.0)) {
            let b = &second[k];
            if dot(a.normal, b.normal) > FACING {
                continue;
            }
            let points = common(a, b, reach);
            if !points.is_empty() {
                found
                    .entry([a.element, b.element])
                    .or_default()
                    .extend(points);
            }
        }
    }
    found
        .into_iter()
        .map(|(elements, points)| Meeting { elements, points })
        .collect()
}

type P2 = [f64; 2];

fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Barycentric coordinates of `p` in a flat triangle.
fn within(t: &[P2; 3], p: P2) -> V3 {
    let all = turn(t[0], t[1], t[2]);
    let (b, c) = (turn(t[2], t[0], p) / all, turn(t[0], t[1], p) / all);
    [1.0 - b - c, b, c]
}

/// The points of the common area, in the plane of `a`.
fn common(a: &Piece, b: &Piece, reach: f64) -> Vec<MeetingPoint> {
    let along = sub(a.corners[1], a.corners[0]);
    let length = norm(along);
    let x = along.map(|v| v / length);
    let y = cross(a.normal, x);
    let flat = |p: V3| {
        let d = sub(p, a.corners[0]);
        [dot(d, x), dot(d, y)]
    };
    let (own, other) = (a.corners.map(flat), b.corners.map(flat));
    let polygon = clip(&other, &own);
    let mut out = Vec::new();
    for k in 2..polygon.len() {
        let t = [polygon[0], polygon[k - 1], polygon[k]];
        let area = 0.5 * turn(t[0], t[1], t[2]).abs();
        if area <= LEAST_CUT * a.area.min(b.area) {
            continue;
        }
        for (l, w) in TRIANGLE {
            let p = [0, 1].map(|k| (0..3).map(|i| l[i] * t[i][k]).sum());
            let (at, opposite) = (within(&own, p), within(&other, p));
            let gap = dot(sub(b.at(opposite), a.at(at)), a.normal).abs();
            if gap <= reach {
                out.push(MeetingPoint {
                    at: [a.local_at(at), b.local_at(opposite)],
                    area: w * area,
                    normal: a.normal,
                    gap,
                });
            }
        }
    }
    out
}

/// The part of `polygon` inside the triangle `by`, whose corners go round
/// to the left.
fn clip(polygon: &[P2], by: &[P2; 3]) -> Vec<P2> {
    let mut left = polygon.to_vec();
    for i in 0..3 {
        let (p, q) = (by[i], by[(i + 1) % 3]);
        let mut next = Vec::with_capacity(left.len() + 1);
        for k in 0..left.len() {
            let (a, b) = (left[k], left[(k + 1) % left.len()]);
            let (da, db) = (turn(p, q, a), turn(p, q, b));
            if da >= 0.0 {
                next.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let t = da / (da - db);
                next.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
            }
        }
        left = next;
    }
    left
}

/// Finds pieces by place: cells as large as the largest piece.
struct Grid {
    cell: f64,
    cells: BTreeMap<[i64; 3], Vec<usize>>,
}

impl Grid {
    fn of(pieces: &[Piece], reach: f64) -> Grid {
        let boxes: Vec<[V3; 2]> = pieces.iter().map(|p| p.bounds(reach)).collect();
        let cell = (boxes.iter().flat_map(|[lo, hi]| sub(*hi, *lo)))
            .fold(0.0, f64::max)
            .max(f64::MIN_POSITIVE);
        let mut grid = Grid {
            cell,
            cells: BTreeMap::new(),
        };
        for (i, b) in boxes.iter().enumerate() {
            for key in grid.keys(*b) {
                grid.cells.entry(key).or_default().push(i);
            }
        }
        grid
    }

    fn keys(&self, [lo, hi]: [V3; 2]) -> impl Iterator<Item = [i64; 3]> {
        let of = |v: V3| v.map(|x| (x / self.cell).floor() as i64);
        let (a, b) = (of(lo), of(hi));
        (a[0]..=b[0]).flat_map(move |i| {
            (a[1]..=b[1]).flat_map(move |j| (a[2]..=b[2]).map(move |k| [i, j, k]))
        })
    }

    fn near(&self, bounds: [V3; 2]) -> Vec<usize> {
        let cells = self.keys(bounds).filter_map(|k| self.cells.get(&k));
        let mut found: Vec<usize> = cells.flatten().copied().collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}
