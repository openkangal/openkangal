// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress below the skin that counts at a notch, read from the nodes of a
//! mesh (docs/design/fatigue.md, "Notches").

use super::cloud::Cloud;
use super::Reading;
use crate::error::{positive, FatigueError};
use glam::DVec3;
use kangal_geom::bvh::Bvh;
use kangal_geom::geom::{ray_triangle, Ray, Tri};
use kangal_geom::parallel::map;
use kangal_post::von_mises;
use std::collections::BTreeMap;

/// Only places with more than this part of the largest stress of the body
/// are looked at: elsewhere no crack starts first.
const HIGH: f64 = 0.5;
/// A stress that falls by less than this over the length counts as it is.
const LEVEL: f64 = 0.05;
/// Of the mean over a way: so many places, the ends counting half.
const PLACES: usize = 9;
/// Nodes further than this part of the length from each other do not show how
/// the stress falls.
const FINE: f64 = 0.5;

/// The mesh of one body.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub nodes: &'a [DVec3],
    /// Its skin, outwards.
    pub triangles: &'a [[u32; 3]],
}

/// The values some nodes take from others.
type Row = Vec<(u32, f64)>;

/// What the nodes at notches count instead of their own stress.
#[derive(Clone, Debug, Default)]
pub struct Support {
    rows: Vec<(u32, Row)>,
    /// Nodes where the stress falls fast and the mesh is too coarse to say how
    /// fast: they keep their own.
    pub coarse: usize,
    /// Those of them that carry more than any node the mesh is fine enough for.
    pub decides: bool,
    /// How far apart nodes may be there, mm.
    pub wanted: f64,
    /// Nodes in walls so thin that the way was cut at their middle.
    pub thin: usize,
}

/// What was found at one node of the skin.
enum Found {
    Level,
    Coarse,
    Falls { row: Row, reach: f64, thin: bool },
}

fn sum(row: &[(u32, f64)], field: &[[f64; 6]]) -> [f64; 6] {
    let mut out = [0.0; 6];
    for (i, times) in row {
        for (o, s) in out.iter_mut().zip(&field[*i as usize]) {
            *o += times * s;
        }
    }
    out
}

struct Skin<'a> {
    body: Body<'a>,
    /// Into the body at each node; nothing inside it.
    inwards: Vec<Option<DVec3>>,
    tree: Bvh,
}

impl<'a> Skin<'a> {
    fn new(body: Body<'a>) -> Skin<'a> {
        let mut out = vec![DVec3::ZERO; body.nodes.len()];
        let corners = |t: &[u32; 3]| t.map(|n| body.nodes[n as usize]);
        let boxes: Vec<(DVec3, DVec3)> = (body.triangles.iter())
            .map(|t| {
                let [a, b, c] = corners(t);
                for n in t {
                    out[*n as usize] += (b - a).cross(c - a);
                }
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        Skin {
            body,
            inwards: out.iter().map(|n| (-*n).try_normalize()).collect(),
            tree: Bvh::new(&boxes),
        }
    }

    /// How thick the wall is under the node `p`; endless when no other side is
    /// found.
    fn wall(&self, p: DVec3, inwards: DVec3, small: f64) -> f64 {
        // Beside the node, which may lie over a corner of triangles.
        let (side, other) = inwards.any_orthonormal_pair();
        let ray = Ray {
            origin: p + small * (inwards + 0.37 * side + 0.61 * other),
            dir: inwards,
        };
        let mut nearest = f64::INFINITY;
        self.tree.query(
            &ray,
            |_| 0.0,
            |t| {
                let own = Tri {
                    p: self.body.triangles[t].map(|n| self.body.nodes[n as usize]),
                    normal: DVec3::ZERO,
                    face: 0,
                };
                if let Some(far) = ray_triangle(&ray, &own) {
                    nearest = nearest.min(far + small);
                }
            },
        );
        nearest
    }
}

impl Support {
    /// For the static cases `fields` of one body. `length` is that of its
    /// material, mm.
    pub fn of(
        body: Body,
        fields: &[&[[f64; 6]]],
        reading: Reading,
        length: f64,
    ) -> Result<Support, FatigueError> {
        positive(length, "the length at which a notch is felt")?;
        let count = body.nodes.len();
        let known = body
            .triangles
            .iter()
            .flatten()
            .all(|n| (*n as usize) < count);
        if !known || fields.iter().any(|f| f.len() != count) {
            return Err(FatigueError::BadInput(
                "the stresses at the nodes of a body",
            ));
        }
        let skin = Skin::new(body);
        let cloud = Cloud::new(body.nodes, (0..count as u32).collect());
        // The largest of the cases at each node, and which it is.
        let sizes: Vec<(f64, usize)> = map(count, |i| {
            let all = fields.iter().enumerate();
            let of = all.map(|(c, f)| (von_mises(&f[i]), c));
            of.fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a })
        });
        let most = sizes.iter().map(|s| s.0).fold(0.0, kangal_field::larger);
        let high = |i: &usize| skin.inwards[*i].is_some() && sizes[*i].0 > HIGH * most;
        let looked: Vec<usize> = (0..count).filter(high).collect();
        let found = map(looked.len(), |k| {
            let node = looked[k];
            let field = fields[sizes[node].1];
            at_node(&skin, &cloud, (node, sizes[node].0), field, reading, length)
        });
        let mut out = Support {
            wanted: FINE * length,
            ..Support::default()
        };
        let mut reaches = vec![0.0; count];
        let (mut hidden, mut seen) = (0.0f64, 0.0f64);
        for (node, found) in looked.into_iter().zip(found) {
            match found {
                Found::Level => seen = seen.max(sizes[node].0),
                Found::Coarse => {
                    out.coarse += 1;
                    hidden = hidden.max(sizes[node].0);
                }
                Found::Falls { row, reach, thin } => {
                    seen = seen.max(von_mises(&sum(&row, fields[sizes[node].1])));
                    out.thin += usize::from(thin);
                    reaches[node] = reach;
                    out.rows.push((node as u32, row));
                }
            }
        }
        out.decides = hidden > seen;
        out.take_with(&skin, &reaches);
        Ok(out)
    }

    /// Nodes inside, as near below a notch as its stress is read: what the
    /// skin counts there holds for them too, else they would be the worst.
    fn take_with(&mut self, skin: &Skin, reaches: &[f64]) {
        let most = reaches.iter().copied().fold(0.0, kangal_field::larger);
        if most <= 0.0 {
            return;
        }
        let nodes = skin.body.nodes;
        let mut place = vec![usize::MAX; nodes.len()];
        for (k, (node, _)) in self.rows.iter().enumerate() {
            place[*node as usize] = k;
        }
        let cloud = Cloud::new(nodes, self.rows.iter().map(|r| r.0).collect());
        let above = map(nodes.len(), |i| {
            if skin.inwards[i].is_some() {
                return None;
            }
            // The nearest one can stand beside it.
            let near = cloud.within(nodes[i], 1.5 * most);
            let (_, own) = *near.first()?;
            let own = own as usize;
            let depth = (nodes[i] - nodes[own]).dot(skin.inwards[own]?);
            (depth <= reaches[own]).then_some(place[own])
        });
        for (i, k) in above.into_iter().enumerate() {
            if let Some(k) = k {
                let row = self.rows[k].1.clone();
                self.rows.push((i as u32, row));
            }
        }
    }

    /// Does no node count less than its own stress?
    pub fn is_nothing(&self) -> bool {
        self.rows.is_empty()
    }

    /// `field`, one value for each node of the body, as it counts.
    pub fn applied(&self, field: &[[f64; 6]]) -> Vec<[f64; 6]> {
        let mut out = field.to_vec();
        for (node, row) in &self.rows {
            out[*node as usize] = sum(row, field);
        }
        out
    }
}

fn at_node(
    skin: &Skin,
    cloud: &Cloud,
    (node, size): (usize, f64),
    field: &[[f64; 6]],
    reading: Reading,
    length: f64,
) -> Found {
    let p = skin.body.nodes[node];
    let Some(inwards) = skin.inwards[node] else {
        return Found::Level;
    };
    let start = FINE * length;
    // The next node below the skin, not beside it on the skin.
    let below = |count: usize| {
        let near = cloud.near(p, count, start).into_iter();
        let mut deep = near.filter(|(far, i)| {
            let away = skin.body.nodes[*i as usize] - p;
            *far > 0.0 && away.dot(inwards) > 0.5 * far
        });
        deep.next()
    };
    let Some((spacing, _)) = below(64).or_else(|| below(1024)) else {
        return Found::Coarse;
    };
    let read = |depth: f64, times: f64, out: &mut BTreeMap<u32, f64>| match depth > 0.0 {
        true => cloud.read(p + depth * inwards, start, times, out),
        false => *out.entry(node as u32).or_default() += times,
    };
    let counted = |out: BTreeMap<u32, f64>| -> (Row, f64) {
        let row: Row = out.into_iter().collect();
        let left = von_mises(&sum(&row, field)) / size;
        (row, left)
    };
    let mut first = BTreeMap::new();
    read(spacing, 1.0, &mut first);
    if (1.0 - counted(first).1) * length / spacing < LEVEL {
        return Found::Level;
    }
    if spacing > FINE * length {
        return Found::Coarse;
    }
    let way = match reading {
        Reading::Line => 2.0 * length,
        Reading::Point => 0.5 * length,
    };
    let middle = 0.5 * skin.wall(p, inwards, 1e-3 * spacing);
    let end = way.min(middle);
    let mut row = BTreeMap::new();
    match reading {
        Reading::Point => read(end, 1.0, &mut row),
        Reading::Line => {
            let last = PLACES - 1;
            for i in 0..PLACES {
                let times = if i == 0 || i == last { 0.5 } else { 1.0 };
                let depth = end * i as f64 / last as f64;
                read(depth, times / last as f64, &mut row);
            }
        }
    }
    let (row, left) = counted(row);
    match left < 1.0 {
        true => Found::Falls {
            row,
            reach: match reading {
                Reading::Line => 0.5 * end,
                Reading::Point => end,
            },
            thin: middle < way,
        },
        false => Found::Level,
    }
}
