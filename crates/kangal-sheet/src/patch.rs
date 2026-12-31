// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shell triangle without turning unknowns, after Flores and Oñate 2005
//! ("Improvements in the membrane behaviour of the three node rotation-free
//! BST shell triangle using an assumed strain approach", the element EBST).
//!
//! The triangle and its three neighbours are laid under one curved surface.
//! At the middle of each side the slopes of that surface depend on the
//! triangle and the neighbour across that side only. The stretch of the
//! triangle is the mean of the three metrics there; its curvature is how the
//! three slopes lean against the normal of the triangle. The strain through
//! the thickness is `C(z) = metric + 2 z thinning curvature`.
//!
//! The curvature is made of the places of the six nodes, each with a weight,
//! along the normal ([`Patch::bends`]). Those that follow from the slopes are
//! right on even meshes; on uneven ones they mix bending with twist, and a
//! plate gets up to a quarter too high a frequency, however small the
//! triangles. [`Patch::drawn`] takes the weights that give every surface of the
//! second degree its curvature (docs/design/walls-in-a-blow.md).
//!
//! Side `i` lies across from corner `i`. A free side has the slopes of the
//! triangle itself, so it does not bend across.

use crate::layer::{answer, Answer, Memory};
use crate::Metal;
use glam::DVec3;

type V2 = [f64; 2];
type V3 = [f64; 3];

/// What a side adds that has lost its neighbour: the metric and the
/// curvature it had then, so that a cut changes no strain by itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lost {
    metric: V3,
    curvature: V3,
}

#[derive(Clone, Debug)]
pub struct Patch {
    /// The corners, then the neighbour across each side.
    pub nodes: [u32; 6],
    pub has: [bool; 3],
    /// The mirror behind which the neighbour lies, of those of the blank.
    pub mirror: [Option<u8>; 3],
    pub area: f64,
    /// The smallest height.
    pub height: f64,
    /// Slopes of the corner shares over the flat triangle.
    grad: [V2; 3],
    /// Slopes at the middle of each side: of the corners and the neighbour.
    side: [[V2; 4]; 3],
    /// What the place of each node adds to the curvatures `[11, 22, 12]`
    /// along the normal.
    bends: [[f64; 6]; 3],
    lost: Lost,
}

/// What a patch pushes, and what it is like.
pub struct Pushed {
    /// On its six nodes.
    pub forces: [DVec3; 6],
    /// Its thickness over the first one.
    pub thinned: f64,
    pub layers: Vec<Answer>,
}

fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The part of a side in the metric.
fn stretch(slope: &[DVec3; 2]) -> V3 {
    [
        slope[0].length_squared() / 3.0,
        slope[1].length_squared() / 3.0,
        slope[0].dot(slope[1]) / 3.0,
    ]
}

/// The slopes of the six shares at the middle of side `i`: of the corners and
/// of the neighbour across it, over the two coordinates of the triangle.
fn slopes(i: usize) -> [V2; 4] {
    let (x, y) = [(0.5, 0.5), (0.0, 0.5), (0.5, 0.0)][i];
    let z = 1.0 - x - y;
    let across = [[0.5 - z, 0.5 - z], [x - 0.5, 0.0], [0.0, y - 0.5]][i];
    [
        [y - 1.0, x - 1.0],
        [1.0 - y, 1.0 - x - 2.0 * y],
        [1.0 - 2.0 * x - y, 1.0 - x],
        across,
    ]
}

/// The weights of the curvature that follow from the slopes at the sides.
fn by_slopes(grad: &[V2; 3], side: &[[V2; 4]; 3]) -> [[f64; 6]; 3] {
    let mut out = [[0.0; 6]; 3];
    for (i, (g, own)) in grad.iter().zip(side).enumerate() {
        for (k, s) in own.iter().enumerate() {
            let node = if k < 3 { k } else { 3 + i };
            out[0][node] += 2.0 * g[0] * s[0];
            out[1][node] += 2.0 * g[1] * s[1];
            out[2][node] += g[0] * s[1] + g[1] * s[0];
        }
    }
    out
}

/// The weights that give a surface of the second degree through the six places
/// its curvature, or `None` where they lie so that no such surface is certain.
fn by_surface(at: &[V2; 6], area: f64) -> Option<[[f64; 6]; 3]> {
    /// The rows are of size 1; a smaller pivot makes the weights too large.
    const CERTAIN: f64 = 0.05;
    let size = area.sqrt();
    let middle = [0, 1].map(|k| (at[0][k] + at[1][k] + at[2][k]) / 3.0);
    // One row for each node, and beside them what turns them into 1.
    let mut m = [[0.0; 12]; 6];
    for (n, (row, p)) in m.iter_mut().zip(at).enumerate() {
        let (x, y) = ((p[0] - middle[0]) / size, (p[1] - middle[1]) / size);
        row[..6].copy_from_slice(&[1.0, x, y, 0.5 * x * x, 0.5 * y * y, x * y]);
        row[6 + n] = 1.0;
    }
    for k in 0..6 {
        let best = (k..6).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs()))?;
        if !(m[best][k].abs() > CERTAIN) {
            return None;
        }
        m.swap(k, best);
        let pivot = m[k][k];
        m[k].iter_mut().for_each(|v| *v /= pivot);
        let own = m[k];
        for (_, row) in m.iter_mut().enumerate().filter(|r| r.0 != k) {
            let part = row[k];
            row.iter_mut().zip(own).for_each(|(v, o)| *v -= part * o);
        }
    }
    // The slopes at the sides count the curvature the other way round.
    Some([3, 4, 5].map(|row| std::array::from_fn(|n| -m[row][6 + n] / area)))
}

impl Patch {
    /// `at`: the flat places of the six nodes, neighbours behind a mirror
    /// already mirrored. `None` for a triangle without an area.
    pub fn new(
        nodes: [u32; 6],
        has: [bool; 3],
        mirror: [Option<u8>; 3],
        at: &[V2; 6],
    ) -> Option<Patch> {
        let edge = |a: usize, b: usize| [at[b][0] - at[a][0], at[b][1] - at[a][1]];
        let (u, v) = (edge(0, 1), edge(0, 2));
        let area = 0.5 * (u[0] * v[1] - u[1] * v[0]);
        let sides = [edge(1, 2), edge(2, 0), edge(0, 1)];
        let longest = sides
            .iter()
            .map(|s| dot(*s, *s).sqrt())
            .fold(0.0, kangal_field::larger);
        if !(area > 1e-9 * longest * longest) {
            return None;
        }
        // The side across from a corner, turned by a right angle.
        let grad = sides.map(|s| [-s[1] / (2.0 * area), s[0] / (2.0 * area)]);
        let side: [[V2; 4]; 3] = std::array::from_fn(|i| {
            let plain = [grad[0], grad[1], grad[2], [0.0; 2]];
            if !has[i] {
                return plain;
            }
            let own = slopes(i);
            let places = [at[0], at[1], at[2], at[3 + i]];
            // Rows: along the two coordinates; columns: x and y.
            let mut j = [[0.0; 2]; 2];
            for (s, p) in own.iter().zip(places) {
                for a in 0..2 {
                    for b in 0..2 {
                        j[a][b] += s[a] * p[b];
                    }
                }
            }
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if !(det > 0.1 * area) {
                // Four corners this badly placed say nothing of the slopes.
                return plain;
            }
            own.map(|s| {
                [
                    (j[1][1] * s[0] - j[0][1] * s[1]) / det,
                    (j[0][0] * s[1] - j[1][0] * s[0]) / det,
                ]
            })
        });
        Some(Patch {
            nodes,
            has,
            mirror,
            area,
            height: 2.0 * area / longest,
            grad,
            bends: by_slopes(&grad, &side),
            side,
            lost: Lost::default(),
        })
    }

    /// The same for a triangle of a surface that is drawn curved: `at` are the
    /// places in space, and there it is free of strain. A neighbour is laid into
    /// the plane of the triangle by turning it about their common side; the
    /// little that this gets wrong in the metric, and the curvature of the
    /// drawing, are taken off.
    pub fn drawn(nodes: [u32; 6], has: [bool; 3], at: &[DVec3; 6]) -> Option<Patch> {
        let along = (at[1] - at[0]).try_normalize()?;
        let up = along.cross(at[2] - at[0]).try_normalize()?;
        let across = up.cross(along);
        let flat = |p: DVec3| [(p - at[0]).dot(along), (p - at[0]).dot(across)];
        let mut places = at.map(flat);
        for i in (0..3).filter(|i| has[*i]) {
            let (a, b) = (at[(i + 1) % 3], at[(i + 2) % 3]);
            let edge = (b - a).try_normalize()?;
            let off = at[3 + i] - a;
            let far = off.dot(edge);
            let away = (off - far * edge).length();
            // The triangle lies on the left of its sides.
            places[3 + i] = flat(a + far * edge + away * edge.cross(up));
        }
        let mut out = Patch::new(nodes, has, [None; 3], &places)?;
        if has == [true; 3] {
            if let Some(bends) = by_surface(&places, out.area) {
                out.bends = bends;
            }
        }
        let (metric, bend) = out.shape(at, out.normal(at)?);
        for (k, flat) in [1.0, 1.0, 0.0].into_iter().enumerate() {
            out.lost.metric[k] = flat - metric[k];
            out.lost.curvature[k] = -bend[k];
        }
        Some(out)
    }

    /// Metric and curvature of the surface through the places.
    fn shape(&self, at: &[DVec3; 6], normal: DVec3) -> (V3, V3) {
        let (mut metric, mut bend) = (self.lost.metric, self.lost.curvature);
        for i in 0..3 {
            let own = stretch(&self.slope(i, at));
            metric.iter_mut().zip(own).for_each(|(m, o)| *m += o);
        }
        for (b, weights) in bend.iter_mut().zip(&self.bends) {
            // From a corner, so that far from the origin no digits are lost.
            let each = weights.iter().zip(at);
            *b += each.map(|(w, p)| w * (*p - at[0]).dot(normal)).sum::<f64>();
        }
        (metric, bend)
    }

    /// The two slopes of the surface at the middle of side `i`.
    fn slope(&self, i: usize, at: &[DVec3; 6]) -> [DVec3; 2] {
        let places = [at[0], at[1], at[2], at[3 + i]];
        let of = |b: usize| {
            let parts = self.side[i].iter().zip(places);
            parts.map(|(s, p)| s[b] * p).sum::<DVec3>()
        };
        [of(0), of(1)]
    }

    fn own_slope(&self, at: &[DVec3; 6]) -> [DVec3; 2] {
        let of = |b: usize| (0..3).map(|k| self.grad[k][b] * at[k]).sum::<DVec3>();
        [of(0), of(1)]
    }

    /// Of length 1; none for a triangle that is crushed.
    pub fn normal(&self, at: &[DVec3; 6]) -> Option<DVec3> {
        let own = self.own_slope(at);
        own[0].cross(own[1]).try_normalize()
    }

    /// The two axes in which it tells stresses, turned along with it and square to
    /// each other.
    pub fn axes(&self, at: &[DVec3; 6]) -> Option<[DVec3; 2]> {
        let [one, two] = self.own_slope(at);
        let (a, b, c) = (one.length_squared(), two.length_squared(), one.dot(two));
        // The root of the metric, taken out of the slopes.
        let root = (a * b - c * c).max(0.0).sqrt();
        let size = root * (a + b + 2.0 * root).sqrt();
        (size > 0.0).then(|| {
            [
                ((b + root) * one - c * two) / size,
                ((a + root) * two - c * one) / size,
            ]
        })
    }

    /// Metric and curvature it has now.
    pub fn state(&self, at: &[DVec3; 6]) -> Option<Lost> {
        let (metric, curvature) = self.shape(at, self.normal(at)?);
        Some(Lost { metric, curvature })
    }

    /// Gives it the metric and the curvature of `state` at these places. `None`
    /// when it is crushed there.
    pub fn take(&mut self, state: &Lost, at: &[DVec3; 6]) -> Option<()> {
        let own = self.state(at)?;
        for k in 0..3 {
            self.lost.metric[k] += state.metric[k] - own.metric[k];
            self.lost.curvature[k] += state.curvature[k] - own.curvature[k];
        }
        Some(())
    }

    /// Takes the neighbour across side `i` away; the strain stays.
    pub fn cut(&mut self, i: usize, at: &[DVec3; 6]) {
        let Some(normal) = self.normal(at) else {
            return;
        };
        let (metric, bend) = self.shape(at, normal);
        self.has[i] = false;
        self.mirror[i] = None;
        self.side[i] = [self.grad[0], self.grad[1], self.grad[2], [0.0; 2]];
        self.bends = by_slopes(&self.grad, &self.side);
        let (after, flatter) = self.shape(at, normal);
        for k in 0..3 {
            self.lost.metric[k] += metric[k] - after[k];
            self.lost.curvature[k] += bend[k] - flatter[k];
        }
    }

    /// `points`: height over the middle and share of each point through the
    /// thickness, in mm. `thinned`: the thickness of the step before over the
    /// first one. `None`: the triangle was crushed.
    pub fn push(
        &self,
        metal: &Metal,
        points: &[[f64; 2]],
        at: &[DVec3; 6],
        thinned: f64,
        memory: &mut [Memory],
    ) -> Option<Pushed> {
        let own = self.own_slope(at);
        let normal = self.normal(at)?;
        let (metric, bend) = self.shape(at, normal);
        // Forces and moments on the flat area.
        let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
        let (mut through, mut whole) = (0.0, 0.0);
        let mut layers = Vec::with_capacity(points.len());
        for ([z, share], memory) in points.iter().zip(memory) {
            let c = std::array::from_fn(|k| metric[k] + 2.0 * z * thinned * bend[k]);
            let a = answer(metal, c, memory)?;
            for k in 0..3 {
                force[k] += share * a.pushed[k] * self.area;
                moment[k] += share * z * a.pushed[k] * self.area * thinned;
            }
            through += share * a.through;
            whole += share;
            layers.push(a);
        }
        let mut out = [DVec3::ZERO; 6];
        for i in 0..3 {
            let s = self.slope(i, at);
            let pull = [
                (s[0] * force[0] + s[1] * force[2]) / 3.0,
                (s[0] * force[2] + s[1] * force[1]) / 3.0,
            ];
            for (k, b) in self.side[i].iter().enumerate() {
                let node = if k < 3 { k } else { 3 + i };
                out[node] += b[0] * pull[0] + b[1] * pull[1];
            }
        }
        // What leans on the normal, for the turn of the normal itself.
        let mut lean = DVec3::ZERO;
        for (n, out) in out.iter_mut().enumerate() {
            let [one, two, twist] = self.bends.map(|w| w[n]);
            let turn = one * moment[0] + two * moment[1] + 2.0 * twist * moment[2];
            *out += turn * normal;
            lean += turn * (at[n] - at[0]);
        }
        // The normal turns against the slopes of the triangle.
        let m = [
            own[0].length_squared(),
            own[1].length_squared(),
            own[0].dot(own[1]),
        ];
        let det = m[0] * m[1] - m[2] * m[2];
        let dual = [
            (own[0] * m[1] - own[1] * m[2]) / det,
            (own[1] * m[0] - own[0] * m[2]) / det,
        ];
        let turned = [-dual[0].dot(lean) * normal, -dual[1].dot(lean) * normal];
        for (node, g) in out.iter_mut().zip(self.grad) {
            *node += g[0] * turned[0] + g[1] * turned[1];
        }
        Some(Pushed {
            forces: out,
            thinned: (through / whole).exp(),
            layers,
        })
    }
}
