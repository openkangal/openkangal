// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points on the skins of the bodies: corners first, then points on
//! edges, then those on faces. Where bodies touch, a point of the later one
//! that nearly coincides with one of the earlier is left out, so one set of
//! points stands for both skins.

use super::near::{Jitter, PointTree};
use super::shape::BodyShape;
use super::{SpaceBody, SpaceOptions};
use crate::{surface_mesh, MeshError};
use glam::DVec3;
use kangal_geom::brep::EdgeId;

/// A point is shifted by this part of the size along the surface: points in
/// regular rows make elements without volume.
const SHIFT: f64 = 0.03;
/// Points of two skins on each other coincide nearer than this part of the
/// size.
const SAME: f64 = 0.55;

/// A point that has to stay on its surfaces.
#[derive(Clone, Debug)]
pub(super) struct Sample {
    pub at: DVec3,
    /// 0 a corner, 1 on an edge, 2 on a face.
    pub rank: u8,
    /// The body it was made for; the room comes after the last one.
    pub owner: u32,
    /// The surfaces it is known to lie on: owner and face.
    pub faces: Vec<(u32, u32)>,
}

/// A piece of an edge that has to be one of the mesh.
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub ends: [u32; 2],
    pub owner: u32,
    /// The edge of the body, or the line of the room.
    pub edge: u32,
}

#[derive(Default)]
pub(super) struct Sampled {
    pub points: Vec<Sample>,
    pub pieces: Vec<Piece>,
    /// Triangles of the skins with the size there.
    pub sizes: Vec<([DVec3; 3], f64)>,
}

/// The skins of `bodies`, in the order of rank.
pub(super) fn of_bodies(
    bodies: &[SpaceBody],
    shapes: &[BodyShape],
    opts: &SpaceOptions,
) -> Result<Sampled, MeshError> {
    let mut all = Sampled::default();
    let mut jitter = Jitter::new();
    for (b, body) in bodies.iter().enumerate() {
        one_body(b as u32, body, &shapes[b], &mut jitter, &mut all)?;
        if opts.stop.is_some_and(|stop| stop()) {
            return Err(MeshError::Stopped);
        }
    }
    let sizes = std::mem::take(&mut all.sizes);
    // The size around each point, for what is the same place.
    let mut around = vec![f64::INFINITY; all.points.len()];
    for p in &all.pieces {
        let [a, b] = p.ends.map(|v| v as usize);
        let l = all.points[a].at.distance(all.points[b].at);
        around[a] = around[a].min(l);
        around[b] = around[b].min(l);
    }
    let by_size = PointTree::new(&sizes.iter().map(|(t, _)| t[0]).collect::<Vec<_>>());
    let gap: Vec<f64> = (all.points.iter().zip(&around))
        .map(|(p, a)| {
            let near = by_size
                .nearest(p.at)
                .map_or(f64::INFINITY, |(t, _)| sizes[t].1);
            SAME * a.min(near)
        })
        .collect();
    let signed = |owner: u32, p: DVec3| shapes[owner as usize].signed(p, opts.touch);
    let mut out = keep_apart(all, &gap, &signed);
    out.sizes = sizes;
    Ok(out)
}

/// Leaves out every point that lies on the surface of an earlier one of
/// another owner nearer than its gap. `signed` is 0 on the surface of an
/// owner.
pub(super) fn keep_apart(all: Sampled, gap: &[f64], signed: &dyn Fn(u32, DVec3) -> f64) -> Sampled {
    let mut order: Vec<usize> = (0..all.points.len()).collect();
    order.sort_by_key(|i| (all.points[*i].rank, all.points[*i].owner));
    let mut kept: Vec<usize> = Vec::new();
    let mut number = vec![u32::MAX; all.points.len()];
    let mut start = 0;
    while start < order.len() {
        let key = |i: usize| (all.points[i].rank, all.points[i].owner);
        let own = key(order[start]);
        let end = start
            + order[start..]
                .iter()
                .take_while(|i| key(**i) == own)
                .count();
        let places: Vec<DVec3> = kept.iter().map(|i| all.points[*i].at).collect();
        let tree = PointTree::new(&places);
        for &i in &order[start..end] {
            let p = &all.points[i];
            let same = tree.within(p.at, gap[i]).into_iter().any(|k| {
                let other = all.points[kept[k]].owner;
                other != p.owner && signed(other, p.at) == 0.0
            });
            if !same {
                number[i] = kept.len() as u32;
                kept.push(i);
            }
        }
        start = end;
    }
    let there = |p: &&Piece| p.ends.iter().all(|v| number[*v as usize] != u32::MAX);
    let pieces = all.pieces.iter().filter(there).map(|p| Piece {
        ends: p.ends.map(|v| number[v as usize]),
        ..*p
    });
    let pieces = pieces.collect();
    let mut points: Vec<Option<Sample>> = all.points.into_iter().map(Some).collect();
    Sampled {
        points: kept.into_iter().filter_map(|i| points[i].take()).collect(),
        pieces,
        sizes: Vec::new(),
    }
}

fn one_body(
    owner: u32,
    body: &SpaceBody,
    shape: &BodyShape,
    jitter: &mut Jitter,
    out: &mut Sampled,
) -> Result<(), MeshError> {
    let skin = surface_mesh(body.solid, &body.options)?;
    let first = out.points.len();
    let count = skin.points.len();
    let mut around = vec![f64::INFINITY; count];
    let mut faces: Vec<Vec<(u32, u32)>> = vec![Vec::new(); count];
    for (t, face) in skin.triangles.iter().zip(&skin.faces) {
        let p = t.map(|v| skin.points[v as usize]);
        let sides = [
            p[0].distance(p[1]),
            p[1].distance(p[2]),
            p[2].distance(p[0]),
        ];
        out.sizes.push((p, (sides[0] + sides[1] + sides[2]) / 3.0));
        for v in t {
            let v = *v as usize;
            around[v] = around[v].min(sides[0].min(sides[1]).min(sides[2]));
            let on = (owner, *face as u32);
            if !faces[v].contains(&on) {
                faces[v].push(on);
            }
        }
    }
    let mut edge: Vec<Option<EdgeId>> = vec![None; count];
    let mut rank = vec![2u8; count];
    for (e, chain) in skin.edges.iter().enumerate() {
        for (k, v) in chain.iter().enumerate() {
            let v = *v as usize;
            let end = k == 0 || k + 1 == chain.len();
            rank[v] = if end { 0 } else { rank[v].min(1) };
            edge[v] = Some(e);
        }
        out.pieces.extend(chain.windows(2).map(|w| Piece {
            ends: [w[0], w[1]].map(|v| first as u32 + v),
            owner,
            edge: e as u32,
        }));
    }
    for v in 0..count {
        let at = skin.points[v];
        let shifted = at + jitter.next() * (SHIFT * around[v].min(body.options.size));
        let at = match (rank[v], edge[v]) {
            (1, Some(e)) => shape.on_edge(e, shifted),
            (2, _) => {
                let (q, on) = shape.nearest(shifted);
                let same = on.iter().any(|f| faces[v].contains(&(owner, *f as u32)));
                if same {
                    q
                } else {
                    at
                }
            }
            _ => at,
        };
        out.points.push(Sample {
            at,
            rank: rank[v],
            owner,
            faces: std::mem::take(&mut faces[v]),
        });
    }
    Ok(())
}
