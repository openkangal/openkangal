// SPDX-License-Identifier: AGPL-3.0-or-later
//! Incremental 3D Delaunay tetrahedralisation (Bowyer 1981, Watson 1981)
//! with exact predicates.
//!
//! The points live inside a large box split into six tets, so every
//! inserted point has a containing tet and every real face has two sides.
//! A point is located by a visibility walk; its cavity is the connected set
//! of tets whose circumsphere contains it, grown where a face does not see the
//! point ([`crate::cavity`]), so the result is always a valid triangulation
//! even where the Delaunay one is not unique.
//!
//! The walk picks its first face by a generator with a fixed seed: the same
//! points in the same order give the same tets. Should it not arrive, every
//! tet is looked at.
//!
//! Insertion is split in two: [`Delaunay::cavity`] computes what would be
//! replaced without changing anything, so the caller can refuse the point
//! (encroachment rules of the refinement), and [`Delaunay::commit`] does it.
//!
//! Design: `docs/design/simulation-core.md`, `docs/design/mesher-robustness.md`.

use crate::cavity::Cavity;
use crate::predicates::orient;
use crate::HashMap;
use glam::DVec3;
use kangal_field::TET_FACES;

/// No tet (outside the enclosing box) or no vertex.
pub const NONE: u32 = u32::MAX;

/// Number of enclosing-box vertices, ids `0..SUPER`.
pub const SUPER: u32 = 8;

/// One tet: corners positively oriented, `n[k]` the neighbour across the
/// face opposite corner `k` (that face is `TET_FACES[k]`, outward).
#[derive(Clone, Copy, Debug)]
pub struct Tet {
    pub v: [u32; 4],
    pub n: [u32; 4],
    pub alive: bool,
    /// Inside the solid (set by the mesher).
    pub inside: bool,
    pub(crate) stamp: u32,
}

/// Why a point cannot be inserted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertError {
    /// The point coincides with vertex `0`.
    Duplicate(u32),
    /// The point is outside the enclosing box or the walk failed.
    Outside,
}

#[derive(Clone, Debug)]
pub struct Delaunay {
    pub pts: Vec<DVec3>,
    pub tets: Vec<Tet>,
    free: Vec<u32>,
    /// A live tet holding each vertex.
    pub hint: Vec<u32>,
    stamp: u32,
    rng: u64,
    last: u32,
}

impl Delaunay {
    /// An empty triangulation of the box `[lo, hi]` grown on every side by
    /// several times its size.
    pub fn new(lo: DVec3, hi: DVec3) -> Delaunay {
        let c = (lo + hi) * 0.5;
        let l = (hi - lo).max_element().max(1e-9) * 4.0;
        let mut pts = Vec::with_capacity(8);
        for i in 0..8u32 {
            let s = DVec3::new(
                if i & 1 != 0 { 1.0 } else { -1.0 },
                if i & 2 != 0 { 1.0 } else { -1.0 },
                if i & 4 != 0 { 1.0 } else { -1.0 },
            );
            pts.push(c + s * l);
        }
        // Six Kuhn tets around the diagonal 0-7.
        let mut tets = Vec::new();
        for perm in [
            [1u32, 2, 4],
            [1, 4, 2],
            [2, 1, 4],
            [2, 4, 1],
            [4, 1, 2],
            [4, 2, 1],
        ] {
            let a = perm[0];
            let b = a | perm[1];
            let mut v = [0, a, b, 7];
            if orient(pts[0], pts[a as usize], pts[b as usize], pts[7]) < 0.0 {
                v.swap(1, 2);
            }
            tets.push(Tet {
                v,
                n: [NONE; 4],
                alive: true,
                inside: false,
                stamp: 0,
            });
        }
        let mut d = Delaunay {
            pts,
            tets,
            free: Vec::new(),
            hint: vec![0; 8],
            stamp: 0,
            rng: 0x9e37_79b9_7f4a_7c15,
            last: 0,
        };
        d.link_all();
        for t in 0..d.tets.len() {
            for &v in &d.tets[t].v {
                d.hint[v as usize] = t as u32;
            }
        }
        d
    }

    /// Recompute every neighbour link from the corner lists.
    pub fn link_all(&mut self) {
        let mut map: HashMap<[u32; 3], (u32, u8)> = HashMap::default();
        for t in 0..self.tets.len() {
            if !self.tets[t].alive {
                continue;
            }
            self.tets[t].n = [NONE; 4];
            for k in 0..4 {
                let key = face_key(self.face(t as u32, k));
                if let Some((o, ok)) = map.remove(&key) {
                    self.tets[t].n[k] = o;
                    self.tets[o as usize].n[ok as usize] = t as u32;
                } else {
                    map.insert(key, (t as u32, k as u8));
                }
            }
        }
    }

    /// Corner ids of face `k` of tet `t`, outward.
    #[inline]
    pub fn face(&self, t: u32, k: usize) -> [u32; 3] {
        let v = &self.tets[t as usize].v;
        let f = TET_FACES[k];
        [v[f[0]], v[f[1]], v[f[2]]]
    }

    /// The face of the tet across face `k` of `t` that is the same one. Not only a
    /// look for `t` among its neighbours: a sliver taken off the skin and the tet that
    /// comes to lie on it have two faces in common.
    pub(crate) fn back(&self, t: u32, k: usize) -> Option<usize> {
        let nb = self.tets[t as usize].n[k];
        let key = face_key(self.face(t, k));
        let links = self.tets.get(nb as usize)?.n;
        (0..4).find(|&j| links[j] == t && face_key(self.face(nb, j)) == key)
    }

    #[inline]
    pub(crate) fn p(&self, v: u32) -> DVec3 {
        self.pts[v as usize]
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// A live tet to start walks from.
    fn start_tet(&self, hint: u32) -> u32 {
        if hint != NONE && (hint as usize) < self.tets.len() && self.tets[hint as usize].alive {
            return hint;
        }
        if (self.last as usize) < self.tets.len() && self.tets[self.last as usize].alive {
            return self.last;
        }
        self.tets.iter().position(|t| t.alive).unwrap_or(0) as u32
    }

    /// The tet containing `p` (on its boundary counts), by a stochastic
    /// visibility walk from `hint`; by looking at every tet when the walk
    /// has not arrived after more steps than any sane walk takes.
    pub fn locate(&mut self, p: DVec3, hint: u32) -> Result<u32, InsertError> {
        if !p.is_finite() {
            return Err(InsertError::Outside);
        }
        let mut t = self.start_tet(hint);
        let mut found = None;
        'walk: for _ in 0..4 * self.tets.len() + 1000 {
            let k0 = (self.rand() % 4) as usize;
            for j in 0..4 {
                let k = (k0 + j) % 4;
                if self.beyond(t, k, p) {
                    let nb = self.tets[t as usize].n[k];
                    if nb == NONE {
                        return Err(InsertError::Outside);
                    }
                    t = nb;
                    continue 'walk;
                }
            }
            found = Some(t);
            break;
        }
        let t = found
            .or_else(|| self.holding(p))
            .ok_or(InsertError::Outside)?;
        for &v in &self.tets[t as usize].v {
            if self.pts[v as usize] == p {
                return Err(InsertError::Duplicate(v));
            }
        }
        self.last = t;
        Ok(t)
    }

    /// Whether `p` lies strictly beyond face `k` of tet `t`.
    #[inline]
    fn beyond(&self, t: u32, k: usize, p: DVec3) -> bool {
        let f = self.face(t, k);
        orient(self.p(f[0]), self.p(f[1]), self.p(f[2]), p) > 0.0
    }

    /// The first live tet that holds `p`, over all of them.
    pub(crate) fn holding(&self, p: DVec3) -> Option<u32> {
        (0..self.tets.len() as u32)
            .find(|&t| self.tets[t as usize].alive && (0..4).all(|k| !self.beyond(t, k, p)))
    }

    pub(crate) fn next_stamp(&mut self) -> u32 {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            for t in &mut self.tets {
                t.stamp = 0;
            }
            self.stamp = 1;
        }
        self.stamp
    }

    /// Whether tet `t` was marked by the last [`Delaunay::cavity`] call.
    #[inline]
    pub fn in_last_cavity(&self, t: u32) -> bool {
        t != NONE && self.tets[t as usize].stamp == self.stamp
    }

    fn alloc(&mut self, t: Tet) -> u32 {
        if let Some(id) = self.free.pop() {
            self.tets[id as usize] = t;
            id
        } else {
            self.tets.push(t);
            (self.tets.len() - 1) as u32
        }
    }

    /// Add a point without inserting it (see [`Delaunay::commit`]).
    pub fn add_point(&mut self, p: DVec3) -> u32 {
        self.pts.push(p);
        self.hint.push(NONE);
        (self.pts.len() - 1) as u32
    }

    /// Insert the added point `vp`, replacing the tets of `cav` (from
    /// [`Delaunay::cavity`] for that point, with no change in between).
    /// Returns the new tets; tet `i` of the result is built on
    /// `cav.faces[i]` (its face 3, opposite the new vertex).
    pub fn commit(&mut self, vp: u32, cav: &Cavity) -> Vec<u32> {
        // Collect base faces and their outside neighbours (with the back
        // link slot) before any slot is reused.
        struct Base {
            f: [u32; 3],
            out: u32,
            back: usize,
        }
        let bases: Vec<Base> = cav
            .faces
            .iter()
            .map(|&(t, k)| {
                let out = self.tets[t as usize].n[k as usize];
                let back = if out == NONE {
                    0
                } else {
                    self.back(t, k as usize)
                        .expect("neighbour links are symmetric")
                };
                Base {
                    f: self.face(t, k as usize),
                    out,
                    back,
                }
            })
            .collect();
        for &t in &cav.tets {
            self.tets[t as usize].alive = false;
            self.free.push(t);
        }
        let mut new = Vec::with_capacity(bases.len());
        let mut side: HashMap<(u32, u32), (u32, u8)> =
            HashMap::with_capacity_and_hasher(bases.len() * 3, Default::default());
        for b in &bases {
            let [a, bb, c] = b.f;
            // (a, c, b, p): positive since p is on the inner side.
            let v = [a, c, bb, vp];
            let id = self.alloc(Tet {
                v,
                n: [NONE, NONE, NONE, b.out],
                alive: true,
                inside: false,
                stamp: 0,
            });
            if b.out != NONE {
                self.tets[b.out as usize].n[b.back] = id;
            }
            // Faces through p: opposite corner 0, 1, 2; each holds the other
            // two base corners.
            for k in 0..3usize {
                let (x, y) = match k {
                    0 => (v[1], v[2]),
                    1 => (v[0], v[2]),
                    _ => (v[0], v[1]),
                };
                let key = (x.min(y), x.max(y));
                if let Some((o, ok)) = side.remove(&key) {
                    self.tets[id as usize].n[k] = o;
                    self.tets[o as usize].n[ok as usize] = id;
                } else {
                    side.insert(key, (id, k as u8));
                }
            }
            for &x in &v {
                self.hint[x as usize] = id;
            }
            new.push(id);
        }
        debug_assert!(side.is_empty(), "cavity boundary is not closed");
        self.last = new[0];
        new
    }

    /// Insert `p` as a new vertex (locate, cavity, add, commit).
    pub fn insert(&mut self, p: DVec3, hint: u32) -> Result<(u32, Vec<u32>, Cavity), InsertError> {
        let t = self.locate(p, hint)?;
        let cav = self.cavity(p, t)?;
        let v = self.add_point(p);
        let new = self.commit(v, &cav);
        Ok((v, new, cav))
    }

    /// Insert the added point `v` (locate, cavity, commit).
    pub fn insert_vertex(&mut self, v: u32, hint: u32) -> Result<(Vec<u32>, Cavity), InsertError> {
        let p = self.pts[v as usize];
        let t = self.locate(p, hint)?;
        let cav = self.cavity(p, t)?;
        let new = self.commit(v, &cav);
        Ok((new, cav))
    }

    /// Live tets holding vertex `v`.
    pub fn star(&self, v: u32) -> Vec<u32> {
        let mut h = self.hint[v as usize];
        if h == NONE || !self.tets[h as usize].alive || !self.tets[h as usize].v.contains(&v) {
            match self.tets.iter().position(|t| t.alive && t.v.contains(&v)) {
                Some(t) => h = t as u32,
                None => return Vec::new(),
            }
        }
        let mut out = vec![h];
        let mut i = 0;
        while i < out.len() {
            let t = out[i];
            i += 1;
            let tet = self.tets[t as usize];
            for k in 0..4 {
                if tet.v[k] == v {
                    continue;
                }
                let nb = tet.n[k];
                if nb != NONE && !out.contains(&nb) {
                    out.push(nb);
                }
            }
        }
        out
    }

    /// Whether the edge `(a, b)` is in the triangulation.
    pub fn has_edge(&self, a: u32, b: u32) -> bool {
        self.star(a)
            .iter()
            .any(|&t| self.tets[t as usize].v.contains(&b))
    }

    /// The tet and local face holding triangle `(a, b, c)`, if present.
    pub fn find_face(&self, a: u32, b: u32, c: u32) -> Option<(u32, usize)> {
        for t in self.star(a) {
            let v = self.tets[t as usize].v;
            if v.contains(&b) && v.contains(&c) {
                let k = (0..4).find(|&k| v[k] != a && v[k] != b && v[k] != c)?;
                return Some((t, k));
            }
        }
        None
    }

    /// Check links, orientation and the empty-sphere property (tests only:
    /// quadratic).
    #[cfg(test)]
    pub fn validate(&self, delaunay: bool) {
        use crate::predicates::insphere;
        for (t, tet) in self.tets.iter().enumerate() {
            if !tet.alive {
                continue;
            }
            let p = tet.v.map(|v| self.pts[v as usize]);
            assert!(orient(p[0], p[1], p[2], p[3]) > 0.0, "tet {t} not positive");
            for k in 0..4 {
                let nb = tet.n[k];
                if nb == NONE {
                    continue;
                }
                let o = &self.tets[nb as usize];
                assert!(o.alive);
                assert!(o.n.contains(&(t as u32)));
            }
            if delaunay {
                for (i, &q) in self.pts.iter().enumerate() {
                    if tet.v.contains(&(i as u32)) {
                        continue;
                    }
                    assert!(insphere(p[0], p[1], p[2], p[3], q) <= 0.0, "not Delaunay");
                }
            }
        }
    }
}

/// Sorted corner ids of a face, as a hash key.
#[inline]
pub fn face_key(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

/// Order points along a Morton (Z-order) curve, for insertion with short
/// walks.
pub fn morton_order(pts: &[DVec3]) -> Vec<usize> {
    if pts.is_empty() {
        return Vec::new();
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in pts {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let ext = (hi - lo).max_element().max(1e-300);
    let spread = |mut x: u64| {
        x &= 0x1f_ffff;
        x = (x | x << 32) & 0x1f00000000ffff;
        x = (x | x << 16) & 0x1f0000ff0000ff;
        x = (x | x << 8) & 0x100f00f00f00f00f;
        x = (x | x << 4) & 0x10c30c30c30c30c3;
        x = (x | x << 2) & 0x1249249249249249;
        x
    };
    let mut keyed: Vec<(u64, usize)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let q = (*p - lo) / ext * 2_097_151.0;
            let k = spread(q.x as u64) | spread(q.y as u64) << 1 | spread(q.z as u64) << 2;
            (k, i)
        })
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
#[path = "delaunay_tests.rs"]
mod tests;
