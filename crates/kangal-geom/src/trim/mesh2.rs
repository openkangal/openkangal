// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangle mesh in the chart: point location, insertion and flips.

use super::*;

impl Mesh2 {
    pub(super) fn new(uv: Vec<DVec2>, p: Vec<DVec3>, t: Vec<[usize; 3]>) -> Mesh2 {
        let mut directed: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, tr) in t.iter().enumerate() {
            for k in 0..3 {
                directed
                    .entry((tr[k], tr[(k + 1) % 3]))
                    .or_default()
                    .push(i);
            }
        }
        let across = |a: usize, b: usize| match (directed.get(&(b, a)), directed.get(&(a, b))) {
            // Only a clean pair of opposite uses is a link.
            (Some(back), Some(fwd)) if back.len() == 1 && fwd.len() == 1 => back[0],
            _ => NONE,
        };
        let n = t
            .iter()
            .map(|tr| [0, 1, 2].map(|k| across(tr[k], tr[(k + 1) % 3])))
            .collect();
        let mut at = vec![NONE; uv.len()];
        for (i, tr) in t.iter().enumerate() {
            for &v in tr {
                at[v] = i;
            }
        }
        Mesh2 { uv, p, t, n, at }
    }

    /// Links are symmetric and every triangle is counter-clockwise in the
    /// parameter plane (a test check: a debug build must behave like a release
    /// build, which does not stop on it).
    #[cfg(test)]
    pub(super) fn problem(&self) -> Option<String> {
        for i in 0..self.t.len() {
            let [a, b, c] = self.t[i];
            if self.orient(a, b, c) <= 0.0 {
                return Some(format!(
                    "triangle {i} {:?} is not counter-clockwise",
                    self.t[i]
                ));
            }
            for k in 0..3 {
                if self.n[i][k] != NONE && self.opposite(i, k).is_none() {
                    return Some(format!("link {i}.{k} is not symmetric"));
                }
            }
        }
        None
    }

    fn orient(&self, a: usize, b: usize, c: usize) -> f64 {
        (self.uv[b] - self.uv[a]).perp_dot(self.uv[c] - self.uv[a])
    }

    pub(super) fn add_point(&mut self, uv: DVec2, p: DVec3) -> usize {
        self.uv.push(uv);
        self.p.push(p);
        self.at.push(NONE);
        self.uv.len() - 1
    }

    /// Repoints the link of triangle `i` from `from` to `to`.
    fn relink(&mut self, i: usize, from: usize, to: usize) {
        if i != NONE {
            if let Some(k) = (0..3).find(|&k| self.n[i][k] == from) {
                self.n[i][k] = to;
            }
        }
    }

    /// Triangle and slot across edge `k` of triangle `i`.
    pub(super) fn opposite(&self, i: usize, k: usize) -> Option<(usize, usize)> {
        let j = self.n[i][k];
        if j == NONE {
            return None;
        }
        let (a, b) = (self.t[i][k], self.t[i][(k + 1) % 3]);
        let l = (0..3).find(|&l| self.t[j][l] == b && self.t[j][(l + 1) % 3] == a)?;
        Some((j, l))
    }

    /// Flips edge `k` of triangle `i` when both new triangles are
    /// counter-clockwise and, unless `force`, when the opposite vertex lies in
    /// the circumcircle (in the plane scaled by `metric` at the quad centre,
    /// or unscaled). Pushes the edges of the quad that may now need flipping.
    fn try_flip(
        &mut self,
        i: usize,
        k: usize,
        metric: Option<&Chart>,
        force: bool,
        stack: &mut Vec<(usize, usize)>,
    ) -> bool {
        let Some((j, l)) = self.opposite(i, k) else {
            return false;
        };
        let (a, b, c) = (self.t[i][k], self.t[i][(k + 1) % 3], self.t[i][(k + 2) % 3]);
        let d = self.t[j][(l + 2) % 3];
        if !force {
            // Never make a triangle with two copies of one point in space
            // (both copies of a seam point, or of a pole). Removing such a
            // triangle is fine: refusing every quad with two copies left
            // triangles joining the two sides of a seam — across the whole
            // face of a torus, whose four sides are seams — unflippable, and
            // refinement made long fans of them (100 000 triangles at 64
            // segments).
            let (pa, pb, pc, pd) = (self.p[a], self.p[b], self.p[c], self.p[d]);
            if pa == pd || pd == pc || pa == pc || pb == pd || pb == pc {
                return false;
            }
        }
        if self.orient(a, d, c) <= 0.0 || self.orient(d, b, c) <= 0.0 {
            return false;
        }
        if !force {
            let map = match metric {
                Some(chart) => {
                    let centre = (self.uv[a] + self.uv[b] + self.uv[c] + self.uv[d]) / 4.0;
                    chart.metric(centre)
                }
                None => DMat2::IDENTITY,
            };
            if !map.determinant().is_finite() || map.determinant() <= 0.0 {
                return false;
            }
            let [pa, pb, pc, pd] = [a, b, c, d].map(|v| map * self.uv[v]);
            if !in_circle(pa, pb, pc, pd) {
                return false;
            }
        }
        let (nbc, nca) = (self.n[i][(k + 1) % 3], self.n[i][(k + 2) % 3]);
        let (nad, ndb) = (self.n[j][(l + 1) % 3], self.n[j][(l + 2) % 3]);
        self.t[i] = [a, d, c];
        self.n[i] = [nad, j, nca];
        self.t[j] = [d, b, c];
        self.n[j] = [ndb, nbc, i];
        self.relink(nad, j, i);
        self.relink(nbc, i, j);
        self.mark([i, j]);
        stack.extend([(i, 0), (i, 2), (j, 0), (j, 1)]);
        true
    }

    pub(super) fn legalize(&mut self, mut stack: Vec<(usize, usize)>, metric: Option<&Chart>) {
        let mut budget = 20 * self.t.len() + 1000;
        while let Some((i, k)) = stack.pop() {
            if budget == 0 {
                break;
            }
            if self.try_flip(i, k, metric, false, &mut stack) {
                budget -= 1;
            }
        }
    }

    pub(super) fn all_edges(&self) -> Vec<(usize, usize)> {
        (0..self.t.len())
            .flat_map(|i| (0..3).map(move |k| (i, k)))
            .collect()
    }

    /// Walks from triangle `start` towards `q` across the edges `q` lies
    /// beyond; falls back to [`Mesh2::locate`] when the walk leaves the mesh
    /// or takes too long.
    pub(super) fn locate_from(&self, start: usize, q: DVec2) -> Option<Location> {
        let mut i = start.min(self.t.len().saturating_sub(1));
        for _ in 0..self.t.len() {
            let beyond = (0..3).find(|&k| {
                let (a, b) = (self.uv[self.t[i][k]], self.uv[self.t[i][(k + 1) % 3]]);
                (b - a).perp_dot(q - a) < 0.0
            });
            match beyond {
                None => return self.locate_in(&[i], q).or_else(|| self.locate(q)),
                Some(k) if self.n[i][k] != NONE => i = self.n[i][k],
                Some(_) => break,
            }
        }
        self.locate(q)
    }

    /// The triangle containing `q`, or the edge it lies on.
    fn locate(&self, q: DVec2) -> Option<Location> {
        let all: Vec<usize> = (0..self.t.len()).collect();
        self.locate_in(&all, q)
    }

    fn locate_in(&self, candidates: &[usize], q: DVec2) -> Option<Location> {
        for &i in candidates {
            let [a, b, c] = self.t[i].map(|v| self.uv[v]);
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let slack = (hi - lo) * 1e-9;
            if q.cmplt(lo - slack).any() || q.cmpgt(hi + slack).any() {
                continue;
            }
            let corners = [a, b, c];
            // Signed distances of q from the three edge lines.
            let d = [0, 1, 2].map(|k| {
                let (u, w) = (corners[k], corners[(k + 1) % 3]);
                (w - u).perp_dot(q - u) / (w - u).length()
            });
            let size = (hi - lo).max_element();
            let eps = 1e-10 * size;
            if d.iter().any(|&x| x < -eps) {
                continue;
            }
            let on: Vec<usize> = (0..3).filter(|&k| d[k] <= eps).collect();
            return match on[..] {
                [] => Some(Location::Inside(i)),
                [k] => Some(Location::OnEdge(i, k)),
                // At a vertex: nothing to insert.
                _ => None,
            };
        }
        None
    }

    /// Inserts vertex `v` strictly inside triangle `i`.
    pub(super) fn insert_in(&mut self, i: usize, v: usize) -> Vec<(usize, usize)> {
        let [a, b, c] = self.t[i];
        let [nab, nbc, nca] = self.n[i];
        let (j, l) = (self.t.len(), self.t.len() + 1);
        self.t[i] = [a, b, v];
        self.n[i] = [nab, j, l];
        self.t.push([b, c, v]);
        self.n.push([nbc, l, i]);
        self.t.push([c, a, v]);
        self.n.push([nca, i, j]);
        self.relink(nbc, i, j);
        self.relink(nca, i, l);
        self.mark([i, j, l]);
        vec![(i, 0), (j, 0), (l, 0)]
    }

    /// Inserts vertex `v` on edge `k` of triangle `i` (an interior edge, or a
    /// boundary edge of the triangulation's hull).
    pub(super) fn insert_on(&mut self, i: usize, k: usize, v: usize) -> Vec<(usize, usize)> {
        let (a, b, c) = (self.t[i][k], self.t[i][(k + 1) % 3], self.t[i][(k + 2) % 3]);
        let (nbc, nca) = (self.n[i][(k + 1) % 3], self.n[i][(k + 2) % 3]);
        let i2 = self.t.len();
        match self.opposite(i, k) {
            Some((j, l)) => {
                let d = self.t[j][(l + 2) % 3];
                let (nad, ndb) = (self.n[j][(l + 1) % 3], self.n[j][(l + 2) % 3]);
                let j2 = i2 + 1;
                self.t[i] = [a, v, c];
                self.n[i] = [j2, i2, nca];
                self.t[j] = [b, v, d];
                self.n[j] = [i2, j2, ndb];
                self.t.push([v, b, c]);
                self.n.push([j, nbc, i]);
                self.t.push([v, a, d]);
                self.n.push([i, nad, j]);
                self.relink(nbc, i, i2);
                self.relink(nad, j, j2);
                self.mark([i, j, i2, j2]);
                vec![(i, 2), (i2, 1), (j, 2), (j2, 1)]
            }
            None => {
                self.t[i] = [a, v, c];
                self.n[i] = [NONE, i2, nca];
                self.t.push([v, b, c]);
                self.n.push([NONE, nbc, i]);
                self.relink(nbc, i, i2);
                self.mark([i, i2]);
                vec![(i, 2), (i2, 1)]
            }
        }
    }

    /// Notes the triangles as places to find their corners at.
    fn mark<const N: usize>(&mut self, triangles: [usize; N]) {
        for i in triangles {
            for v in self.t[i] {
                self.at[v] = i;
            }
        }
    }

    /// The triangles round vertex `v`.
    fn fan(&self, v: usize) -> Vec<usize> {
        let first = self.at[v];
        let mut out = Vec::new();
        if first == NONE {
            return out;
        }
        out.push(first);
        // One way round, and from the mesh's border back the other way.
        for back in [0, 2] {
            let mut i = first;
            while let Some(k) = (0..3).find(|&k| self.t[i][k] == v) {
                i = self.n[i][(k + back) % 3];
                if i == first {
                    return out;
                }
                if i == NONE || out.len() > self.t.len() {
                    break;
                }
                out.push(i);
            }
        }
        out
    }

    fn has_edge(&self, a: usize, b: usize) -> bool {
        self.fan(a).iter().any(|&i| self.t[i].contains(&b))
    }

    /// Whether the way from vertex `a` to `b` crosses the edge `u w`.
    fn is_crossed(&self, a: usize, b: usize, [u, w]: [usize; 2]) -> bool {
        ![u, w].iter().any(|v| [a, b].contains(v))
            && crosses(self.uv[a], self.uv[b], self.uv[u], self.uv[w])
    }

    /// The ends of edge `k` of triangle `i`.
    fn ends(&self, i: usize, k: usize) -> [usize; 2] {
        [self.t[i][k], self.t[i][(k + 1) % 3]]
    }

    /// The edges that the straight way from vertex `a` to vertex `b` crosses,
    /// in the order they are met; `None` where it runs through a vertex.
    fn crossed(&self, a: usize, b: usize) -> Option<VecDeque<[usize; 2]>> {
        let cut = |i: usize, k: usize| self.is_crossed(a, b, self.ends(i, k));
        let first = |i: usize| (0..3).find(|&k| cut(i, k)).map(|k| (i, k));
        let mut next = self.fan(a).into_iter().find_map(first)?;
        let mut out = VecDeque::new();
        for _ in 0..self.t.len() {
            out.push_back(self.ends(next.0, next.1));
            let (j, l) = self.opposite(next.0, next.1)?;
            if self.t[j].contains(&b) {
                return Some(out);
            }
            let k = [(l + 1) % 3, (l + 2) % 3]
                .into_iter()
                .find(|&k| cut(j, k))?;
            next = (j, k);
        }
        None
    }

    /// The triangle and slot of the edge `u w`, from either side.
    fn slot(&self, [u, w]: [usize; 2]) -> Option<(usize, usize)> {
        self.fan(u).into_iter().find_map(|i| {
            let on = |e: [usize; 2]| e == [u, w] || e == [w, u];
            (0..3).find(|&k| on(self.ends(i, k))).map(|k| (i, k))
        })
    }

    /// Makes `a b` an edge by flipping the edges that cross it. They wait in
    /// a queue and each has its turn: one that cannot be flipped yet, or whose
    /// flip crosses `a b` again, goes to the end. (Always flipping the first
    /// one that can be turned the same edge back and forth.)
    pub(super) fn recover(&mut self, a: usize, b: usize) -> bool {
        if self.has_edge(a, b) {
            return true;
        }
        let mut waiting = self.crossed(a, b).unwrap_or_else(|| {
            let ends = |(i, k)| self.ends(i, k);
            let mut all: VecDeque<_> = (self.all_edges().into_iter().map(ends))
                .filter(|&e| e[0] < e[1] && self.is_crossed(a, b, e))
                .collect();
            all.make_contiguous().sort_unstable();
            all
        });
        let mut budget = waiting.len() * waiting.len() + 16;
        // The edges in a row that could not be flipped.
        let mut stuck = 0;
        while let Some(edge) = waiting.pop_front() {
            let Some((i, k)) = self.slot(edge) else {
                return false;
            };
            if budget > 0 && self.try_flip(i, k, None, true, &mut Vec::new()) {
                budget -= 1;
                stuck = 0;
                // The flip leaves `[a, d, c]` in triangle `i`.
                let across = [self.t[i][1], self.t[i][2]];
                if self.is_crossed(a, b, across) {
                    waiting.push_back(across);
                }
            } else {
                waiting.push_back(edge);
                stuck += 1;
                if stuck >= waiting.len() {
                    return false;
                }
            }
        }
        self.has_edge(a, b)
    }
}

/// Is `d` strictly inside the circumcircle of the counter-clockwise `a b c`?
fn in_circle(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (ad, bd, cd) = (a - d, b - d, c - d);
    let det = ad.length_squared() * bd.perp_dot(cd) - bd.length_squared() * ad.perp_dot(cd)
        + cd.length_squared() * ad.perp_dot(bd);
    let size = ad
        .length_squared()
        .max(bd.length_squared())
        .max(cd.length_squared());
    det > 1e-12 * size * size
}

/// Do segments `a b` and `c d` cross at one point inside both?
pub(super) fn crosses(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let o = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    let (o1, o2, o3, o4) = (o(a, b, c), o(a, b, d), o(c, d, a), o(c, d, b));
    ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0))
        && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0))
}
