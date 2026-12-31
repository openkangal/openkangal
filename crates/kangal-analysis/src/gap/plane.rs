// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of one side in the half plane of the axis, as the edges of its
//! triangles: between them a triangle lies inside what they reach.

use glam::DVec2;

struct Edge {
    ends: [DVec2; 2],
    /// Out of the body, as drawn; its length does not matter.
    out: DVec2,
}

/// The edges, by rising place along the way the side is longer.
pub(super) struct Walls {
    edges: Vec<Edge>,
    /// Along the axis or away from it.
    by: usize,
    /// The longest reach of an edge in that way.
    longest: f64,
}

impl Edge {
    fn span(&self, by: usize) -> [f64; 2] {
        let [a, b] = self.ends.map(|p| p[by]);
        [a.min(b), a.max(b)]
    }

    /// The place on it nearest to `p`.
    fn nearest(&self, p: DVec2) -> DVec2 {
        let [a, b] = self.ends;
        let along = b - a;
        let size = along.length_squared();
        if size == 0.0 {
            return a;
        }
        a + along * ((p - a).dot(along) / size).clamp(0.0, 1.0)
    }

    /// How far along `way` from `p` it is met; `None` when it is passed by.
    fn met(&self, p: DVec2, way: DVec2) -> Option<f64> {
        let [a, b] = self.ends.map(|e| e - p);
        let [beside_a, beside_b] = [way.perp_dot(a), way.perp_dot(b)];
        if beside_a * beside_b > 0.0 {
            return None;
        }
        let whole = beside_a - beside_b;
        let part = if whole == 0.0 { 0.0 } else { beside_a / whole };
        Some(way.dot(a + part * (b - a)))
    }
}

impl Walls {
    /// Of triangles with the way out of the body; `laid`: the nodes in the plane.
    pub(super) fn new(
        triangles: impl Iterator<Item = ([usize; 3], DVec2)>,
        laid: &[DVec2],
    ) -> Walls {
        let mut edges: Vec<Edge> = triangles
            .flat_map(|(t, out)| {
                (0..3).map(move |i| Edge {
                    ends: [t[i], t[(i + 1) % 3]].map(|n| laid[n]),
                    out,
                })
            })
            .collect();
        let ends = || edges.iter().flat_map(|e| e.ends);
        let low = ends().fold(DVec2::INFINITY, DVec2::min);
        let high = ends().fold(DVec2::NEG_INFINITY, DVec2::max);
        let by = usize::from(high.y - low.y > high.x - low.x);
        let longest = edges.iter().map(|e| e.span(by)).map(|[a, b]| b - a);
        let longest = longest.fold(0.0, kangal_field::larger);
        edges.sort_by(|a, b| a.span(by)[0].total_cmp(&b.span(by)[0]));
        Walls { edges, by, longest }
    }

    /// The edges that can come within `reach` of `p`.
    fn within(&self, p: DVec2, reach: f64) -> &[Edge] {
        let at = p[self.by];
        let first = at - reach - self.longest;
        let from = self.edges.partition_point(|e| e.span(self.by)[0] < first);
        let to = self
            .edges
            .partition_point(|e| e.span(self.by)[0] <= at + reach);
        &self.edges[from..to.max(from)]
    }

    /// The way from `p` to the nearest wall that looks at it, when `p` looks
    /// there too: `faces` is the way out of its own body.
    pub(super) fn nearest_to(&self, p: DVec2, faces: DVec2) -> Option<DVec2> {
        let ways = self.edges.iter().map(|e| (e.nearest(p) - p, e.out));
        let sees = |(to, out): &(DVec2, DVec2)| {
            to.length_squared() > 0.0 && to.dot(*out) < 0.0 && to.dot(faces) > 0.0
        };
        let seen = ways.filter(sees).map(|w| w.0);
        seen.min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
    }

    /// How far it is from `p` along `way` to the wall that was `drawn` away
    /// before both sides moved by at most `moved` together. Past the end of the
    /// wall it is the distance to that end.
    pub(super) fn along(&self, p: DVec2, way: DVec2, drawn: f64, moved: f64) -> f64 {
        let near = 1e-9 * (1.0 + drawn);
        let reach = drawn + 2.0 * moved + near;
        let looks = self.within(p, reach).iter();
        let looks = || looks.clone().filter(|e| way.dot(e.out) < 0.0);
        let met = looks().filter_map(|e| e.met(p, way));
        // Walls behind it that look the same way are others.
        let met = met.filter(|t| *t >= drawn - 1.5 * moved - near);
        let first = met.fold(f64::INFINITY, f64::min);
        if first.is_finite() {
            return first;
        }
        let ends = looks().map(|e| e.nearest(p).distance(p));
        ends.fold(f64::INFINITY, f64::min)
    }
}
