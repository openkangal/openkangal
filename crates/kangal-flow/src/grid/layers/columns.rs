// SPDX-License-Identifier: AGPL-3.0-or-later
//! The columns of flat cells between the wall and the cubes above it.
//!
//! Each corner of the pieces the cubes were cut with has a foot: the nearest point of the
//! wall. It belongs to the corner, not to the piece, so pieces that share an edge share the
//! side of the columns below it too, and the area of a loop hangs on the loop alone. The
//! cells close by this however bent their sides are. Where an edge finds no partner its
//! ends become their own feet: the side below it has no height, and nothing is left open.
//!
//! The pieces of one cube make one column. A column with a cell that would be turned over, or
//! lower than half of the first layer, becomes a part of the cube above it.

use super::super::assemble::NONE;
use super::super::joining::Sets;
use super::super::lines::Lines;
use super::super::links::Linked;
use super::super::polyhedron::Patch;
use super::super::rims::Rims;
use super::grown::{Grown, Owners};
use super::points::Points;
use super::{Layered, Why};
use crate::mesh::Mesh;
use crate::Place;
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

/// Pieces of one column, or of one piece of the boundary, look the same way within this
/// angle: its cosine.
pub(super) const FLAT: f64 = 0.9;
/// And columns that are joined within this one.
const ALIKE: f64 = 0.8;
/// A column with less than this share of the side of its cube joins one beside it.
const SMALL: f64 = 0.3;
/// Of the first layer, a lowest cell is no lower than this.
const LEAST: f64 = 0.5;

/// What lies behind the side of a column below an edge of its piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Behind {
    /// Nothing: the side has no height.
    Nothing,
    Piece(u32),
    /// The end of the room.
    Side(u8),
    /// The piece at the other end of a flow that repeats, this far away.
    Around(u32, DVec3),
}

/// A piece the cubes were cut with, above the wall.
pub(super) struct Piece {
    pub end: u32,
    /// Its corners, by their place in the points, anticlockwise seen from the wall.
    pub rim: Vec<u32>,
    pub behind: Vec<Behind>,
}

pub(in super::super) struct Columns {
    at: Vec<DVec3>,
    foot: Vec<DVec3>,
    pub(super) pieces: Vec<Piece>,
}

impl Columns {
    /// Over the walls that count as higher. Tells `linked` which of its ends stand on columns.
    pub fn new(linked: &mut Linked, kept: &[bool], walls: &Rims, lines: &Lines) -> Columns {
        let cells = linked.cell.iter().copied().fold(f64::INFINITY, f64::min);
        let mut points = Points::new(1e-8 * cells.cbrt());
        let mut pieces = Vec::new();
        for (end, rim) in std::mem::take(&mut linked.rims) {
            if !kept[linked.ends[end as usize].part as usize] {
                continue;
            }
            let mut rim: Vec<u32> = rim.into_iter().map(|p| points.add(p)).collect();
            rim.dedup();
            while rim.len() > 1 && rim.first() == rim.last() {
                rim.pop();
            }
            if rim.len() > 2 {
                let behind = Vec::new();
                pieces.push(Piece { end, rim, behind });
            }
        }
        let foot = feet(&points, walls, lines);
        let is_raised = |i: &u32| points.at[*i as usize] != foot[*i as usize];
        pieces.retain(|p: &Piece| p.rim.iter().any(is_raised));
        let mut out = Columns {
            at: points.at.clone(),
            foot,
            pieces,
        };
        linked.raised = vec![false; linked.ends.len()];
        for p in &out.pieces {
            linked.raised[p.end as usize] = true;
        }
        out.put_between();
        out.pair(&points, lines);
        out
    }

    /// Whether a corner is its own foot.
    fn is_flat(&self, i: u32) -> bool {
        self.at[i as usize] == self.foot[i as usize]
    }

    /// The sides of the pieces by the corners at their ends, those of no height left out.
    fn edges(&self) -> HashMap<(u32, u32), Vec<(u32, u32)>> {
        let mut out: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
        for (i, p) in self.pieces.iter().enumerate() {
            for (j, ends) in ring(&p.rim).enumerate() {
                if !(self.is_flat(ends.0) && self.is_flat(ends.1)) {
                    out.entry(ends).or_default().push((i as u32, j as u32));
                }
            }
        }
        out
    }

    /// Where a large cube stands beside small ones, corners of the small ones lie on the edges
    /// of its pieces: they become corners of these too.
    fn put_between(&mut self) {
        let edges = self.edges();
        let mut lone: Vec<(u32, u32)> = (edges.keys().copied())
            .filter(|(a, b)| !edges.contains_key(&(*b, *a)))
            .collect();
        lone.sort_unstable();
        let long = |(a, b): &(u32, u32)| self.at[*a as usize].distance(self.at[*b as usize]);
        let side = lone.iter().map(long).fold(0.0, kangal_field::larger);
        if side <= 0.0 {
            return;
        }
        let key = |p: DVec3| (p / side).floor().as_i64vec3();
        let mut boxes: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        let mut ends: Vec<u32> = lone.iter().flat_map(|(a, b)| [*a, *b]).collect();
        ends.sort_unstable();
        ends.dedup();
        for i in ends {
            let own = key(self.at[i as usize]).to_array();
            boxes.entry(own).or_default().push(i);
        }
        let mut more: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for (a, b) in lone {
            let (from, to) = (self.at[a as usize], self.at[b as usize]);
            let way = to - from;
            let long = way.length();
            let near = 1e-6 * long;
            let low = key(from.min(to) - near);
            let high = key(from.max(to) + near);
            let mut found: Vec<(f64, u32)> = Vec::new();
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    for z in low.z..=high.z {
                        for i in boxes.get(&[x, y, z]).into_iter().flatten() {
                            let p = self.at[*i as usize] - from;
                            let t = p.dot(way) / (long * long);
                            let on = (p - way * t).length() <= near;
                            if on && t * long > near && (1.0 - t) * long > near {
                                found.push((t, *i));
                            }
                        }
                    }
                }
            }
            if !found.is_empty() {
                found.sort_by(|a, b| a.0.total_cmp(&b.0));
                more.insert((a, b), found.into_iter().map(|f| f.1).collect());
            }
        }
        if more.is_empty() {
            return;
        }
        for p in &mut self.pieces {
            let rim = ring(&p.rim).flat_map(|ends| {
                let between = more.get(&ends).cloned().unwrap_or_default();
                std::iter::once(ends.0).chain(between)
            });
            p.rim = rim.collect();
        }
    }

    /// Finds what lies behind each side; where nothing does, the side loses its height.
    fn pair(&mut self, points: &Points, lines: &Lines) {
        let edges = self.edges();
        let only = |ends: (u32, u32)| match edges.get(&ends).map(Vec::as_slice) {
            Some([one]) => Some(one.0),
            _ => None,
        };
        let ends = room(lines);
        let near = 1e-9 * (ends[1] - ends[0]).max_element();
        let mut lone: Vec<u32> = Vec::new();
        let mut all = Vec::with_capacity(self.pieces.len());
        for p in &self.pieces {
            let behind = |ends_of: (u32, u32)| {
                let (a, b) = ends_of;
                if self.is_flat(a) && self.is_flat(b) {
                    return Some(Behind::Nothing);
                }
                only(ends_of)?;
                if let Some(other) = only((b, a)) {
                    return Some(Behind::Piece(other));
                }
                let [pa, pb] = [a, b].map(|i| self.at[i as usize]);
                (0..6u8).find_map(|side| {
                    let axis = usize::from(side / 2);
                    let place = ends[usize::from(side % 2)][axis];
                    if (pa[axis] - place).abs() > near || (pb[axis] - place).abs() > near {
                        return None;
                    }
                    if !lines.repeats[axis] {
                        return Some(Behind::Side(side));
                    }
                    let long = ends[1][axis] - ends[0][axis];
                    let by = DVec3::AXES[axis] * if side % 2 == 0 { long } else { -long };
                    let there = (points.find(pb + by)?, points.find(pa + by)?);
                    Some(Behind::Around(only(there)?, by))
                })
            };
            let own: Vec<Behind> = (ring(&p.rim))
                .map(|e| {
                    behind(e).unwrap_or_else(|| {
                        lone.extend([e.0, e.1]);
                        Behind::Nothing
                    })
                })
                .collect();
            all.push(own);
        }
        for (p, behind) in self.pieces.iter_mut().zip(all) {
            p.behind = behind;
        }
        // At the ends of a flow that repeats both are the same corner.
        for axis in (0..3).filter(|a| lines.repeats[*a]) {
            let by = DVec3::AXES[axis] * (ends[1][axis] - ends[0][axis]);
            let twins: Vec<u32> = (lone.iter())
                .flat_map(|i| {
                    let p = self.at[*i as usize];
                    [points.find(p + by), points.find(p - by)]
                })
                .flatten()
                .collect();
            lone.extend(twins);
        }
        for i in lone {
            self.foot[i as usize] = self.at[i as usize];
        }
    }

    /// A corner of a level: 0 at the wall, 1 at the cube.
    pub(super) fn corner(&self, i: u32, level: f64) -> DVec3 {
        let (at, foot) = (self.at[i as usize], self.foot[i as usize]);
        foot + (at - foot) * level
    }

    /// Puts the flat cells below the cubes of `mesh`. `number`: the cell of each part. `None`:
    /// there would be more cells than `allowed`.
    pub fn grow(
        &self,
        mesh: &mut Mesh,
        linked: &Linked,
        number: &[u32],
        walls: &Rims,
        allowed: usize,
    ) -> Option<Layered> {
        let raised = walls.raised()?;
        let levels = raised.layers().levels();
        let least = LEAST * raised.layers().first;
        let part = |p: &Piece| linked.ends[p.end as usize].part as usize;
        let core: Vec<u32> = self.pieces.iter().map(|p| number[part(p)]).collect();
        let shapes: Vec<Shape> = (self.pieces.iter())
            .map(|p| Shape::of(self, p, &levels))
            .collect();
        let columns = self.columns(linked, &shapes);
        let count = columns.iter().map(|c| c + 1).max().unwrap_or(0) as usize;
        // How many layers its lowest cell holds; `None`: it is a part of the cubes.
        let mut lowest = vec![None; count];
        let mut sums = vec![[0.0; 2]; count];
        for (s, c) in shapes.iter().zip(&columns) {
            let [volume, area] = &mut sums[*c as usize];
            *volume += s.cells.iter().map(|v| v.0).sum::<f64>();
            *area += 0.5 * (s.loops[0].size() + s.loops[levels.len() - 1].size());
        }
        for (own, [volume, area]) in lowest.iter_mut().zip(&sums) {
            let high = if *area > 0.0 { volume / area } else { 0.0 };
            *own = (1..levels.len()).find(|k| high * levels[*k] >= least);
        }
        let mut turned = vec![false; count];
        let grown = loop {
            let own = Owners {
                column: &columns,
                core: &core,
                lowest: &lowest,
            };
            let grown = Grown::new(self, linked, &shapes, &own, &levels, mesh.volume.len());
            if grown.volume.len() + mesh.volume.len() > allowed {
                return None;
            }
            let bad = grown.turned_over(&mesh.centre);
            if bad.is_empty() {
                break grown;
            }
            for c in bad {
                turned[c as usize] = true;
                lowest[c as usize] = None;
            }
        };
        grown.put_into(mesh);
        let mut out = Layered {
            cells: mesh.flat.across.len(),
            ..Layered::default()
        };
        let mut column = vec![None; linked.ends.len()];
        for (p, c) in self.pieces.iter().zip(&columns) {
            column[p.end as usize] = Some(*c as usize);
        }
        for (i, e) in linked.ends.iter().enumerate() {
            let Place::Wall(_) = e.place else { continue };
            if number[e.part as usize] == NONE {
                continue;
            }
            let n = walls.bare(e.patch.centre());
            if !raised.layers().has(n.face) {
                continue;
            }
            let (high, why) = raised.told(&n);
            let (part, why) = match column[i] {
                Some(c) if turned[c] => (0.0, Some(Why::Turned)),
                Some(c) if lowest[c].is_some() => (high / raised.total(), why),
                _ => (0.0, why),
            };
            out.count(n.face, n.point, e.patch.size(), part, why);
        }
        out.close();
        Some(out)
    }

    /// The column each piece belongs to: the pieces of a cube that look the same way, and
    /// with them small ones beside.
    fn columns(&self, linked: &Linked, shapes: &[Shape]) -> Vec<u32> {
        let top = |i: usize| shapes[i].loops[shapes[i].loops.len() - 1].area;
        let mut sets = Sets::new(self.pieces.len());
        let mut of_part: HashMap<u32, Vec<(DVec3, u32)>> = HashMap::new();
        for (i, p) in self.pieces.iter().enumerate() {
            let own = (of_part.entry(linked.ends[p.end as usize].part)).or_default();
            let area = top(i);
            let same = |a: DVec3| a.dot(area) > FLAT * a.length() * area.length();
            match own.iter_mut().find(|o| same(o.0)) {
                Some(o) => {
                    sets.join(o.1, i as u32);
                    o.0 += area;
                }
                None => own.push((area, i as u32)),
            }
        }
        // Each round joins at least two, or it is the last.
        loop {
            let of: Vec<u32> = (0..self.pieces.len() as u32).map(|i| sets.of(i)).collect();
            let mut area = vec![DVec3::ZERO; of.len()];
            let mut side = vec![f64::INFINITY; of.len()];
            for (i, root) in of.iter().enumerate() {
                let root = *root as usize;
                area[root] += top(i);
                let part = linked.ends[self.pieces[i].end as usize].part as usize;
                side[root] = side[root].min(linked.cell[part].cbrt());
            }
            let small = |c: u32| {
                let c = c as usize;
                area[c].length() < SMALL * side[c] * side[c]
            };
            let mut best: BTreeMap<u32, (bool, f64, u32)> = BTreeMap::new();
            for (i, p) in self.pieces.iter().enumerate() {
                let me = of[i];
                if !small(me) {
                    continue;
                }
                for ((a, b), behind) in ring(&p.rim).zip(&p.behind) {
                    let Behind::Piece(other) = behind else {
                        continue;
                    };
                    let other = of[*other as usize];
                    let (one, two) = (area[me as usize], area[other as usize]);
                    if other == me || one.dot(two) < ALIKE * one.length() * two.length() {
                        continue;
                    }
                    let long = self.at[a as usize].distance(self.at[b as usize]);
                    let offer = (!small(other), long, other);
                    let old = best.entry(me).or_insert(offer);
                    if (offer.0, offer.1) > (old.0, old.1) {
                        *old = offer;
                    }
                }
            }
            if best.is_empty() {
                break;
            }
            for (me, (_, _, other)) in best {
                sets.join(me, other);
            }
        }
        // In the order of their first piece, which is that of the cubes.
        let mut names: HashMap<u32, u32> = HashMap::new();
        (0..self.pieces.len() as u32)
            .map(|i| {
                let next = names.len() as u32;
                *names.entry(sets.of(i)).or_insert(next)
            })
            .collect()
    }
}

/// The pairs of neighbours along a closed line.
pub(super) fn ring(rim: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    let next = rim.iter().cycle().skip(1);
    rim.iter().copied().zip(next.copied())
}

/// The low and the high end of the room along each axis.
fn room(lines: &Lines) -> [DVec3; 2] {
    let ends = |last: bool| {
        let of = |a: usize| lines.at[a][if last { lines.at[a].len() - 1 } else { 0 }];
        DVec3::new(of(0), of(1), of(2))
    };
    [ends(false), ends(true)]
}

/// The foot of each corner; a corner without layers below is its own.
fn feet(points: &Points, walls: &Rims, lines: &Lines) -> Vec<DVec3> {
    let ends = room(lines);
    let near = 1e-9 * (ends[1] - ends[0]).max_element();
    let mut out: Vec<DVec3> = (points.at.iter())
        .map(|p| {
            let n = walls.bare(*p);
            let high = walls.raised().map_or(0.0, |r| r.at(&n));
            if high <= 0.0 {
                return *p;
            }
            // At an end of the room the foot stays in its plane, also of a wall that
            // meets it at an angle.
            let held = |mut q: DVec3| {
                for (axis, end) in (0..3).flat_map(|a| ends.map(|e| (a, e[a]))) {
                    if (p[axis] - end).abs() <= near {
                        q[axis] = end;
                    }
                }
                q
            };
            let mut foot = held(n.point);
            for _ in 0..40 {
                let there = walls.bare(foot);
                if there.distance.abs() <= 1e-4 * high {
                    return foot;
                }
                foot = held(there.point);
            }
            *p
        })
        .collect();
    // What repeats has the same feet at both ends. Twice, for corners at two ends at once.
    for _ in 0..2 {
        for axis in (0..3).filter(|a| lines.repeats[*a]) {
            let by = DVec3::AXES[axis] * (ends[1][axis] - ends[0][axis]);
            for (i, p) in points.at.iter().enumerate() {
                if (p[axis] - ends[1][axis]).abs() > near {
                    continue;
                }
                let Some(twin) = points.find(*p - by).map(|t| t as usize) else {
                    out[i] = *p;
                    continue;
                };
                out[i] = if out[twin] == points.at[twin] {
                    *p
                } else {
                    out[twin] + by
                };
            }
        }
    }
    out
}

/// The area of a closed line and its middle, by triangles about the mean of its corners. The
/// area hangs on the line alone, however bent it is.
pub(super) fn patch(rim: &[DVec3]) -> Patch {
    let mut out = Patch::default();
    triangles(rim, |[a, b, c]| {
        out.add(&Patch::flat((b - a).cross(c - a) * 0.5, (a + b + c) / 3.0));
    });
    out
}

fn triangles(rim: &[DVec3], mut each: impl FnMut([DVec3; 3])) {
    let middle = rim.iter().sum::<DVec3>() / rim.len() as f64;
    for (i, a) in rim.iter().enumerate() {
        each([middle, *a, rim[(i + 1) % rim.len()]]);
    }
}

/// What a piece makes with its feet: at each level the loop, seen from the wall; and in each
/// layer the volume and the volume times the middle.
pub(super) struct Shape {
    pub loops: Vec<Patch>,
    pub cells: Vec<(f64, DVec3)>,
}

impl Shape {
    fn of(columns: &Columns, piece: &Piece, levels: &[f64]) -> Shape {
        let rims: Vec<Vec<DVec3>> = (levels.iter())
            .map(|l| piece.rim.iter().map(|i| columns.corner(*i, *l)).collect())
            .collect();
        let cells = (rims.windows(2))
            .map(|pair| {
                let (low, high) = (&pair[0], &pair[1]);
                let from = high[0];
                let (mut volume, mut moment) = (0.0, DVec3::ZERO);
                let mut add = |[a, b, c]: [DVec3; 3], sign: f64| {
                    let part = sign * (a - from).cross(b - from).dot(c - from) / 6.0;
                    volume += part;
                    moment += (from + a + b + c) * (part / 4.0);
                };
                triangles(low, |t| add(t, 1.0));
                triangles(high, |t| add(t, -1.0));
                for i in 0..low.len() {
                    let k = (i + 1) % low.len();
                    triangles(&[high[i], high[k], low[k], low[i]], |t| add(t, 1.0));
                }
                (volume, moment)
            })
            .collect();
        Shape {
            loops: rims.iter().map(|r| patch(r)).collect(),
            cells,
        }
    }
}
