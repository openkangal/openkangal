// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face budget: half-edge collapses of the faceted triangles, cheapest
//! first by the quadric error of the original triangles' planes
//! (Garland–Heckbert), keeping every surviving vertex where it was. A
//! vertex on the border of one exact piece slides along that border only;
//! vertices where two constraints meet stay.

use super::work::{normal, Work, FOLD, FREE};
use glam::{DMat3, DVec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A quadric `Σ w (n·p + d)²` with its total weight.
#[derive(Clone, Copy, Debug)]
struct Quadric {
    a: DMat3,
    b: DVec3,
    c: f64,
    w: f64,
}

impl Quadric {
    /// No planes (not `DMat3::default()`, which is the identity).
    const ZERO: Quadric = Quadric {
        a: DMat3::ZERO,
        b: DVec3::ZERO,
        c: 0.0,
        w: 0.0,
    };

    fn plane(n: DVec3, p: DVec3, w: f64) -> Quadric {
        let d = -n.dot(p);
        Quadric {
            a: DMat3::from_cols(n * n.x, n * n.y, n * n.z) * w,
            b: n * d * w,
            c: d * d * w,
            w,
        }
    }

    fn add(&self, o: &Quadric) -> Quadric {
        Quadric {
            a: self.a + o.a,
            b: self.b + o.b,
            c: self.c + o.c,
            w: self.w + o.w,
        }
    }

    /// Root mean square distance of `p` to the planes.
    fn error(&self, p: DVec3) -> f64 {
        if self.w <= 0.0 {
            return 0.0;
        }
        let e = p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c;
        (e.max(0.0) / self.w).sqrt()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    /// Every triangle around is faceted.
    Free,
    /// On the border of one exact piece, between two border edges.
    Slide(u32),
    Locked,
}

#[derive(PartialEq)]
struct Candidate {
    cost: f64,
    u: u32,
    v: u32,
    stamp: u32,
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Candidate {
    fn cmp(&self, o: &Self) -> Ordering {
        // Cheapest first in a max-heap.
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.u.cmp(&self.u))
            .then_with(|| o.v.cmp(&self.v))
    }
}

struct Decimator<'w, 'a> {
    w: &'w mut Work<'a>,
    /// Every vertex where the input mesh had it (before the snap): what a
    /// removed vertex must stay near.
    input: &'w [DVec3],
    around: Vec<Vec<u32>>,
    quadric: Vec<Quadric>,
    /// The original vertices removed so far, each kept by the faceted
    /// triangle nearest it (within `hard`): a collapse re-homes the points
    /// of every triangle it changes, so every removed vertex stays within
    /// `hard` of the mesh.
    kept: Vec<Vec<DVec3>>,
    stamp: Vec<u32>,
    free_count: usize,
}

/// Collapses faceted triangles while there are more than `target` of them
/// and the cheapest collapse stays within `limit` (root mean square by the
/// quadrics). No collapse leaves a removed vertex farther than `hard` from
/// the faceted triangles, measured where the input had it (`input`: a
/// vertex snapped onto a piece's border is held at its input place, not
/// its snapped one, so the snap move does not add to the bound). Returns
/// the number of faceted triangles left.
pub(crate) fn decimate(
    w: &mut Work<'_>,
    input: &[DVec3],
    target: usize,
    limit: f64,
    hard: f64,
) -> usize {
    let n = w.pos.len();
    let mut around = vec![Vec::new(); n];
    let mut quadric = vec![Quadric::ZERO; n];
    let mut free_count = 0;
    for (t, tri) in w.tris.iter().enumerate() {
        if !w.alive[t] {
            continue;
        }
        for &v in tri {
            around[v as usize].push(t as u32);
        }
        if w.label[t] == FREE {
            free_count += 1;
            let [a, b, c] = tri.map(|i| w.pos[i as usize]);
            let cr = (b - a).cross(c - a);
            let area = 0.5 * cr.length();
            if area > 0.0 {
                let q = Quadric::plane(cr / (2.0 * area), a, area);
                for &v in tri {
                    quadric[v as usize] = quadric[v as usize].add(&q);
                }
            }
        }
    }
    let triangles = w.tris.len();
    let mut d = Decimator {
        w,
        input,
        around,
        quadric,
        kept: vec![Vec::new(); triangles],
        stamp: vec![0; n],
        free_count,
    };
    if d.free_count <= target {
        return d.free_count;
    }
    let mut heap = BinaryHeap::new();
    for u in 0..n as u32 {
        if let Some(c) = d.best(u) {
            heap.push(c);
        }
    }
    while d.free_count > target {
        let Some(c) = heap.pop() else {
            break;
        };
        if c.stamp != d.stamp[c.u as usize] {
            continue;
        }
        if c.cost > limit {
            break;
        }
        // Valid when pushed; recheck against the current neighbourhood.
        if !d.can_collapse(c.u, c.v) {
            if let Some(c) = d.best(c.u) {
                heap.push(c);
            }
            continue;
        }
        let Some(homes) = d.within(c.u, c.v, hard) else {
            continue;
        };
        let touched = d.collapse(c.u, c.v, homes);
        for x in touched {
            d.stamp[x as usize] = d.stamp[x as usize].wrapping_add(1);
            if let Some(c) = d.best(x) {
                heap.push(c);
            }
        }
    }
    d.free_count
}

impl Decimator<'_, '_> {
    fn neighbours(&self, u: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self.around[u as usize]
            .iter()
            .flat_map(|&t| self.w.tris[t as usize])
            .filter(|&x| x != u)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn class(&self, u: u32) -> Class {
        if self.w.cut_of.contains_key(&u) {
            return Class::Locked;
        }
        let mut piece = None;
        let mut any_free = false;
        for &t in &self.around[u as usize] {
            let t = t as usize;
            if self.w.piece[t] == FREE {
                if self.w.label[t] != FREE {
                    return Class::Locked;
                }
                any_free = true;
            } else {
                match piece {
                    None => piece = Some(self.w.piece[t]),
                    Some(p) if p != self.w.piece[t] => return Class::Locked,
                    _ => {}
                }
            }
        }
        match (any_free, piece) {
            (true, None) => Class::Free,
            (true, Some(p)) => {
                // Exactly two border edges: one fan of faceted triangles.
                let borders = self
                    .neighbours(u)
                    .into_iter()
                    .filter(|&x| self.is_border(u, x))
                    .count();
                if borders == 2 {
                    Class::Slide(p)
                } else {
                    Class::Locked
                }
            }
            _ => Class::Locked,
        }
    }

    /// The triangles holding edge `u`–`x`.
    fn holding(&self, u: u32, x: u32) -> Vec<u32> {
        self.around[u as usize]
            .iter()
            .copied()
            .filter(|&t| self.w.tris[t as usize].contains(&x))
            .collect()
    }

    /// Whether edge `u`–`x` lies between a faceted and an exact triangle.
    fn is_border(&self, u: u32, x: u32) -> bool {
        let h = self.holding(u, x);
        h.len() == 2
            && (self.w.label[h[0] as usize] == FREE) != (self.w.label[h[1] as usize] == FREE)
    }

    fn best(&self, u: u32) -> Option<Candidate> {
        let class = self.class(u);
        if class == Class::Locked {
            return None;
        }
        // The cheapest that can collapse: the costs first (a quadric
        // each), the costly checks in that order until one passes.
        let mut costs: Vec<(f64, u32)> = self
            .neighbours(u)
            .into_iter()
            .filter(|&v| match class {
                Class::Slide(p) => self.is_border(u, v) && self.touches_piece(v, p),
                _ => true,
            })
            .map(|v| {
                let q = self.quadric[u as usize].add(&self.quadric[v as usize]);
                (q.error(self.w.pos[v as usize]), v)
            })
            .collect();
        // Stable: of equal costs the first neighbour, as one pass in order.
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        costs
            .into_iter()
            .find(|&(_, v)| self.can_collapse(u, v))
            .map(|(cost, v)| Candidate {
                cost,
                u,
                v,
                stamp: self.stamp[u as usize],
            })
    }

    fn touches_piece(&self, v: u32, p: u32) -> bool {
        self.around[v as usize]
            .iter()
            .any(|&t| self.w.piece[t as usize] == p)
    }

    /// Link condition, and no triangle around `u` flipping or turning to a
    /// sliver when `u` moves to `v`.
    fn can_collapse(&self, u: u32, v: u32) -> bool {
        let shared = self.holding(u, v);
        if shared.len() != 2 {
            return false;
        }
        let mut opposite: Vec<u32> = shared
            .iter()
            .flat_map(|&t| self.w.tris[t as usize])
            .filter(|&x| x != u && x != v)
            .collect();
        opposite.sort_unstable();
        opposite.dedup();
        let nu = self.neighbours(u);
        let common = self
            .neighbours(v)
            .into_iter()
            .filter(|x| nu.binary_search(x).is_ok())
            .count();
        if common != opposite.len() {
            return false;
        }
        let pv = self.w.pos[v as usize];
        if self.folds_after(u, v, &shared) {
            return false;
        }
        let mut worst_before: f64 = 1.0;
        let mut worst_after: f64 = 1.0;
        for &t in &self.around[u as usize] {
            if shared.contains(&t) {
                continue;
            }
            let tri = self.w.tris[t as usize];
            let before = normal(&self.w.pos, tri);
            let moved = tri.map(|x| if x == u { v } else { x });
            let [a, b, c] = moved.map(|x| if x == v { pv } else { self.w.pos[x as usize] });
            let after = (b - a).cross(c - a).normalize_or_zero();
            // A triangle of no area before has no side to flip to.
            if after == DVec3::ZERO || (before != DVec3::ZERO && after.dot(before) < 0.2) {
                return false;
            }
            worst_before =
                worst_before.min(quality(&self.w.pos, tri.map(|x| self.w.pos[x as usize])));
            worst_after = worst_after.min(quality(&self.w.pos, [a, b, c]));
        }
        worst_after >= worst_before.min(0.05)
    }

    /// Whether moving `u` onto `v` folds two triangles around them back
    /// onto each other across an edge they share (a fin of no volume,
    /// which a boolean on the solid cannot pair).
    fn folds_after(&self, u: u32, v: u32, shared: &[u32]) -> bool {
        let pv = self.w.pos[v as usize];
        let mut fan: Vec<u32> = self.around[u as usize]
            .iter()
            .chain(&self.around[v as usize])
            .copied()
            .filter(|t| !shared.contains(t))
            .collect();
        fan.sort_unstable();
        fan.dedup();
        let after: Vec<([u32; 3], DVec3)> = fan
            .iter()
            .map(|&t| {
                let tri = self.w.tris[t as usize].map(|x| if x == u { v } else { x });
                let [a, b, c] = tri.map(|x| if x == v { pv } else { self.w.pos[x as usize] });
                (tri, (b - a).cross(c - a).normalize_or_zero())
            })
            .collect();
        for (i, (ta, na)) in after.iter().enumerate() {
            for (tb, nb) in &after[i + 1..] {
                let common = ta.iter().filter(|x| tb.contains(x)).count();
                // Three: a small piece of four triangles would end as two on
                // one another, a void that holds nothing.
                if common >= 2 && na.dot(*nb) < FOLD {
                    return true;
                }
            }
            // Across the edge away from `v`: a triangle outside the fan.
            if !ta.contains(&v) {
                continue;
            }
            let k = ta.iter().position(|&x| x == v).unwrap_or(0);
            let (x, y) = (ta[(k + 1) % 3], ta[(k + 2) % 3]);
            for o in self.holding(x, y) {
                if fan.binary_search(&o).is_err()
                    && normal(&self.w.pos, self.w.tris[o as usize]).dot(*na) < FOLD
                {
                    return true;
                }
            }
        }
        false
    }

    /// Where `u` and the points kept by the triangles around `u` go when
    /// `u` moves onto `v`: each to the nearest faceted triangle around `v`
    /// after the collapse, `None` when one is farther than `hard`.
    fn within(&self, u: u32, v: u32, hard: f64) -> Option<Vec<(u32, DVec3)>> {
        let pv = self.w.pos[v as usize];
        let fan: Vec<(u32, [DVec3; 3])> = self.around[u as usize]
            .iter()
            .chain(&self.around[v as usize])
            .filter(|&&t| {
                let tri = self.w.tris[t as usize];
                !(tri.contains(&u) && tri.contains(&v)) && self.w.label[t as usize] == FREE
            })
            .map(|&t| {
                (
                    t,
                    self.w.tris[t as usize]
                        .map(|x| if x == u { pv } else { self.w.pos[x as usize] }),
                )
            })
            .collect();
        // A vertex the work added (a seam's cut point) has no input place.
        let at = self
            .input
            .get(u as usize)
            .copied()
            .unwrap_or(self.w.pos[u as usize]);
        let points: Vec<DVec3> = std::iter::once(at)
            .chain(
                self.around[u as usize]
                    .iter()
                    .flat_map(|&t| self.kept[t as usize].iter().copied()),
            )
            .collect();
        if fan.is_empty() {
            // Only exact triangles around: their points are the snapped
            // surface's, not the facets'. (The points a faceted strip
            // between two pieces kept are dropped here: implicit-core.md
            // §15.4.)
            return Some(Vec::new());
        }
        let mut homes = Vec::with_capacity(points.len());
        for p in points {
            let (t, d) = fan
                .iter()
                .map(|&(t, tri)| (t, super::point_triangle(p, tri)))
                .fold(
                    (u32::MAX, f64::INFINITY),
                    |a, b| if b.1 < a.1 { b } else { a },
                );
            if d > hard {
                return None;
            }
            homes.push((t, p));
        }
        Some(homes)
    }

    /// Moves `u` onto `v`; returns the vertices whose neighbourhood changed.
    fn collapse(&mut self, u: u32, v: u32, homes: Vec<(u32, DVec3)>) -> Vec<u32> {
        let mut touched = self.neighbours(u);
        let around_u = std::mem::take(&mut self.around[u as usize]);
        for &t in &around_u {
            self.kept[t as usize].clear();
        }
        for (t, p) in homes {
            self.kept[t as usize].push(p);
        }
        for &t in &around_u {
            let tri = self.w.tris[t as usize];
            if tri.contains(&v) {
                self.w.alive[t as usize] = false;
                if self.w.label[t as usize] == FREE {
                    self.free_count -= 1;
                }
                for x in tri {
                    if x != u {
                        self.around[x as usize].retain(|&s| s != t);
                    }
                }
            } else {
                self.w.tris[t as usize] = tri.map(|x| if x == u { v } else { x });
                self.around[v as usize].push(t);
            }
        }
        let q = self.quadric[u as usize].add(&self.quadric[v as usize]);
        self.quadric[v as usize] = q;
        // The ring around `v` now: their costs or links changed. Farther
        // vertices keep their costs; a link they lost is caught when their
        // candidate is popped.
        touched.push(v);
        touched.extend(self.neighbours(v));
        touched.sort_unstable();
        touched.dedup();
        touched.retain(|&x| x != u);
        touched
    }
}

/// `4√3·area / Σ edge²`: 1 for an equilateral triangle, 0 for a sliver.
fn quality(_: &[DVec3], [a, b, c]: [DVec3; 3]) -> f64 {
    let area = 0.5 * (b - a).cross(c - a).length();
    let s = (b - a).length_squared() + (c - b).length_squared() + (a - c).length_squared();
    if s <= 0.0 {
        0.0
    } else {
        4.0 * 3f64.sqrt() * area / s
    }
}
