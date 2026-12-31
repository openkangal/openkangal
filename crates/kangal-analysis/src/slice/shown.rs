// SPDX-License-Identifier: AGPL-3.0-or-later
//! The answer of a slice as bodies: a flat one over its length, a round one
//! turned about its axis and left open for a look inside.

use super::Section;
use crate::structure::BodyRange;
use crate::AnalysisError;
use glam::{DMat3, DVec3};
use kangal_field::flat::SIDE_NODES;
use std::collections::BTreeMap;

/// How far a round one is turned, degrees, and in which steps.
const TURN: f64 = 270.0;
const STEP: f64 = 5.0;

/// Where values of a slice are drawn.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    pub bodies: Vec<BodyRange>,
    /// Of each node: a triangle of the slice, a node of it and the station.
    from: Vec<(u32, u8, u16)>,
    /// The directions of the slice at each station.
    ways: Vec<DMat3>,
}

/// The nodes of one body while it is drawn.
struct Drawn<'a> {
    section: &'a Section,
    out: Shown,
    known: BTreeMap<(u32, u16), u32>,
}

impl Drawn<'_> {
    /// Node `k` of triangle `t` at station `s`, which lies at `place`.
    fn node(&mut self, (t, k): (u32, usize), s: u16, place: &dyn Fn([f64; 2]) -> DVec3) -> u32 {
        let own = self.section.mesh.triangles[t as usize][k];
        let out = &mut self.out;
        *self.known.entry((own, s)).or_insert_with(|| {
            out.nodes.push(place(self.section.mesh.nodes[own as usize]));
            out.from.push((t, k as u8, s));
            out.nodes.len() as u32 - 1
        })
    }
}

impl Section {
    /// The bodies as they are drawn. The nodes of two never are the same, so
    /// what jumps between them stays.
    pub fn shown(&self) -> Shown {
        let f = &self.frame;
        let count = if self.is_round() {
            (TURN / STEP).round() as u16
        } else {
            1
        };
        let turned = |s: u16| {
            let (sin, cos) = (STEP * f64::from(s)).to_radians().sin_cos();
            DMat3::from_cols(f.x * cos + f.z * sin, f.y, f.z * cos - f.x * sin)
        };
        let ways = (0..=count).map(|s| match self.is_round() {
            true => turned(s),
            false => DMat3::from_cols(f.x, f.y, f.z),
        });
        let mut drawn = Drawn {
            section: self,
            out: Shown {
                ways: ways.collect(),
                ..Shown::default()
            },
            known: BTreeMap::new(),
        };
        let axis = match self.is_round() {
            true => self.mesh.on_axis(),
            false => vec![false; self.mesh.nodes.len()],
        };
        for body in 0..self.spans.len() {
            let first = [drawn.out.nodes.len(), drawn.out.skin.len()];
            drawn.known.clear();
            self.draw(&mut drawn, body, count, &axis);
            let skin = first[1]..drawn.out.skin.len();
            let nodes = first[0]..drawn.out.nodes.len();
            drawn.out.bodies.push(BodyRange { nodes, skin });
        }
        drawn.out
    }

    fn draw(&self, drawn: &mut Drawn, body: usize, count: u16, axis: &[bool]) {
        let ways = drawn.out.ways.clone();
        let place = |s: u16, p: [f64; 2]| -> DVec3 {
            let across = match self.is_round() {
                true => 0.0,
                false => self.spans[body][usize::from(s)],
            };
            self.frame.origin + ways[usize::from(s)] * DVec3::new(p[0], p[1], across)
        };
        let own = (0u32..).zip(&self.mesh.bodies);
        let own: Vec<u32> = own.filter(|t| *t.1 as usize == body).map(|t| t.0).collect();
        // A side of one triangle only lies on the skin.
        let mut sides: BTreeMap<[u32; 2], Vec<(u32, usize)>> = BTreeMap::new();
        for &t in &own {
            let nodes = self.mesh.triangles[t as usize];
            for (k, [a, b, _]) in SIDE_NODES.into_iter().enumerate() {
                let ends = [nodes[a].min(nodes[b]), nodes[a].max(nodes[b])];
                sides.entry(ends).or_default().push((t, k));
            }
            for (s, looks_up) in [(0, false), (count, true)] {
                let n = [0, 1, 2, 3, 4, 5].map(|k| drawn.node((t, k), s, &|p| place(s, p)));
                for [a, b, c] in [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]] {
                    let tri = if looks_up { [a, b, c] } else { [a, c, b] };
                    drawn.out.skin.push(tri.map(|k| n[k]));
                }
            }
        }
        for (t, k) in sides.into_values().filter(|s| s.len() == 1).flatten() {
            let [a, b, m] = SIDE_NODES[k];
            let on = |k: usize| axis[self.mesh.triangles[t as usize][k] as usize];
            for [a, b] in [[a, m], [m, b]] {
                for s in 0..count {
                    let [low, high] =
                        [s, s + 1].map(|s| [a, b].map(|k| drawn.node((t, k), s, &|p| place(s, p))));
                    // On the axis all stations are one point.
                    if !on(b) {
                        drawn.out.skin.push([low[0], low[1], high[1]]);
                    }
                    if !on(a) {
                        drawn.out.skin.push([low[0], high[1], high[0]]);
                    }
                }
            }
        }
    }

    /// Values at the drawn nodes `values` as those at the six nodes of each
    /// triangle; `nodes` is where they were drawn. They have to be of a study
    /// on the same slice with the same elements.
    pub fn read(
        &self,
        shown: &Shown,
        nodes: &[DVec3],
        values: &[f64],
    ) -> Result<Vec<[f64; 6]>, AnalysisError> {
        let slack = 1e-6 * self.mesh.size();
        let same = nodes.len() == shown.nodes.len()
            && values.len() == nodes.len()
            && nodes
                .iter()
                .zip(&shown.nodes)
                .all(|(a, b)| a.distance(*b) <= slack);
        if !same {
            return Err(AnalysisError::Condition(
                "the temperatures are of another slice, or of other elements: compute both studies \
                 on the same slice and the same mesh"
                    .into(),
            ));
        }
        let mut at: BTreeMap<(u32, u32), f64> = BTreeMap::new();
        for (&(t, k, s), v) in shown.from.iter().zip(values) {
            if s == 0 {
                let node = self.mesh.triangles[t as usize][usize::from(k)];
                at.insert((self.mesh.bodies[t as usize], node), *v);
            }
        }
        let all = self.mesh.triangles.iter().zip(&self.mesh.bodies);
        Ok(all.map(|(own, b)| own.map(|n| at[&(*b, n)])).collect())
    }
}

impl Shown {
    /// What `of` says at a triangle and a node of it, for every drawn node.
    pub(crate) fn values<T>(&self, of: impl Fn(usize, usize) -> T) -> Vec<T> {
        let own = self.from.iter();
        own.map(|&(t, k, _)| of(t as usize, usize::from(k)))
            .collect()
    }

    /// The same for a vector in the plane.
    pub(crate) fn vectors(&self, of: impl Fn(usize, usize) -> [f64; 2]) -> Vec<DVec3> {
        let one = |&(t, k, s): &(u32, u8, u16)| {
            let [x, y] = of(t as usize, usize::from(k));
            self.ways[usize::from(s)] * DVec3::new(x, y, 0.0)
        };
        self.from.iter().map(one).collect()
    }

    /// The same for a stress `xx yy zz xy`, as `xx yy zz yz xz xy` in space.
    pub(crate) fn stresses(&self, of: impl Fn(usize, usize) -> [f64; 4]) -> Vec<[f64; 6]> {
        let one = |&(t, k, s): &(u32, u8, u16)| {
            let [x, y, z, xy] = of(t as usize, usize::from(k));
            let way = self.ways[usize::from(s)];
            let own = DMat3::from_cols(
                DVec3::new(x, xy, 0.0),
                DVec3::new(xy, y, 0.0),
                DVec3::new(0.0, 0.0, z),
            );
            let out = way * own * way.transpose();
            [
                out.x_axis.x,
                out.y_axis.y,
                out.z_axis.z,
                out.y_axis.z,
                out.x_axis.z,
                out.x_axis.y,
            ]
        };
        self.from.iter().map(one).collect()
    }
}
