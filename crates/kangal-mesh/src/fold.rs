// SPDX-License-Identifier: AGPL-3.0-or-later
//! No triangle folded back onto its neighbour (docs/design/implicit-core.md
//! §11.2, "Folds").
//!
//! Dual contouring places each vertex on the features its cell's tangent
//! planes give. Where the surface has a sharp concave feature that the
//! grid cannot resolve (a pocket's floor and walls on grid planes meeting a
//! 1 mm gyroid sheet at a cell of 1 mm, struts of a lattice meeting at a
//! node, a sheet grazing a skin), neighbouring vertices sit on different
//! features and the quad between them folds: two triangles meet across an
//! edge with opposite normals, a fin of no volume. The mesh is still
//! closed and a 2-manifold, but a solid built from it has two faces lying
//! on each other there, and a boolean on that solid meets four faces at
//! one edge.
//!
//! [`fix_folds`] makes a mesh fold-free where it can, locally and only
//! where it folds, trying for each fold in turn:
//!
//! 1. the quad's other diagonal (the two triangles of a fold that halve
//!    one quad);
//! 2. moving a vertex of the fold, then one of their neighbours, towards
//!    the mass point of its crossings (where Surface Nets would put it),
//!    the centre of its neighbours or (a third corner) its mirror image
//!    across the fold's edge, pulled onto the surface, by the
//!    smallest step of a quarter, a half, three quarters or all the way
//!    that takes the fold out;
//! 3. collapsing one of the two triangles' edges, the shortest first (its
//!    two triangles go; its ends meet at one end or the middle, pulled
//!    onto the surface), when the edge's ends share no neighbour but the
//!    two third corners. Folds among near-coincident vertices (several
//!    cells placing their vertex at one grid corner on a crease that lies
//!    along grid lines) go this way;
//! 4. a fold in a plane (a skin or a pocket's floor on a grid plane, its
//!    slivers tangled by the cleanup): the patch of vertices whose
//!    triangles all lie in that plane is laid out again, each at the mean
//!    of its neighbours with the rim held (Tutte's embedding), staying on
//!    the plane.
//!
//! A change is kept only when it leaves no more folds round it and fewer
//! folds and triangles facing against the field's gradient together (a
//! fold among triangles in one plane, a skin on a grid plane, is often
//! taken out in two steps: a triangle turned back along the gradient, then
//! the fold). A few rounds settle folds that share vertices.

use crate::body::{runs, Fans, MeshBody, FOLD_COS};
use glam::DVec3;
use kangal_implicit::{GradEval, Tape};
use std::collections::HashMap;

/// What [`fix_folds`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoldFix {
    /// Folds found before fixing.
    pub found: usize,
    /// Quads split along their other diagonal.
    pub flipped: usize,
    /// Vertices moved.
    pub moved: usize,
    /// Fold edges collapsed (two triangles fewer each).
    pub collapsed: usize,
    /// Patches in one plane laid out again ([`Fixer::untangle`]).
    pub untangled: usize,
    /// Folds left at the end.
    pub left: usize,
}

/// Rounds of fixing; a round tries every fold once.
const ROUNDS: usize = 6;

/// Sweeps of [`Fixer::untangle`] over a patch.
const UNTANGLE_STEPS: usize = 40;

/// A triangle lower than this share of a cell is a sliver.
const SLIVER: f64 = 1e-3;

/// The steps from a vertex towards its target that are tried, in order.
const STEPS: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

/// A triangle taken out by a collapse.
const DEAD: u32 = u32::MAX;

/// The triangles round each vertex as they are now: the fans of the mesh
/// as given, and the fans a change touched.
struct Adj {
    base: Fans,
    changed: HashMap<u32, Vec<u32>>,
}

impl Adj {
    fn fan(&self, v: u32) -> &[u32] {
        match self.changed.get(&v) {
            Some(f) => f,
            None => self.base.of(v),
        }
    }

    fn fan_mut(&mut self, v: u32) -> &mut Vec<u32> {
        let base = &self.base;
        self.changed.entry(v).or_insert_with(|| base.of(v).to_vec())
    }
}

/// The local working state of the fixing.
struct Fixer<'m, 't> {
    mesh: &'m mut MeshBody,
    adj: Adj,
    means: Option<&'m [DVec3]>,
    tape: &'t Tape,
    cell: f64,
    ge: GradEval,
}

/// Whether `now` (folds, triangles against the gradient) is better than
/// `before`: no more folds, fewer of both together.
fn improves(now: (usize, usize), before: (usize, usize)) -> bool {
    now.0 <= before.0 && now.0 + now.1 < before.0 + before.1
}

fn alive(tri: [u32; 3]) -> bool {
    tri[0] != DEAD
}

impl Fixer<'_, '_> {
    fn tri(&self, t: u32) -> [u32; 3] {
        self.mesh.triangles[t as usize]
    }

    fn normal(&self, t: u32) -> Option<DVec3> {
        let tri = self.tri(t);
        if !alive(tri) {
            return None;
        }
        let [a, b, c] = self.mesh.corners(&tri)?;
        (b - a).cross(c - a).try_normalize()
    }

    /// The live triangles round `v`.
    fn fan(&self, v: u32) -> impl Iterator<Item = u32> + '_ {
        self.adj
            .fan(v)
            .iter()
            .copied()
            .filter(|&t| alive(self.tri(t)))
    }

    /// The one live triangle other than `t` on the edge `a`–`b`.
    fn across(&self, t: u32, a: u32, b: u32) -> Option<u32> {
        let mut it = self.fan(a).filter(|&o| o != t && self.tri(o).contains(&b));
        match (it.next(), it.next()) {
            (Some(o), None) => Some(o),
            _ => None,
        }
    }

    /// The vertices of the triangles round `verts`, `verts` included.
    fn ring(&self, verts: &[u32]) -> Vec<u32> {
        let mut out: Vec<u32> = verts
            .iter()
            .flat_map(|&v| self.fan(v).flat_map(|t| self.tri(t)))
            .chain(verts.iter().copied())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The live triangles round `verts`, once each.
    fn triangles(&self, verts: &[u32]) -> Vec<u32> {
        let mut out: Vec<u32> = verts.iter().flat_map(|&v| self.fan(v)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The folded edges among the edges of `tris`: `(a, b, t, o)` with `t`
    /// running `a → b`.
    fn folds_among(&self, tris: &[u32]) -> Vec<(u32, u32, u32, u32)> {
        let mut out: Vec<(u32, u32, u32, u32)> = Vec::new();
        for &t in tris {
            let tri = self.tri(t);
            let Some(nt) = self.normal(t) else { continue };
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let Some(o) = self.across(t, a, b) else {
                    continue;
                };
                if !runs(self.tri(o), b, a) {
                    continue;
                }
                let Some(no) = self.normal(o) else { continue };
                if nt.dot(no) < FOLD_COS {
                    out.push((a.min(b), a.max(b), t, o));
                }
            }
        }
        out.sort_unstable_by_key(|f| (f.0, f.1));
        out.dedup_by_key(|f| (f.0, f.1));
        out.into_iter()
            .map(|(x, y, t, o)| {
                if runs(self.tri(t), x, y) {
                    (x, y, t, o)
                } else {
                    (x, y, o, t)
                }
            })
            .collect()
    }

    fn fold_count(&self, tris: &[u32]) -> usize {
        self.folds_among(tris).len()
    }

    /// The live triangles of `tris` facing against the gradient at their
    /// centre, or slivers ([`SLIVER`]).
    fn against(&mut self, tris: &[u32]) -> usize {
        let mut n = 0;
        for &t in tris {
            let tri = self.tri(t);
            if !alive(tri) {
                continue;
            }
            let Some([a, b, c]) = self.mesh.corners(&tri) else {
                continue;
            };
            // A sliver counts as against: a move must not trade a fold
            // for a triangle of no height (no normal, so never a fold).
            let cross = (b - a).cross(c - a);
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
            if cross.length() < SLIVER * self.cell * long {
                n += 1;
                continue;
            }
            let g = self.ge.eval(self.tape, (a + b + c) / 3.0).1;
            if g.is_finite() && cross.dot(g) < 0.0 {
                n += 1;
            }
        }
        n
    }

    /// The folds among `tris` and those of them facing against the
    /// gradient.
    fn score(&mut self, tris: &[u32]) -> (usize, usize) {
        (self.fold_count(tris), self.against(tris))
    }

    /// Whether the change just made to `tris` is better than `before`
    /// (folds, triangles against the gradient): no more folds, and fewer
    /// of both together. A fold among triangles in one plane (a skin on a
    /// grid plane) may take two changes: the first turns a triangle back
    /// along the gradient, the second takes the fold out.
    fn better(&mut self, tris: &[u32], before: (usize, usize)) -> bool {
        improves(self.score(tris), before)
    }

    /// `p` pulled onto the surface by a few Newton steps along the
    /// gradient, never farther than a cell from where it started.
    fn onto_surface(&mut self, mut p: DVec3) -> DVec3 {
        let start = p;
        for _ in 0..3 {
            let (v, g) = self.ge.eval(self.tape, p);
            let g2 = g.length_squared();
            if !(v.is_finite() && g2.is_finite() && g2 > 1e-24) {
                break;
            }
            let next = p - g * (v / g2);
            if !next.is_finite() || next.distance(start) > self.cell {
                break;
            }
            p = next;
        }
        p
    }

    /// Fixes the fold of `t1` (running `a → b`) and `t2` if a change makes
    /// it better; returns which.
    fn fix(&mut self, (a, b, t1, t2): (u32, u32, u32, u32), out: &mut FoldFix) {
        let third = |tri: [u32; 3], p: u32, q: u32| {
            (0..3)
                .find(|&k| tri[k] == p && tri[(k + 1) % 3] == q)
                .map(|k| tri[(k + 2) % 3])
        };
        let (x, y) = (self.tri(t1), self.tri(t2));
        let (Some(c), Some(d)) = (third(x, a, b), third(y, b, a)) else {
            return;
        };
        let quad = [a, b, c, d];
        let ring = self.ring(&quad);
        let region = self.triangles(&ring);
        let before = (self.fold_count(&region), self.against(&region));
        if before.0 == 0 {
            return;
        }
        if c != d && self.flip((a, b, c, d), (t1, t2), &region, before) {
            out.flipped += 1;
            return;
        }
        // The fold's own corners first, then their neighbours. A third
        // corner may also cross the fold's edge: its mirror image in the
        // edge's line (a sliver lying over its neighbour in one plane).
        let mirror = |p: &[DVec3], x: DVec3| {
            let (pa, pb) = (p[a as usize], p[b as usize]);
            let e = pb - pa;
            let m = pa + e * ((x - pa).dot(e) / e.length_squared().max(1e-300));
            2.0 * m - x
        };
        let pos = &self.mesh.positions;
        let extra = [
            (c, mirror(pos, pos[c as usize])),
            (d, mirror(pos, pos[d as usize])),
        ];
        let others: Vec<u32> = ring.iter().copied().filter(|v| !quad.contains(v)).collect();
        for verts in [&quad[..], &others[..]] {
            if self.move_one(verts, &extra) {
                out.moved += 1;
                return;
            }
        }
        // The fold's edges, shortest first, each way round.
        let mut edges: Vec<(f64, (u32, u32))> = [(a, b), (b, c), (c, a), (a, d), (d, b)]
            .into_iter()
            .filter(|&(u, v)| u != v)
            .map(|(u, v)| {
                let p = &self.mesh.positions;
                (p[u as usize].distance(p[v as usize]), (u, v))
            })
            .collect();
        edges.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, (u, v)) in edges {
            if self.collapse((u, v), &region, before) || self.collapse((v, u), &region, before) {
                out.collapsed += 1;
                return;
            }
        }
        if self.untangle(t1, &quad) {
            out.untangled += 1;
        }
    }

    /// Lays a fold in one plane out again: the vertices within two rings of
    /// `quad` whose triangles all lie in `t`'s plane go, together, to the
    /// mean of their neighbours (Tutte's embedding: with the patch's rim
    /// held, a patch laid out so folds nowhere where the rim allows). The
    /// plane is the surface there, so they stay on it. Kept only when the
    /// patch gets better ([`improves`]).
    fn untangle(&mut self, t: u32, quad: &[u32]) -> bool {
        let Some(n) = self.normal(t) else {
            return false;
        };
        let origin = self.mesh.positions[self.tri(t)[0] as usize];
        let flat = 1e-6 * self.cell;
        let on_plane = |p: DVec3| (p - origin).dot(n).abs() < flat;
        let near = self.ring(&self.ring(quad));
        let free: Vec<u32> = near
            .iter()
            .copied()
            .filter(|&w| {
                self.fan(w).all(|f| {
                    self.tri(f)
                        .iter()
                        .all(|&x| on_plane(self.mesh.positions[x as usize]))
                })
            })
            .collect();
        if free.is_empty() {
            return false;
        }
        let region = self.triangles(&self.ring(&free));
        let before = self.score(&region);
        if before.0 == 0 {
            return false;
        }
        let neighbours: Vec<Vec<u32>> = free
            .iter()
            .map(|&w| self.ring(&[w]).into_iter().filter(|&x| x != w).collect())
            .collect();
        let saved: Vec<DVec3> = free
            .iter()
            .map(|&w| self.mesh.positions[w as usize])
            .collect();
        for _ in 0..UNTANGLE_STEPS {
            for (k, &w) in free.iter().enumerate() {
                let ns = &neighbours[k];
                if ns.is_empty() {
                    continue;
                }
                let mean = ns
                    .iter()
                    .map(|&x| self.mesh.positions[x as usize])
                    .sum::<DVec3>()
                    / ns.len() as f64;
                // Back onto the plane exactly (the rim may not be).
                self.mesh.positions[w as usize] = mean - n * (mean - origin).dot(n);
            }
        }
        if self.better(&region, before) {
            return true;
        }
        for (&w, &p) in free.iter().zip(&saved) {
            self.mesh.positions[w as usize] = p;
        }
        false
    }

    /// The quad `b → c → a → d` split along `c`–`d` instead of `a`–`b`.
    fn flip(
        &mut self,
        (a, b, c, d): (u32, u32, u32, u32),
        (t1, t2): (u32, u32),
        region: &[u32],
        before: (usize, usize),
    ) -> bool {
        if self.fan(c).any(|t| self.tri(t).contains(&d)) {
            return false;
        }
        let (x, y) = (self.tri(t1), self.tri(t2));
        self.mesh.triangles[t1 as usize] = [b, c, d];
        self.mesh.triangles[t2 as usize] = [c, a, d];
        let swap = |adj: &mut Adj, v: u32, from: u32, to: u32| {
            let f = adj.fan_mut(v);
            if let Some(i) = f.iter().position(|&t| t == from) {
                f[i] = to;
            }
        };
        swap(&mut self.adj, a, t1, t2);
        swap(&mut self.adj, b, t2, t1);
        self.adj.fan_mut(c).push(t2);
        self.adj.fan_mut(d).push(t1);
        if self.better(region, before) {
            return true;
        }
        self.mesh.triangles[t1 as usize] = x;
        self.mesh.triangles[t2 as usize] = y;
        swap(&mut self.adj, a, t2, t1);
        swap(&mut self.adj, b, t1, t2);
        for (v, t) in [(c, t2), (d, t1)] {
            let f = self.adj.fan_mut(v);
            if let Some(i) = f.iter().rposition(|&o| o == t) {
                f.remove(i);
            }
        }
        false
    }

    /// Moves one of `verts` towards its mass point, the centre of its
    /// neighbours or a place `extra` gives it: the move that takes the most
    /// folds out, the shortest of those. Returns whether one was made.
    fn move_one(&mut self, verts: &[u32], extra: &[(u32, DVec3)]) -> bool {
        let mut best: Option<(usize, f64, u32, DVec3)> = None;
        for &v in verts {
            let home = self.mesh.positions[v as usize];
            let tris = self.triangles(&[v]);
            let own = self.score(&tris);
            if own.0 == 0 {
                continue;
            }
            let neighbours: Vec<u32> = self.ring(&[v]).into_iter().filter(|&x| x != v).collect();
            let centre = if neighbours.is_empty() {
                None
            } else {
                Some(
                    neighbours
                        .iter()
                        .map(|&x| self.mesh.positions[x as usize])
                        .sum::<DVec3>()
                        / neighbours.len() as f64,
                )
            };
            let mean = self.means.and_then(|m| m.get(v as usize).copied());
            let more = extra.iter().filter(|e| e.0 == v).map(|e| Some(e.1));
            let targets: Vec<DVec3> = [mean, centre].into_iter().chain(more).flatten().collect();
            for target in targets {
                let target = self.onto_surface(target);
                if !target.is_finite() || target.distance(home) < 1e-12 {
                    continue;
                }
                for s in STEPS {
                    let p = home + (target - home) * s;
                    let p = if s < 1.0 { self.onto_surface(p) } else { p };
                    self.mesh.positions[v as usize] = p;
                    let now = self.score(&tris);
                    self.mesh.positions[v as usize] = home;
                    if improves(now, own) {
                        let gain = (own.0 + own.1) - (now.0 + now.1);
                        let dist = p.distance(home);
                        if best.is_none_or(|b| gain > b.0 || (gain == b.0 && dist < b.1)) {
                            best = Some((gain, dist, v, p));
                        }
                        break;
                    }
                }
            }
        }
        match best {
            Some((_, _, v, p)) => {
                self.mesh.positions[v as usize] = p;
                true
            }
            None => false,
        }
    }

    /// Collapses the edge `u`–`v`: its two triangles go, `u`'s others
    /// take `v`, and `v` moves to the best of where `u` and `v` were and
    /// their middle on the surface. Only when `u` and `v` share no
    /// neighbour but the third corners of the two triangles, and those
    /// keep three triangles each; and only when that makes `region`
    /// better ([`improves`]).
    fn collapse(&mut self, (u, v): (u32, u32), region: &[u32], before: (usize, usize)) -> bool {
        let holding: Vec<u32> = self.fan(u).filter(|&t| self.tri(t).contains(&v)).collect();
        let [t, o] = holding[..] else {
            return false;
        };
        let third = |tri: [u32; 3]| tri.into_iter().find(|&x| x != u && x != v);
        let (Some(x), Some(y)) = (third(self.tri(t)), third(self.tri(o))) else {
            return false;
        };
        if x == y {
            return false;
        }
        let nu = self.ring(&[u]);
        let common: Vec<u32> = self
            .ring(&[v])
            .into_iter()
            .filter(|w| *w != u && *w != v && nu.binary_search(w).is_ok())
            .collect();
        if common.len() != 2 || !common.contains(&x) || !common.contains(&y) {
            return false;
        }
        if self.fan(x).count() < 4 || self.fan(y).count() < 4 {
            return false;
        }
        let (pu, pv) = (
            self.mesh.positions[u as usize],
            self.mesh.positions[v as usize],
        );
        let saved: Vec<(u32, Vec<u32>)> = [u, v, x, y]
            .iter()
            .map(|&w| (w, self.adj.fan(w).to_vec()))
            .collect();
        let moved: Vec<u32> = self.fan(u).filter(|&s| s != t && s != o).collect();
        let old: Vec<[u32; 3]> = [t, o].iter().chain(&moved).map(|&s| self.tri(s)).collect();
        self.mesh.triangles[t as usize] = [DEAD; 3];
        self.mesh.triangles[o as usize] = [DEAD; 3];
        for &s in &moved {
            let tri = self.tri(s);
            self.mesh.triangles[s as usize] = tri.map(|w| if w == u { v } else { w });
        }
        {
            let fv = self.adj.fan_mut(v);
            fv.retain(|&s| s != t && s != o);
            fv.extend(&moved);
        }
        self.adj.fan_mut(u).clear();
        self.adj.fan_mut(x).retain(|&s| s != t && s != o);
        self.adj.fan_mut(y).retain(|&s| s != t && s != o);
        let mid = self.onto_surface((pu + pv) * 0.5);
        let mut best: Option<(usize, DVec3)> = None;
        for p in [pv, pu, mid] {
            self.mesh.positions[v as usize] = p;
            let now = self.score(region);
            if improves(now, before) && best.is_none_or(|b| now.0 + now.1 < b.0) {
                best = Some((now.0 + now.1, p));
            }
        }
        if let Some((_, p)) = best {
            self.mesh.positions[v as usize] = p;
            return true;
        }
        self.mesh.positions[v as usize] = pv;
        for (&s, tri) in [t, o].iter().chain(&moved).zip(old) {
            self.mesh.triangles[s as usize] = tri;
        }
        for (w, f) in saved {
            *self.adj.fan_mut(w) = f;
        }
        false
    }
}

/// Takes the folds out of `mesh`, a closed mesh of the zero set of `tape`
/// made with cells of `cell`: see the module docs. `means` is each
/// vertex's mass point (the mean of its crossings) when the mesher has it.
/// Triangles a collapse takes out are removed, and so are the vertices
/// that leaves unused (the others keep their order).
pub fn fix_folds(mesh: &mut MeshBody, means: Option<&[DVec3]>, tape: &Tape, cell: f64) -> FoldFix {
    let mut out = FoldFix::default();
    let first = mesh.folds(FOLD_COS);
    out.found = first.len();
    if first.is_empty() {
        return out;
    }
    let mut folds: Vec<(u32, u32, u32, u32)> = first
        .iter()
        .map(|f| {
            let [t, o] = f.triangles;
            (f.edge.0, f.edge.1, t, o)
        })
        .collect();
    let mut fx = Fixer {
        adj: Adj {
            base: Fans::new(mesh),
            changed: HashMap::new(),
        },
        mesh,
        means,
        tape,
        cell,
        ge: GradEval::new(),
    };
    for _ in 0..ROUNDS {
        if folds.is_empty() {
            break;
        }
        let corners: Vec<u32> = folds
            .iter()
            .flat_map(|&(_, _, t, o)| fx.tri(t).into_iter().chain(fx.tri(o)))
            .filter(|&v| v != DEAD)
            .collect();
        for &(a, b, t1, t2) in &folds {
            // Still this fold? A fix of an earlier one may have taken it.
            let (x, y) = (fx.tri(t1), fx.tri(t2));
            if !(alive(x) && alive(y) && runs(x, a, b) && runs(y, b, a)) {
                continue;
            }
            match (fx.normal(t1), fx.normal(t2)) {
                (Some(n1), Some(n2)) if n1.dot(n2) < FOLD_COS => {}
                _ => continue,
            }
            fx.fix((a, b, t1, t2), &mut out);
        }
        // Every change lies within two rings of the corners.
        let ring = fx.ring(&corners);
        let ring2 = fx.ring(&ring);
        let tris = fx.triangles(&ring2);
        folds = fx.folds_among(&tris);
    }
    out.left = folds.len();
    if out.collapsed > 0 {
        mesh.triangles.retain(|&t| alive(t));
        mesh.compact_unused();
    }
    out
}
