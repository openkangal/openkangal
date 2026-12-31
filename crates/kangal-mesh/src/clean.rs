// SPDX-License-Identifier: AGPL-3.0-or-later
//! Making a mesh survive being written (docs/design/implicit-core.md §11.2,
//! "Written as it is read").
//!
//! An STL holds `f32` corners and no indices: a reader welds the corners
//! that have the same bytes. OBJ and 3MF hold indices, but the printers'
//! readers keep `f32` too. A mesh that is a 2-manifold in `f64` can lose
//! that there:
//!
//! - two vertices joined by an edge a few millionths long (two cells of a
//!   dual mesh putting their vertices on the same sharp corner) round to
//!   one point, and their triangles become slivers with two equal corners;
//! - two vertices at one point that the repair made apart (pieces that only
//!   touch) weld back into one.
//!
//! [`finish`] removes both, topologically, so the mesh as written is the
//! mesh as held:
//!
//! - an edge shorter than the separation is collapsed (its ends become one
//!   vertex, the triangles on it go, folds of two opposite triangles left
//!   by that go too);
//! - a triangle whose height is below the separation (a cap: its third
//!   corner on its longest edge) has that edge flipped;
//! - what that leaves touching is parted again ([`make_manifold`]);
//! - distinct vertices closer than the separation and not joined by an edge
//!   (copies of the repair) are moved apart, each a few separations towards
//!   its own triangles.
//!
//! [`MeshBody::written`] is the mesh as a reader sees it (corners rounded
//! to `f32`, welded by their bytes): its topology is what the readings
//! report.

use crate::body::{edge_key, MeshBody, Sets};
use crate::repair::make_manifold;
use glam::DVec3;
use std::collections::HashMap;

/// What [`finish`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cleanup {
    /// Edges shorter than the separation that were collapsed.
    pub edges_collapsed: usize,
    /// Caps whose longest edge was flipped.
    pub caps_flipped: usize,
    /// Triangles removed: those on collapsed edges and folds.
    pub triangles_removed: usize,
    /// Edges and vertices the repair parted after the collapse.
    pub parted: usize,
    /// Vertices moved off another one they were not joined to.
    pub vertices_moved: usize,
}

impl Cleanup {
    /// Adds the counts of a second pass.
    pub fn add(&mut self, o: &Cleanup) {
        self.edges_collapsed += o.edges_collapsed;
        self.caps_flipped += o.caps_flipped;
        self.triangles_removed += o.triangles_removed;
        self.parted += o.parted;
        self.vertices_moved += o.vertices_moved;
    }
}

/// The distance every two vertices of a finished mesh keep, and the
/// height every triangle keeps: a thousandth of a micron at least, a
/// hundred-thousandth of the cell, and 32 steps of an `f32` at the largest
/// coordinate (so rounding to `f32`, half a step, never joins two).
pub fn separation(mesh: &MeshBody, cell: f64) -> f64 {
    let big = mesh
        .positions
        .iter()
        .map(|p| p.abs().max_element())
        .fold(0.0f64, f64::max);
    // Past the range of an `f32` there is no next one.
    let ulp = (big as f32).clamp(1.0, 0.5 * f32::MAX);
    let ulp = (f32::from_bits(ulp.to_bits() + 1) - ulp) as f64;
    (32.0 * ulp).max(1e-5 * cell).max(1e-6)
}

/// Collapses the edges shorter than `eps` (union of their ends, the lowest
/// index keeping its place), drops the triangles left with a repeated
/// corner, and removes folds: two triangles on the same three vertices
/// facing opposite ways. Returns (edges collapsed, triangles removed).
fn collapse(mesh: &mut MeshBody, eps: f64) -> (usize, usize) {
    let n = mesh.positions.len();
    let mut sets = Sets::new(n);
    let mut collapsed = 0;
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a < b
                && (a as usize) < n
                && (b as usize) < n
                && mesh.positions[a as usize].distance(mesh.positions[b as usize]) < eps
                && sets.find(a) != sets.find(b)
            {
                sets.union(a, b);
                collapsed += 1;
            }
        }
    }
    if collapsed == 0 {
        return (0, 0);
    }
    let before = mesh.triangles.len();
    let tris: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .map(|t| t.map(|v| if (v as usize) < n { sets.find(v) } else { v }))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect();
    mesh.triangles = remove_folds(tris);
    (collapsed, before - mesh.triangles.len())
}

/// Removes pairs of triangles on the same three vertices that face
/// opposite ways (a fold of no volume), keeping the order of the rest.
fn remove_folds(tris: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
    // (the vertices sorted, whether the triangle runs as they do, index).
    let mut keys: Vec<([u32; 3], bool, u32)> = tris
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut s = *t;
            s.sort_unstable();
            let r = t.iter().position(|&v| v == s[0]).unwrap_or(0);
            (s, t[(r + 1) % 3] == s[1], i as u32)
        })
        .collect();
    keys.sort_unstable();
    let mut gone = vec![false; tris.len()];
    let mut i = 0;
    while i < keys.len() {
        let mut j = i;
        while j < keys.len() && keys[j].0 == keys[i].0 {
            j += 1;
        }
        if j - i > 1 {
            // The odd ones (`false`) sort first.
            let group = &keys[i..j];
            let odd: Vec<u32> = group.iter().filter(|k| !k.1).map(|k| k.2).collect();
            let even: Vec<u32> = group.iter().filter(|k| k.1).map(|k| k.2).collect();
            for (&a, &b) in odd.iter().zip(&even) {
                gone[a as usize] = true;
                gone[b as usize] = true;
            }
        }
        i = j;
    }
    tris.into_iter()
        .zip(gone)
        .filter(|(_, g)| !g)
        .map(|(t, _)| t)
        .collect()
}

/// Flips the longest edge of every cap (a triangle whose height over that
/// edge is below `eps` while all its edges are longer) with the triangle
/// across it, when that edge has two triangles, the new edge is not there
/// yet and the flip raises the lower height of the two. Returns the flips.
fn flip_caps(mesh: &mut MeshBody, eps: f64) -> usize {
    let p = |m: &MeshBody, v: u32| m.positions[v as usize];
    // The caps, as the triangles' longest edge and height say.
    let is_cap = |m: &MeshBody, t: &[u32; 3]| {
        if m.is_degenerate(t) {
            return false;
        }
        let c = t.map(|v| p(m, v));
        let l = [0, 1, 2].map(|k| c[k].distance(c[(k + 1) % 3]));
        let long = l[0].max(l[1]).max(l[2]);
        long > 0.0
            && l.iter().all(|&x| x >= eps)
            && (c[1] - c[0]).cross(c[2] - c[0]).length() / long < eps
    };
    let caps: Vec<usize> = (0..mesh.triangles.len())
        .filter(|&i| is_cap(mesh, &mesh.triangles[i]))
        .collect();
    if caps.is_empty() {
        return 0;
    }
    // The triangles on the caps' edges (only those edges: a flip needs
    // the triangle across, and keeps the table right for the next ones).
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for &ti in &caps {
        let t = mesh.triangles[ti];
        for k in 0..3 {
            edges.insert(edge_key(t[k], t[(k + 1) % 3]), Vec::new());
        }
    }
    for (ti, t) in mesh.triangles.iter().enumerate() {
        if !mesh.is_degenerate(t) {
            for k in 0..3 {
                if let Some(u) = edges.get_mut(&edge_key(t[k], t[(k + 1) % 3])) {
                    u.push(ti as u32);
                }
            }
        }
    }
    let mut flips = 0;
    for ti in caps {
        let t = mesh.triangles[ti];
        if !is_cap(mesh, &t) {
            continue;
        }
        let c = t.map(|v| p(mesh, v));
        let len = |k: usize| c[k].distance(c[(k + 1) % 3]);
        let k = (0..3)
            .max_by(|&i, &j| len(i).total_cmp(&len(j)))
            .unwrap_or(0);
        let (a, b, apex) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let Some(users) = edges.get(&edge_key(a, b)) else {
            continue;
        };
        if users.len() != 2 {
            continue;
        }
        let other = if users[0] == ti as u32 {
            users[1]
        } else {
            users[0]
        };
        let o = mesh.triangles[other as usize];
        // The neighbour must run the edge the other way: b, a, d.
        let Some(j) = (0..3).find(|&j| o[j] == b && o[(j + 1) % 3] == a) else {
            continue;
        };
        let d = o[(j + 2) % 3];
        if d == apex {
            continue;
        }
        // The flip must raise the lower of the two triangles' heights (a
        // row of caps along one line is undone one flip at a time).
        let lowest = |tris: &[[u32; 3]]| {
            tris.iter()
                .map(|n| {
                    let q = n.map(|v| p(mesh, v));
                    let l = (0..3)
                        .map(|i| q[i].distance(q[(i + 1) % 3]))
                        .fold(0.0f64, f64::max);
                    if l > 0.0 {
                        (q[1] - q[0]).cross(q[2] - q[0]).length() / l
                    } else {
                        0.0
                    }
                })
                .fold(f64::INFINITY, f64::min)
        };
        let new = [[a, d, apex], [d, b, apex]];
        if lowest(&new) <= lowest(&[t, o]) {
            continue;
        }
        mesh.triangles[ti] = new[0];
        mesh.triangles[other as usize] = new[1];
        // Keep the edge table right for the flips that follow.
        edges.remove(&edge_key(a, b));
        // The new edge may be there already (a cap in a row of vertices on
        // one line, its far vertex joined to the apex): it is used more
        // than twice then, which the repair after the flips parts.
        edges
            .entry(edge_key(apex, d))
            .or_default()
            .extend([ti as u32, other]);
        for (e, from, to) in [
            (edge_key(a, d), other, ti as u32),
            (edge_key(b, apex), ti as u32, other),
        ] {
            if let Some(u) = edges.get_mut(&e) {
                for x in u.iter_mut().filter(|x| **x == from) {
                    *x = to;
                }
            }
        }
        flips += 1;
    }
    flips
}

/// Moves apart distinct vertices closer than `eps` that are not joined by
/// an edge: every one after the first of a group goes `2 eps` times its
/// place in the group towards the mean of its neighbours. Returns how
/// many moved.
fn separate(mesh: &mut MeshBody, eps: f64) -> usize {
    let n = mesh.positions.len();
    let mut used = vec![false; n];
    for t in &mesh.triangles {
        if !mesh.is_degenerate(t) {
            for &v in t {
                used[v as usize] = true;
            }
        }
    }
    let key = |p: DVec3| {
        let s = p / eps;
        [s.x.floor() as i64, s.y.floor() as i64, s.z.floor() as i64]
    };
    // The used vertices by their cell of side eps: a pair closer than eps
    // lies in one cell or two neighbouring ones.
    let mut cells: Vec<([i64; 3], u32)> = (0..n)
        .filter(|&v| used[v])
        .map(|v| (key(mesh.positions[v]), v as u32))
        .collect();
    cells.sort_unstable();
    let mut close: Vec<(u32, u32)> = Vec::new();
    for &(k, v) in &cells {
        let p = mesh.positions[v as usize];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                    let from = cells.partition_point(|c| c.0 < q);
                    for &(qk, w) in &cells[from..] {
                        if qk != q {
                            break;
                        }
                        if w > v && mesh.positions[w as usize].distance(p) < eps {
                            close.push((v, w));
                        }
                    }
                }
            }
        }
    }
    if close.is_empty() {
        return 0;
    }
    // Pairs joined by an edge are left to the collapse.
    let near: std::collections::HashSet<u32> = close.iter().flat_map(|&(a, b)| [a, b]).collect();
    let mut joined: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    let mut ring_sum: HashMap<u32, (DVec3, u32)> = HashMap::new();
    for t in &mesh.triangles {
        if mesh.is_degenerate(t) {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if near.contains(&a) {
                let e = ring_sum.entry(a).or_default();
                e.0 += mesh.positions[b as usize];
                e.1 += 1;
                if near.contains(&b) {
                    joined.insert(edge_key(a, b));
                }
            }
        }
    }
    let mut sets = Sets::new(n);
    let mut any = false;
    for (v, w) in close {
        if !joined.contains(&edge_key(v, w)) {
            sets.union(v, w);
            any = true;
        }
    }
    if !any {
        return 0;
    }
    let mut members: Vec<u32> = near.into_iter().collect();
    members.sort_unstable();
    let mut place: HashMap<u32, u32> = HashMap::new();
    let mut moved = 0;
    for v in members {
        let k = place.entry(sets.find(v)).or_insert(0);
        let i = *k;
        *k += 1;
        if i == 0 {
            continue;
        }
        let p = mesh.positions[v as usize];
        let (sum, count) = ring_sum.get(&v).copied().unwrap_or_default();
        let towards = sum / count.max(1) as f64 - p;
        let dir = towards
            .try_normalize()
            .unwrap_or_else(|| DVec3::new(1.0, 0.618, 0.382).normalize());
        mesh.positions[v as usize] = p + dir * (2.0 * eps * i as f64);
        moved += 1;
    }
    moved
}

/// Makes `mesh` keep its topology when written: no edge shorter than and
/// no triangle lower than `eps`, no two vertices closer than `eps` (see
/// the module notes). A few rounds, until the mesh as written has as many
/// vertices as the mesh holds and nothing degenerate. Moves no vertex by
/// more than a few `eps`, except to collapse an edge shorter than `eps`.
pub fn finish(mesh: &mut MeshBody, eps: f64) -> Cleanup {
    let mut c = Cleanup::default();
    for _ in 0..4 {
        let (e, t) = collapse(mesh, eps);
        c.edges_collapsed += e;
        c.triangles_removed += t;
        let mut flipped = 0;
        for _ in 0..16 {
            let f = flip_caps(mesh, eps);
            flipped += f;
            if f == 0 {
                break;
            }
        }
        c.caps_flipped += flipped;
        if flipped > 0 {
            let before = mesh.triangles.len();
            mesh.triangles = remove_folds(std::mem::take(&mut mesh.triangles));
            c.triangles_removed += before - mesh.triangles.len();
        }
        if (e > 0 || flipped > 0) && !mesh.topology().is_manifold() {
            let r = make_manifold(mesh);
            c.parted += r.edges_split + r.vertices_split + r.edges_parted;
        }
        c.vertices_moved += separate(mesh, eps);
        mesh.compact_unused();
        if mesh.written_is_same() {
            break;
        }
    }
    c
}

/// The bytes of a point written as `f32` (-0 and 0 are one point).
pub(crate) fn f32_key(p: DVec3) -> [u32; 3] {
    [p.x, p.y, p.z].map(|x| {
        let f = x as f32;
        if f == 0.0 {
            0
        } else {
            f.to_bits()
        }
    })
}

impl MeshBody {
    /// The mesh as a reader of the written file sees it: every corner
    /// rounded to `f32` and corners with the same bytes welded into one
    /// vertex (what an STL reader does). A triangle left with a repeated
    /// corner stays (it counts as degenerate).
    pub fn written(&self) -> MeshBody {
        if self.written_is_same() {
            return self.renumbered_as_written();
        }
        let mut out = MeshBody::default();
        let mut index: HashMap<[u32; 3], u32> = HashMap::new();
        for t in &self.triangles {
            let Some(c) = self.corners(t) else {
                continue;
            };
            let tri = c.map(|p| {
                *index.entry(f32_key(p)).or_insert_with(|| {
                    out.positions.push(DVec3::new(
                        p.x as f32 as f64,
                        p.y as f32 as f64,
                        p.z as f32 as f64,
                    ));
                    out.positions.len() as u32 - 1
                })
            });
            out.triangles.push(tri);
        }
        out
    }

    /// [`MeshBody::written`] of a mesh every vertex of which stays its own:
    /// the vertices in the order the triangles name them.
    fn renumbered_as_written(&self) -> MeshBody {
        let mut place = vec![u32::MAX; self.positions.len()];
        let mut out = MeshBody::default();
        out.positions.reserve(self.positions.len());
        out.triangles.reserve(self.triangles.len());
        for t in &self.triangles {
            out.triangles.push(t.map(|v| {
                let at = &mut place[v as usize];
                if *at == u32::MAX {
                    *at = out.positions.len() as u32;
                    let p = self.positions[v as usize];
                    out.positions.push(DVec3::new(
                        p.x as f32 as f64,
                        p.y as f32 as f64,
                        p.z as f32 as f64,
                    ));
                }
                *at
            }));
        }
        out
    }

    /// Whether writing keeps the mesh as it is: every vertex used is its
    /// own `f32` point (so no triangle collapses either).
    fn written_is_same(&self) -> bool {
        let mut used = vec![false; self.positions.len()];
        for t in &self.triangles {
            for &v in t {
                match used.get_mut(v as usize) {
                    Some(x) => *x = true,
                    None => return false,
                }
            }
        }
        let mut points: Vec<[u32; 3]> = self
            .positions
            .iter()
            .zip(&used)
            .filter(|(_, u)| **u)
            .map(|(p, _)| f32_key(*p))
            .collect();
        let n = points.len();
        points.sort_unstable();
        points.dedup();
        points.len() == n && self.triangles.iter().all(|t| !self.is_degenerate(t))
    }

    /// Drops the vertices no triangle uses (renumbering the rest in their
    /// order). Returns how many went.
    pub fn compact_unused(&mut self) -> usize {
        let n = self.positions.len();
        let mut map = vec![u32::MAX; n];
        for t in &self.triangles {
            for &v in t {
                if let Some(m) = map.get_mut(v as usize) {
                    *m = 0;
                }
            }
        }
        let mut next = 0u32;
        let mut positions = Vec::with_capacity(n);
        for (v, m) in map.iter_mut().enumerate() {
            if *m == 0 {
                *m = next;
                next += 1;
                positions.push(self.positions[v]);
            }
        }
        let gone = n - positions.len();
        if gone > 0 {
            self.positions = positions;
            for t in &mut self.triangles {
                *t = t.map(|v| map.get(v as usize).copied().unwrap_or(v));
            }
        }
        gone
    }
}
