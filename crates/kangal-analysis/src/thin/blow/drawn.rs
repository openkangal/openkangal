// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies of a blow as they are drawn: walls with both their sides, solids
//! with their skin, bars with their outline.

use super::bars::Lined;
use crate::structure::BodyRange;
use crate::thin::mixed::{MixedPart, SolidPart};
use crate::thin::ThinPart;
use glam::{DQuat, DVec3};
use kangal_impact::Fields;
use std::collections::BTreeMap;

/// The outer sides of the triangles, in the direction these have them.
pub(super) fn rims(triangles: &[[u32; 3]]) -> Vec<[u32; 2]> {
    let mut sides: BTreeMap<[u32; 2], ([u32; 2], usize)> = BTreeMap::new();
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let own = sides.entry([a.min(b), a.max(b)]).or_insert(([a, b], 0));
            own.1 += 1;
        }
    }
    let alone = sides.into_values().filter(|s| s.1 == 1);
    alone.map(|s| s.0).collect()
}

/// The walls of one part: both sides of its middle.
pub(super) struct Walls {
    points: Vec<DVec3>,
    triangles: Vec<[u32; 3]>,
    normals: Vec<DVec3>,
    /// At each point the mean of its triangles.
    thickness: Vec<f64>,
    rims: Vec<[u32; 2]>,
}

fn normals(points: &[DVec3], triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let mut out = vec![DVec3::ZERO; points.len()];
    for t in triangles {
        let [a, b, c] = t.map(|n| points[n as usize]);
        let across = (b - a).cross(c - a);
        t.iter().for_each(|n| out[*n as usize] += across);
    }
    out.into_iter().map(DVec3::normalize_or_zero).collect()
}

impl Walls {
    fn of(part: &ThinPart) -> Walls {
        let middle = &part.mesh.middle;
        let mut sum = vec![[0.0; 2]; middle.points.len()];
        for (t, h) in middle.triangles.iter().zip(&middle.thickness) {
            for n in t {
                sum[*n as usize][0] += h;
                sum[*n as usize][1] += 1.0;
            }
        }
        Walls {
            normals: normals(&middle.points, &middle.triangles),
            thickness: sum.iter().map(|s| s[0] / s[1]).collect(),
            rims: rims(&middle.triangles),
            points: middle.points.clone(),
            triangles: middle.triangles.clone(),
        }
    }

    /// Two nodes for each point, the upper one first.
    fn nodes(&self) -> impl Iterator<Item = DVec3> + '_ {
        let each = self.points.iter().zip(&self.normals).zip(&self.thickness);
        each.flat_map(|((x, up), h)| [0.5f64, -0.5].map(|s| *x + s * h * *up))
    }

    /// Outwards, with nodes counted from `first`.
    fn skin(&self, first: u32) -> impl Iterator<Item = [u32; 3]> + '_ {
        let (top, low) = (move |n: u32| first + 2 * n, move |n: u32| first + 2 * n + 1);
        let sides = self.triangles.iter();
        let sides =
            sides.flat_map(move |&[a, b, c]| [[top(a), top(b), top(c)], [low(a), low(c), low(b)]]);
        let ends = self
            .rims
            .iter()
            .flat_map(move |&[a, b]| [[top(a), low(a), low(b)], [top(a), low(b), top(b)]]);
        sides.chain(ends)
    }

    /// How its nodes moved when its points did so: `displacement` has three values
    /// each.
    fn moved(&self, displacement: &[f64]) -> Vec<DVec3> {
        let by: Vec<DVec3> = (displacement.chunks_exact(3))
            .map(DVec3::from_slice)
            .collect();
        let now: Vec<DVec3> = self.points.iter().zip(&by).map(|(x, u)| *x + *u).collect();
        let ups = normals(&now, &self.triangles);
        let turned = ups.iter().zip(&self.normals).zip(&self.thickness);
        by.iter()
            .zip(turned)
            .flat_map(|(u, ((now, drawn), h))| [0.5f64, -0.5].map(|s| *u + s * h * (*now - *drawn)))
            .collect()
    }
}

impl Lined {
    /// The outline at every point, line after line: the point, and the way from it.
    fn arms(&self) -> impl Iterator<Item = (usize, DVec3)> + '_ {
        self.outline.iter().flat_map(move |line| {
            self.axes
                .iter()
                .enumerate()
                .flat_map(move |(n, [y, z])| line.iter().map(move |p| (n, *y * p[0] + *z * p[1])))
        })
    }

    fn skin(&self, mut first: u32) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        for line in &self.outline {
            let around = line.len() as u32;
            let pieces = self.points.len() as u32 - 1;
            for k in 0..pieces {
                for i in 0..around {
                    let from = first + k * around;
                    let [a, b] = [from + i, from + (i + 1) % around];
                    out.extend([[a, b, b + around], [a, b + around, a + around]]);
                }
            }
            first += around * (pieces + 1);
        }
        out
    }
}

/// One body.
pub(super) enum Drawn {
    Walls(Walls),
    Solid {
        nodes: Vec<DVec3>,
        skin: Vec<[u32; 3]>,
        elements: usize,
    },
    /// Its outline at each of its points.
    Bar(Lined),
}

/// Each value for both nodes of a point.
fn both<T: Copy>(all: &[T]) -> Vec<T> {
    all.iter().flat_map(|v| [*v; 2]).collect()
}

impl Drawn {
    /// `lines`: those of the bars that are still to come.
    pub fn of(part: &MixedPart, lines: &mut impl Iterator<Item = Lined>) -> Option<Drawn> {
        match part {
            MixedPart::Wall { part, .. } => Some(Drawn::Walls(Walls::of(part))),
            MixedPart::Solid(SolidPart { mesh, .. }) => Some(Drawn::Solid {
                nodes: mesh.mesh.nodes.iter().copied().map(DVec3::from).collect(),
                skin: crate::skin::skin(&mesh.mesh),
                elements: mesh.elements(),
            }),
            MixedPart::Bar(_) => lines.next().map(Drawn::Bar),
        }
    }

    pub fn nodes(&self) -> Vec<DVec3> {
        match self {
            Drawn::Walls(own) => own.nodes().collect(),
            Drawn::Solid { nodes, .. } => nodes.clone(),
            Drawn::Bar(own) => own.arms().map(|(n, arm)| own.points[n] + arm).collect(),
        }
    }

    pub fn elements(&self) -> usize {
        match self {
            Drawn::Walls(own) => own.triangles.len(),
            Drawn::Solid { elements, .. } => *elements,
            Drawn::Bar(own) => own.points.len() - 1,
        }
    }

    /// Of the wall at each node; nothing in others.
    pub fn thickness(&self) -> Vec<f64> {
        match self {
            Drawn::Walls(own) => both(&own.thickness),
            Drawn::Solid { nodes, .. } => vec![0.0; nodes.len()],
            Drawn::Bar(own) => own.arms().map(|_| 0.0).collect(),
        }
    }

    pub fn moved(&self, now: &Fields) -> Vec<DVec3> {
        match self {
            Drawn::Walls(own) => own.moved(&now.displacement),
            Drawn::Solid { .. } => (now.displacement.chunks_exact(3))
                .map(DVec3::from_slice)
                .collect(),
            Drawn::Bar(own) => (own.arms())
                .map(|(n, arm)| {
                    let turned = DVec3::from_array(now.turned[n]);
                    let turned = DQuat::from_scaled_axis(turned) * arm;
                    DVec3::from_slice(&now.displacement[3 * n..3 * n + 3]) + turned - arm
                })
                .collect(),
        }
    }

    /// The stress; the more strained side of a wall is told for both.
    pub fn stress(&self, now: &Fields) -> Vec<[f64; 6]> {
        match self {
            Drawn::Walls(_) => both(&now.stress),
            Drawn::Solid { .. } => now.stress.clone(),
            Drawn::Bar(own) => own.arms().map(|(n, _)| now.stress[n]).collect(),
        }
    }

    pub fn plastic(&self, now: &Fields) -> Vec<f64> {
        match self {
            Drawn::Walls(_) => both(&now.plastic_strain),
            Drawn::Solid { .. } => now.plastic_strain.clone(),
            Drawn::Bar(own) => own.arms().map(|(n, _)| now.plastic_strain[n]).collect(),
        }
    }

    fn skin(&self, first: u32) -> Vec<[u32; 3]> {
        match self {
            Drawn::Walls(own) => own.skin(first).collect(),
            Drawn::Solid { skin, .. } => skin.iter().map(|t| t.map(|n| n + first)).collect(),
            Drawn::Bar(own) => own.skin(first),
        }
    }
}

/// The skin of all of them, and what of it belongs to each.
pub(super) fn skin(drawn: &[Drawn]) -> (Vec<[u32; 3]>, Vec<BodyRange>) {
    let (mut skin, mut bodies) = (Vec::new(), Vec::with_capacity(drawn.len()));
    let mut first = 0;
    for own in drawn {
        let from = skin.len();
        skin.extend(own.skin(first as u32));
        let count = own.thickness().len();
        bodies.push(BodyRange {
            nodes: first..first + count,
            skin: from..skin.len(),
        });
        first += count;
    }
    (skin, bodies)
}
