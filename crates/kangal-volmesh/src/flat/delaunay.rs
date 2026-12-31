// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles of points in the plane with sides that have to be there: points
//! one by one after A. Bowyer and D. F. Watson (Comput. J. 24 (1981) 162,
//! 167), then the wanted sides by exchanging diagonals (S. W. Sloan, Adv.
//! Eng. Softw. 9 (1987) 34). Signs are exact.

use super::plane::P;
use robust::{incircle, orient2d, Coord};
use std::collections::HashSet;

pub(super) const NONE: u32 = u32::MAX;

fn at(p: P) -> Coord<f64> {
    Coord { x: p[0], y: p[1] }
}

/// Positive when `c` lies to the left of the way from `a` to `b`.
pub(super) fn side(a: P, b: P, c: P) -> f64 {
    orient2d(at(a), at(b), at(c))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Tri {
    /// To the left all round.
    pub v: [u32; 3],
    /// Beyond the side that faces each corner.
    pub n: [u32; 3],
    /// Is that side a wanted one?
    pub fixed: [bool; 3],
    pub alive: bool,
    /// Between the boundaries, once that is known.
    pub inside: bool,
}

pub(super) struct Triangles {
    pub points: Vec<P>,
    pub tris: Vec<Tri>,
    /// One triangle at each point.
    at: Vec<u32>,
    last: u32,
}

/// Why a side could not be made.
pub(super) enum Blocked {
    /// It crosses this wanted side.
    By([u32; 2]),
    /// It goes through this point.
    Through(u32),
    /// The exchanges do not end.
    Stuck,
}

impl Triangles {
    /// Room for points no farther than `reach` from `middle`. Its first three
    /// points are those of a triangle around everything.
    pub fn around(middle: P, reach: f64) -> Triangles {
        let r = 40.0 * reach;
        let corner = |x: f64, y: f64| [middle[0] + r * x, middle[1] + r * y];
        Triangles {
            points: vec![corner(-1.9, -1.1), corner(1.9, -1.1), corner(0.0, 2.1)],
            tris: vec![Tri {
                v: [0, 1, 2],
                n: [NONE; 3],
                fixed: [false; 3],
                alive: true,
                inside: false,
            }],
            at: vec![0; 3],
            last: 0,
        }
    }

    pub fn corners(&self, t: u32) -> [P; 3] {
        self.tris[t as usize].v.map(|v| self.points[v as usize])
    }

    /// The triangle `p` is in. With `within`, `None` when a wanted side is in
    /// the way from triangle `from`.
    pub fn find(&self, p: P, from: Option<u32>, within: bool) -> Option<u32> {
        let mut t = from.unwrap_or(self.last);
        if !self.tris[t as usize].alive {
            t = self.tris.iter().position(|t| t.alive)? as u32;
        }
        // The first side asked changes, so the walk cannot go in a ring.
        for step in 0..4 * self.tris.len() + 10 {
            let tri = &self.tris[t as usize];
            let c = self.corners(t);
            let out = (0..3)
                .map(|k| (k + step) % 3)
                .find(|k| side(c[(k + 1) % 3], c[(k + 2) % 3], p) < 0.0);
            let Some(k) = out else { return Some(t) };
            if within && tri.fixed[k] || tri.n[k] == NONE {
                return None;
            }
            t = tri.n[k];
        }
        None
    }

    /// The triangles whose circle `p` is in, as far as no wanted side is
    /// between, and the sides around them: the triangle and its side.
    /// `None` when they lie on both sides of a wanted one.
    pub fn cavity(&self, p: P, start: u32) -> Option<(Vec<u32>, Vec<(u32, usize)>)> {
        let mut own = vec![start];
        let mut seen: HashSet<u32> = HashSet::from([start]);
        let mut rim = Vec::new();
        let mut i = 0;
        while i < own.len() {
            let t = own[i];
            i += 1;
            let tri = self.tris[t as usize];
            for k in 0..3 {
                let n = tri.n[k];
                if n != NONE && seen.contains(&n) {
                    continue;
                }
                let takes = n != NONE && !tri.fixed[k] && {
                    let c = self.corners(n);
                    incircle(at(c[0]), at(c[1]), at(c[2]), at(p)) > 0.0
                };
                if takes {
                    seen.insert(n);
                    own.push(n);
                } else {
                    rim.push((t, k));
                }
            }
        }
        let is_within = |(t, k): &(u32, usize)| seen.contains(&self.tris[*t as usize].n[*k]);
        (!rim.iter().any(is_within)).then_some((own, rim))
    }

    /// Adds `p` with the cavity found for it. `None` when a side of the rim
    /// does not see it.
    pub fn fill(&mut self, p: P, own: &[u32], rim: &[(u32, usize)]) -> Option<u32> {
        let ends = |s: &Self, (t, k): (u32, usize)| {
            let v = s.tris[t as usize].v;
            [v[(k + 1) % 3], v[(k + 2) % 3]]
        };
        for e in rim {
            let [a, b] = ends(self, *e).map(|v| self.points[v as usize]);
            if side(a, b, p) <= 0.0 {
                return None;
            }
        }
        let new = self.points.len() as u32;
        self.points.push(p);
        let first = self.tris.len() as u32;
        let inside = self.tris[own[0] as usize].inside;
        let mut starts = std::collections::HashMap::new();
        for (i, e) in rim.iter().enumerate() {
            let [a, b] = ends(self, *e);
            let old = self.tris[e.0 as usize];
            let t = first + i as u32;
            self.tris.push(Tri {
                v: [a, b, new],
                n: [NONE, NONE, old.n[e.1]],
                fixed: [false, false, old.fixed[e.1]],
                alive: true,
                inside,
            });
            starts.insert(a, t);
            self.at[a as usize] = t;
            self.at[b as usize] = t;
            if old.n[e.1] != NONE {
                let beyond = &mut self.tris[old.n[e.1] as usize];
                let k = beyond
                    .n
                    .iter()
                    .position(|n| *n == e.0)
                    .expect("a neighbour");
                beyond.n[k] = t;
            }
        }
        for t in first..self.tris.len() as u32 {
            // Across `b new` begins the triangle at `b`.
            let b = self.tris[t as usize].v[1];
            let next = starts[&b];
            self.tris[t as usize].n[0] = next;
            self.tris[next as usize].n[1] = t;
        }
        for t in own {
            let old = &mut self.tris[*t as usize];
            // Whoever takes what is inside must not find it again.
            (old.alive, old.inside) = (false, false);
        }
        self.at.push(first);
        self.last = first;
        Some(new)
    }

    pub fn insert(&mut self, p: P) -> Option<u32> {
        let t = self.find(p, None, false)?;
        let (own, rim) = self.cavity(p, t)?;
        self.fill(p, &own, &rim)
    }

    /// The triangles around a point.
    fn around_point(&self, v: u32) -> Vec<u32> {
        let mut out = vec![self.at[v as usize]];
        let mut i = 0;
        while i < out.len() {
            let tri = &self.tris[out[i] as usize];
            i += 1;
            for k in 0..3 {
                let n = tri.n[k];
                if tri.v[k] != v && n != NONE && !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }

    /// The triangle with the side from `a` to `b`, and the place of that side.
    fn with_side(&self, a: u32, b: u32) -> Option<(u32, usize)> {
        self.around_point(a).into_iter().find_map(|t| {
            let v = self.tris[t as usize].v;
            (0..3)
                .find(|k| v[(k + 1) % 3] == a && v[(k + 2) % 3] == b)
                .map(|k| (t, k))
        })
    }

    pub fn mark(&mut self, a: u32, b: u32, fixed: bool) -> bool {
        let both = [self.with_side(a, b), self.with_side(b, a)];
        for (t, k) in both.into_iter().flatten() {
            self.tris[t as usize].fixed[k] = fixed;
        }
        both.iter().any(Option::is_some)
    }

    /// Exchanges the side `k` of `t` for the other diagonal of the two
    /// triangles beside it.
    fn exchange(&mut self, t: u32, k: usize) {
        let one = self.tris[t as usize];
        let o = one.n[k];
        let two = self.tris[o as usize];
        let j = two.n.iter().position(|n| *n == t).expect("a neighbour");
        let (p, a, b) = (one.v[k], one.v[(k + 1) % 3], one.v[(k + 2) % 3]);
        let q = two.v[j];
        // Beyond b-p and p-a of the one, a-q and q-b of the other.
        let (bp, pa) = ((k + 1) % 3, (k + 2) % 3);
        let (aq, qb) = ((j + 1) % 3, (j + 2) % 3);
        // The other goes round as q, b, a: beyond its corner b lies a-q.
        self.tris[t as usize] = Tri {
            v: [p, a, q],
            n: [two.n[aq], o, one.n[pa]],
            fixed: [two.fixed[aq], false, one.fixed[pa]],
            ..one
        };
        self.tris[o as usize] = Tri {
            v: [p, q, b],
            n: [two.n[qb], one.n[bp], t],
            fixed: [two.fixed[qb], one.fixed[bp], false],
            ..two
        };
        for (n, was, now) in [(two.n[aq], o, t), (one.n[bp], t, o)] {
            if n != NONE {
                let n = &mut self.tris[n as usize].n;
                let at = n.iter().position(|x| *x == was).expect("a neighbour");
                n[at] = now;
            }
        }
        self.at[p as usize] = t;
        self.at[a as usize] = t;
        self.at[q as usize] = t;
        self.at[b as usize] = o;
    }

    /// Makes `a b` a side.
    pub fn force(&mut self, a: u32, b: u32) -> Result<(), Blocked> {
        if self.mark(a, b, true) {
            return Ok(());
        }
        let [pa, pb] = [a, b].map(|v| self.points[v as usize]);
        let mut across = self.crossed(a, b)?;
        let mut left = 50 * across.len() + 200;
        let mut made = Vec::new();
        while let Some([u, v]) = across.pop() {
            left -= 1;
            if left == 0 {
                return Err(Blocked::Stuck);
            }
            let Some((t, k)) = self.with_side(u, v) else {
                return Err(Blocked::Stuck);
            };
            let o = self.tris[t as usize].n[k];
            let p = self.tris[t as usize].v[k];
            let two = self.tris[o as usize];
            let q = two.v[two.n.iter().position(|n| *n == t).expect("a neighbour")];
            let [x, y, cu, cv] = [p, q, u, v].map(|v| self.points[v as usize]);
            if side(x, cu, y) <= 0.0 || side(y, cv, x) <= 0.0 {
                // Not convex yet: later.
                across.insert(0, [u, v]);
                continue;
            }
            self.exchange(t, k);
            let ends = [p, q].iter().any(|v| *v == a || *v == b);
            if !ends && side(pa, pb, x) * side(pa, pb, y) < 0.0 {
                across.insert(0, [p, q]);
            } else {
                made.push([p, q]);
            }
        }
        if !self.mark(a, b, true) {
            return Err(Blocked::Stuck);
        }
        self.settle(made);
        Ok(())
    }

    /// The sides the way from `a` to `b` crosses.
    fn crossed(&self, a: u32, b: u32) -> Result<Vec<[u32; 2]>, Blocked> {
        let [pa, pb] = [a, b].map(|v| self.points[v as usize]);
        let mut now = None;
        for t in self.around_point(a) {
            let v = self.tris[t as usize].v;
            let k = v.iter().position(|v| *v == a).expect("its own corner");
            let (u, w) = (v[(k + 1) % 3], v[(k + 2) % 3]);
            let [pu, pw] = [u, w].map(|v| self.points[v as usize]);
            let (su, sw) = (side(pa, pb, pu), side(pa, pb, pw));
            for (s, p, v) in [(su, pu, u), (sw, pw, w)] {
                let ahead = (p[0] - pa[0]) * (pb[0] - pa[0]) + (p[1] - pa[1]) * (pb[1] - pa[1]);
                if s == 0.0 && ahead > 0.0 {
                    return Err(Blocked::Through(v));
                }
            }
            // `a u w` goes to the left: u is right of the way, w left of it.
            if su < 0.0 && sw > 0.0 {
                now = Some((t, k));
            }
        }
        let Some((mut t, mut k)) = now else {
            return Err(Blocked::Stuck);
        };
        let mut out = Vec::new();
        for _ in 0..self.tris.len() {
            let tri = &self.tris[t as usize];
            let (u, w) = (tri.v[(k + 1) % 3], tri.v[(k + 2) % 3]);
            if tri.fixed[k] {
                return Err(Blocked::By([u, w]));
            }
            out.push([u, w]);
            let o = tri.n[k];
            if o == NONE {
                return Err(Blocked::Stuck);
            }
            let two = &self.tris[o as usize];
            let j = two.n.iter().position(|n| *n == t).expect("a neighbour");
            let q = two.v[j];
            if q == b {
                return Ok(out);
            }
            let s = side(pa, pb, self.points[q as usize]);
            if s == 0.0 {
                return Err(Blocked::Through(q));
            }
            // On through the side whose ends lie on both sides of the way.
            let drop = if s > 0.0 { w } else { u };
            k = two.v.iter().position(|v| *v == drop).expect("a corner");
            t = o;
        }
        Err(Blocked::Stuck)
    }

    /// Exchanges sides until each triangle's circle is free again.
    fn settle(&mut self, mut open: Vec<[u32; 2]>) {
        let mut left = 100 * open.len() + 100;
        while let (Some([u, v]), true) = (open.pop(), left > 0) {
            left -= 1;
            let Some((t, k)) = self.with_side(u, v) else {
                continue;
            };
            let tri = self.tris[t as usize];
            let o = tri.n[k];
            if tri.fixed[k] || o == NONE {
                continue;
            }
            let two = self.tris[o as usize];
            let q = two.v[two.n.iter().position(|n| *n == t).expect("a neighbour")];
            let c = self.corners(t);
            let far = at(self.points[q as usize]);
            if incircle(at(c[0]), at(c[1]), at(c[2]), far) > 0.0 {
                let p = tri.v[k];
                self.exchange(t, k);
                open.extend([[p, u], [u, q], [q, v], [v, p]]);
            }
        }
    }

    /// Finds what lies between the wanted sides: all that cannot be reached
    /// from outside, nor from a place in a `hole`.
    pub fn find_inside(&mut self, hole: Option<P>) {
        let mut open: Vec<u32> = (0..self.tris.len() as u32)
            .filter(|t| {
                let t = &self.tris[*t as usize];
                t.alive && t.v.iter().any(|v| *v < 3)
            })
            .collect();
        open.extend(hole.and_then(|p| self.find(p, None, false)));
        let mut out = vec![false; self.tris.len()];
        open.iter().for_each(|t| out[*t as usize] = true);
        while let Some(t) = open.pop() {
            let tri = self.tris[t as usize];
            for k in 0..3 {
                let n = tri.n[k];
                if n != NONE && !tri.fixed[k] && !out[n as usize] {
                    out[n as usize] = true;
                    open.push(n);
                }
            }
        }
        for (t, out) in self.tris.iter_mut().zip(out) {
            t.inside = t.alive && !out;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(t: &Triangles) {
        for (i, tri) in t.tris.iter().enumerate().filter(|(_, t)| t.alive) {
            let c = t.corners(i as u32);
            assert!(side(c[0], c[1], c[2]) > 0.0, "turned over");
            for k in 0..3 {
                if tri.n[k] == NONE {
                    continue;
                }
                let o = &t.tris[tri.n[k] as usize];
                assert!(o.alive);
                let j = o.n.iter().position(|n| *n == i as u32).expect("both ways");
                assert_eq!(tri.v[(k + 1) % 3], o.v[(j + 2) % 3]);
                assert_eq!(tri.fixed[k], o.fixed[j]);
            }
        }
    }

    #[test]
    fn sides_are_there_when_they_are_wanted() {
        let mut t = Triangles::around([0.0, 0.0], 10.0);
        let mut x = 0.37_f64;
        let mut ids = Vec::new();
        for _ in 0..300 {
            let mut next = || {
                x = (x * 9301.0 + 0.2113).fract();
                20.0 * x - 10.0
            };
            let p = [next(), next()];
            ids.extend(t.insert(p));
        }
        sound(&t);
        assert!(ids.len() > 290);
        let left = t.insert([-9.99, 0.001]).unwrap();
        let right = t.insert([9.99, 0.002]).unwrap();
        assert!(t.force(left, right).is_ok());
        sound(&t);
        assert!(t.with_side(left, right).is_some());
        // Another one across it is told.
        let low = t.insert([0.013, -9.99]).unwrap();
        let high = t.insert([0.012, 9.99]).unwrap();
        assert!(matches!(t.force(low, high), Err(Blocked::By(_))));
    }

    #[test]
    fn a_square_grid_and_its_inside() {
        let mut t = Triangles::around([2.0, 2.0], 4.0);
        let mut id = vec![vec![0; 5]; 5];
        for (i, row) in id.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = t.insert([i as f64, j as f64]).unwrap();
            }
        }
        for k in 0..4 {
            for (a, b) in [
                (id[k][0], id[k + 1][0]),
                (id[4][k], id[4][k + 1]),
                (id[k][4], id[k + 1][4]),
                (id[0][k], id[0][k + 1]),
            ] {
                assert!(t.force(a, b).is_ok());
            }
        }
        t.find_inside(None);
        sound(&t);
        assert_eq!(t.tris.iter().filter(|t| t.inside).count(), 32);
    }
}
