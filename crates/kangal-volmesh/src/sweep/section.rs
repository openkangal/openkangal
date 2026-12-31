// SPDX-License-Identifier: AGPL-3.0-or-later
//! The start of a sweep cut into squares and triangles: a regular grid when
//! its outline has four corners and opposite sides can be divided alike,
//! else the triangles of the mesher, two and two joined to squares where
//! these are good.

use super::ringed;
use super::way::Way;
use super::Unswept;
use crate::surface_mesh::{surface_mesh_of, SurfaceMesh};
use crate::{Bias, EdgeDivisions, HashMap, Joined, MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{CoEdge, EdgeId, FaceId, Solid};
use std::f64::consts::{FRAC_PI_2, PI};

/// The points of the start on one of its sides, as its loop runs.
#[derive(Clone, Debug)]
pub(crate) struct Rim {
    pub nodes: Vec<u32>,
    pub params: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Section {
    pub points: Vec<DVec3>,
    /// Three or four points each, anticlockwise seen from outside.
    pub cells: Vec<Vec<u32>>,
    /// For each loop its sides, as in [`Way::loops`].
    pub rims: Vec<Vec<Rim>>,
    /// What was done differently from what was asked.
    pub notes: Vec<String>,
}

/// The largest turn away from a right angle at the corners of a square made
/// of two triangles, degrees.
const SLANT: f64 = 50.0;

pub(crate) fn mesh(solid: &Solid, opts: &MeshOptions, way: &Way) -> Result<Section, Unswept> {
    let mut own = opts.clone();
    own.joined = Joined::default();
    let (holes, notes) = ringed::holes(solid, opts, way);
    let wider;
    let mut solid = solid;
    if !holes.is_empty() {
        (wider, own) = ringed::widened(solid, &own, way, &holes);
        solid = &wider;
    }
    let net = net(solid, &own, way.from)?;
    if let Some(sides) = four_sides(solid, way.from) {
        if let Some(found) = regular(solid, &own, way, &sides, &net) {
            return Ok(found);
        }
    }
    let rims = rims(way, &net);
    let cells = paired(&net);
    let mut out = Section {
        points: net.points,
        cells,
        rims,
        notes,
    };
    ringed::fill(&mut out, &holes);
    Ok(out)
}

fn net(solid: &Solid, opts: &MeshOptions, face: FaceId) -> Result<SurfaceMesh, MeshError> {
    let mut net = surface_mesh_of(solid, opts, &|f| f == face)?;
    // Points of other edges are not wanted: those of the start come first.
    let used = 1 + net
        .triangles
        .iter()
        .flatten()
        .max()
        .map_or(0, |n| *n as usize);
    net.points.truncate(used);
    Ok(net)
}

fn rims(way: &Way, net: &SurfaceMesh) -> Vec<Vec<Rim>> {
    let of = |c: CoEdge| {
        let mut rim = Rim {
            nodes: net.edges[c.edge].clone(),
            params: net.params[c.edge].clone(),
        };
        if c.reversed {
            rim.nodes.reverse();
            rim.params.reverse();
        }
        rim
    };
    let each = way.loops.iter();
    each.map(|l| l.iter().map(|link| of(link.low)).collect())
        .collect()
}

/// The sides of a face whose only loop turns by a right angle at four of its
/// corners and goes on nearly straight at the others: places in the loop.
pub(super) fn four_sides(solid: &Solid, face: FaceId) -> Option<[Vec<usize>; 4]> {
    let own = &solid.faces[face];
    let [ring] = own.loops.as_slice() else {
        return None;
    };
    let n = ring.len();
    let along = |c: CoEdge, at_end: bool| {
        let e = &solid.edges[c.edge];
        let t = if at_end == c.reversed { e.t0 } else { e.t1 };
        let way = e.curve.d1(t).normalize_or_zero();
        if c.reversed {
            -way
        } else {
            way
        }
    };
    // Turned by a right angle: an end; not at all: a side.
    let mut ends = Vec::new();
    for i in 0..n {
        let before = along(ring[(i + n - 1) % n], true);
        let after = along(ring[i], false);
        let corner = solid.vertices[solid.coedge_start(ring[i])];
        let normal = own.normal(own.surface.project(corner));
        let turn = before.cross(after).dot(normal).atan2(before.dot(after));
        match (turn / FRAC_PI_2).round() as i32 {
            1 => ends.push(i),
            0 => {}
            _ => return None,
        }
    }
    let [a, b, c, d] = ends[..] else {
        return None;
    };
    let from = |i: usize, to: usize| -> Vec<usize> {
        let count = (to + n - i - 1) % n + 1;
        (0..count).map(|k| (i + k) % n).collect()
    };
    Some([from(a, b), from(b, c), from(c, d), from(d, a)])
}

/// The grid between four sides. `None` when opposite sides cannot have the
/// same number of elements.
fn regular(
    solid: &Solid,
    opts: &MeshOptions,
    way: &Way,
    sides: &[Vec<usize>; 4],
    net: &SurfaceMesh,
) -> Option<Section> {
    let ring = &solid.faces[way.from].loops[0];
    let pieces = |side: &[usize]| -> usize {
        let each = side.iter().map(|i| net.edges[ring[*i].edge].len());
        each.map(|n| n.saturating_sub(1)).sum()
    };
    // Only the outline of the net is used from here on.
    let mut outline = SurfaceMesh {
        points: net.points.clone(),
        edges: net.edges.clone(),
        params: net.params.clone(),
        ..SurfaceMesh::default()
    };
    for pair in [[0, 2], [1, 3]] {
        let counts = pair.map(|s: usize| pieces(&sides[s]));
        let most = counts[0].max(counts[1]);
        for (s, count) in pair.into_iter().zip(counts) {
            if count == most {
                continue;
            }
            // The missing ones go to the longest edge nobody has divided.
            let own = |i: &&usize| crate::divisions::of_edge(&opts.divisions, ring[**i].edge);
            let free = sides[s].iter().filter(|i| own(i).is_none());
            let long = |i: &usize| super::links::length(solid, ring[*i].edge);
            let i = free.max_by(|a, b| long(a).total_cmp(&long(b)))?;
            let edge = ring[*i].edge;
            let had = net.edges[edge].len() - 1;
            divide(solid, &mut outline, edge, had + most - count)?;
        }
    }
    Some(grid(solid, way, sides, &outline))
}

/// Parts `edge` into `count` even pieces; the other edges keep their points.
/// Asked of the mesher as [`MeshOptions::divisions`], the pieces would count
/// as sizes wanted there, and the sides beside the edge be crowded towards it:
/// more pieces than their size asks for, or some longer than it.
fn divide(solid: &Solid, net: &mut SurfaceMesh, edge: EdgeId, count: usize) -> Option<()> {
    let even = EdgeDivisions {
        edge,
        count,
        bias: Bias::Even,
    };
    let points = crate::divisions::points(solid, &even).ok()?;
    let ends = [*net.edges[edge].first()?, *net.edges[edge].last()?];
    let first = net.points.len() as u32;
    let inner = &points[1..count];
    net.points.extend(inner.iter().map(|p| p.0));
    let mut nodes = vec![ends[0]];
    nodes.extend(first..first + inner.len() as u32);
    nodes.push(ends[1]);
    net.edges[edge] = nodes;
    net.params[edge] = points.iter().map(|p| p.1).collect();
    Some(())
}

fn grid(solid: &Solid, way: &Way, sides: &[Vec<usize>; 4], net: &SurfaceMesh) -> Section {
    let mut rims = rims(way, net);
    // The points of each side in order, both ends included.
    let run = |side: &Vec<usize>| -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for i in side {
            let own = &rims[0][*i].nodes;
            out.pop();
            out.extend(own);
        }
        out
    };
    let [low, last, mut high, mut first] = [0, 1, 2, 3].map(|s: usize| run(&sides[s]));
    high.reverse();
    first.reverse();
    let (n, m) = (low.len() - 1, last.len() - 1);
    let mut known: HashMap<u32, u32> = HashMap::default();
    let mut points: Vec<DVec3> = Vec::new();
    for v in low.iter().chain(&last).chain(&high).chain(&first) {
        known.entry(*v).or_insert_with(|| {
            points.push(net.points[*v as usize]);
            points.len() as u32 - 1
        });
    }
    let at = |v: u32| net.points[v as usize];
    let shares = |side: &[u32]| -> Vec<f64> {
        let mut out = vec![0.0];
        for w in side.windows(2) {
            out.push(out[out.len() - 1] + at(w[0]).distance(at(w[1])));
        }
        let whole = out[out.len() - 1];
        out.iter().map(|s| s / whole).collect()
    };
    let [ub, ut, vl, vr] = [&low, &high, &first, &last].map(|s| shares(s));
    let surface = &solid.faces[way.from].surface;
    let mut node = vec![vec![0u32; m + 1]; n + 1];
    for (i, column) in node.iter_mut().enumerate() {
        for (k, own) in column.iter_mut().enumerate() {
            let edge = match (i, k) {
                (_, 0) => Some(low[i]),
                (_, k) if k == m => Some(high[i]),
                (0, _) => Some(first[k]),
                (i, _) if i == n => Some(last[k]),
                _ => None,
            };
            if let Some(v) = edge {
                *own = known[&v];
                continue;
            }
            // Where the lines across meet when opposite sides are crowded
            // unlike.
            let (du, dv) = (ut[i] - ub[i], vr[k] - vl[k]);
            let u = (ub[i] + vl[k] * du) / (1.0 - du * dv);
            let v = vl[k] + u * dv;
            let blend = at(low[i]) * (1.0 - v)
                + at(high[i]) * v
                + at(first[k]) * (1.0 - u)
                + at(last[k]) * u
                - at(low[0]) * ((1.0 - u) * (1.0 - v))
                - at(low[n]) * (u * (1.0 - v))
                - at(high[0]) * ((1.0 - u) * v)
                - at(high[n]) * (u * v);
            *own = points.len() as u32;
            points.push(surface.closest(blend).1);
        }
    }
    let mut cells = Vec::with_capacity(n * m);
    for i in 0..n {
        for k in 0..m {
            // The loop runs anticlockwise: along `low`, then up.
            let [a, b] = [&node[i], &node[i + 1]];
            cells.push(vec![a[k], b[k], b[k + 1], a[k + 1]]);
        }
    }
    for rim in rims.iter_mut().flatten() {
        rim.nodes.iter_mut().for_each(|v| *v = known[v]);
    }
    Section {
        points,
        cells,
        rims,
        notes: Vec::new(),
    }
}

/// The triangles, two and two joined to squares, the best first.
fn paired(net: &SurfaceMesh) -> Vec<Vec<u32>> {
    let mut beside: HashMap<(u32, u32), usize> = HashMap::default();
    for (t, own) in net.triangles.iter().enumerate() {
        for k in 0..3 {
            beside.insert((own[k], own[(k + 1) % 3]), t);
        }
    }
    let mut all: Vec<(f64, [usize; 2], [u32; 4])> = Vec::new();
    for (t, own) in net.triangles.iter().enumerate() {
        for k in 0..3 {
            let [a, b, c] = [own[k], own[(k + 1) % 3], own[(k + 2) % 3]];
            let Some(&other) = beside.get(&(b, a)).filter(|o| **o > t) else {
                continue;
            };
            let far = net.triangles[other].iter().find(|v| **v != a && **v != b);
            let Some(&d) = far else { continue };
            let square = [a, d, b, c];
            let off = slant(square.map(|v| net.points[v as usize]));
            if off <= SLANT {
                all.push((off, [t, other], square));
            }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut taken = vec![false; net.triangles.len()];
    let mut cells = Vec::new();
    for (_, two, square) in all {
        if two.iter().all(|t| !taken[*t]) {
            two.iter().for_each(|t| taken[*t] = true);
            cells.push(square.to_vec());
        }
    }
    let left = net.triangles.iter().zip(&taken).filter(|(_, t)| !**t);
    cells.extend(left.map(|(own, _)| own.to_vec()));
    cells
}

/// How far the corners of a square turn from a right angle at most, degrees.
fn slant(p: [DVec3; 4]) -> f64 {
    let normal = (p[2] - p[0]).cross(p[3] - p[1]);
    let off = (0..4).map(|k| {
        let (next, before) = (p[(k + 1) % 4] - p[k], p[(k + 3) % 4] - p[k]);
        let angle = next.cross(before).dot(normal.normalize_or_zero());
        let angle = angle.atan2(next.dot(before));
        // Turned over, it counts as the other way round.
        let angle = if angle < 0.0 { 2.0 * PI + angle } else { angle };
        (angle - FRAC_PI_2).abs().to_degrees()
    });
    off.fold(0.0, kangal_field::larger)
}

#[cfg(test)]
#[path = "section_tests.rs"]
mod tests;
