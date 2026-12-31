// SPDX-License-Identifier: AGPL-3.0-or-later
//! The working mesh of a conversion: triangles labelled with the region
//! whose surface they lie on, grown, split into connected pieces, and cut
//! open along a seam where a piece wraps around a periodic surface.

use crate::curve::nearest_periodic;
use crate::surface::Surface;
use glam::DVec3;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// No region / no piece: a free (faceted) triangle.
pub(crate) const FREE: u32 = u32::MAX;

/// Fewest triangles of an exact piece; smaller ones are faceted.
const MIN_PIECE: usize = 2;

/// An exact piece: a connected set of triangles on one region's surface.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub region: u32,
    /// The least original triangle in it (a stable order and identity).
    pub first: u32,
}

/// An unordered mesh edge.
pub(crate) fn key(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Work<'a> {
    pub pos: Vec<DVec3>,
    pub tris: Vec<[u32; 3]>,
    pub alive: Vec<bool>,
    /// The input triangle every triangle comes from.
    pub origin: Vec<u32>,
    /// Region of every triangle, `FREE` when faceted.
    pub label: Vec<u32>,
    /// Piece of every triangle, `FREE` when faceted.
    pub piece: Vec<u32>,
    pub pieces: Vec<Piece>,
    /// Seam edges, with the cut plane they lie in.
    pub seams: HashMap<(u32, u32), u32>,
    /// The cut plane every vertex lies in, if any.
    pub cut_of: HashMap<u32, u32>,
    pub cut_planes: Vec<Surface>,
    pub surfaces: &'a [Option<Surface>],
    pub tol: f64,
}

/// The directed edges of the live triangles: `(a, b)` to the triangle
/// holding it.
pub(crate) fn edge_map(tris: &[[u32; 3]], alive: &[bool]) -> HashMap<(u32, u32), u32> {
    let mut m = HashMap::with_capacity(tris.len() * 3);
    for (t, tri) in tris.iter().enumerate() {
        if !alive[t] {
            continue;
        }
        for k in 0..3 {
            m.insert((tri[k], tri[(k + 1) % 3]), t as u32);
        }
    }
    m
}

/// Two faces across an edge whose outward normals' dot is below this are
/// folded onto each other (a fin or crack of no volume).
pub(crate) const FOLD: f64 = -0.999_99;

/// Unit normal of a triangle (zero when degenerate).
pub(crate) fn normal(pos: &[DVec3], t: [u32; 3]) -> DVec3 {
    let [a, b, c] = t.map(|i| pos[i as usize]);
    (b - a).cross(c - a).normalize_or_zero()
}

impl<'a> Work<'a> {
    /// Triangles labelled by `regions` where all their corners lie within
    /// the tolerance of the region's surface; `free` forces some faceted.
    pub fn new(
        pos: &[DVec3],
        tris: &[[u32; 3]],
        regions: &[u32],
        surfaces: &'a [Option<Surface>],
        free: &[bool],
        tol: f64,
    ) -> Work<'a> {
        let label = tris
            .iter()
            .enumerate()
            .map(|(t, tri)| {
                let r = regions[t];
                match surfaces.get(r as usize).and_then(|s| s.as_ref()) {
                    Some(s)
                        if !free[t] && tri.iter().all(|&v| s.distance(pos[v as usize]) <= tol) =>
                    {
                        r
                    }
                    _ => FREE,
                }
            })
            .collect();
        Work {
            pos: pos.to_vec(),
            tris: tris.to_vec(),
            alive: vec![true; tris.len()],
            origin: (0..tris.len() as u32).collect(),
            label,
            piece: vec![FREE; tris.len()],
            pieces: Vec::new(),
            seams: HashMap::new(),
            cut_of: HashMap::new(),
            cut_planes: Vec::new(),
            surfaces,
            tol,
        }
    }

    pub fn surface(&self, region: u32) -> &Surface {
        self.surfaces[region as usize]
            .as_ref()
            .expect("a labelled region has a surface")
    }

    /// Whether triangle `t` lies on region `r`'s surface: every corner
    /// within the tolerance and the normal within 45° of the surface's
    /// (either sense).
    fn fits(&self, t: usize, r: u32) -> bool {
        let s = self.surface(r);
        let tri = self.tris[t];
        if !tri
            .iter()
            .all(|&v| s.distance(self.pos[v as usize]) <= self.tol)
        {
            return false;
        }
        let c = tri.iter().map(|&v| self.pos[v as usize]).sum::<DVec3>() / 3.0;
        let n = s.normal(s.project(c));
        normal(&self.pos, tri).dot(n).abs() > std::f64::consts::FRAC_1_SQRT_2
    }

    /// Faceted triangles next to a labelled one join its region when they
    /// lie on its surface (a lattice wall meeting a skin at a shallow
    /// angle): the boundary moves to where the free surface leaves the
    /// exact one by more than the tolerance.
    pub fn grow(&mut self, free: &[bool]) {
        let edges = edge_map(&self.tris, &self.alive);
        let mut queue: Vec<usize> = (0..self.tris.len())
            .filter(|&t| self.alive[t] && self.label[t] != FREE)
            .collect();
        while let Some(t) = queue.pop() {
            let r = self.label[t];
            let tri = self.tris[t];
            for k in 0..3 {
                let Some(&n) = edges.get(&(tri[(k + 1) % 3], tri[k])) else {
                    continue;
                };
                let n = n as usize;
                if self.label[n] == FREE && !free[self.origin[n] as usize] && self.fits(n, r) {
                    self.label[n] = r;
                    queue.push(n);
                }
            }
        }
    }

    /// Splits the labelled triangles into pieces connected across edges
    /// (not across seams); pieces too small are faceted.
    pub fn find_pieces(&mut self) {
        let edges = edge_map(&self.tris, &self.alive);
        self.piece = vec![FREE; self.tris.len()];
        self.pieces.clear();
        for start in 0..self.tris.len() {
            if !self.alive[start] || self.label[start] == FREE || self.piece[start] != FREE {
                continue;
            }
            let r = self.label[start];
            let id = self.pieces.len() as u32;
            let mut members = vec![start];
            self.piece[start] = id;
            let mut i = 0;
            while i < members.len() {
                let t = members[i];
                i += 1;
                let tri = self.tris[t];
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    if self.seams.contains_key(&key(a, b)) {
                        continue;
                    }
                    if let Some(&n) = edges.get(&(b, a)) {
                        let n = n as usize;
                        if self.label[n] == r && self.piece[n] == FREE {
                            self.piece[n] = id;
                            members.push(n);
                        }
                    }
                }
            }
            if members.len() < MIN_PIECE {
                for &t in &members {
                    self.piece[t] = FREE;
                    self.label[t] = FREE;
                }
                continue;
            }
            let first = members.iter().map(|&t| self.origin[t]).min().unwrap_or(0);
            self.pieces.push(Piece { region: r, first });
        }
    }

    /// The live triangles of every piece.
    pub fn members(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.pieces.len()];
        for t in 0..self.tris.len() {
            if self.alive[t] && self.piece[t] != FREE {
                out[self.piece[t] as usize].push(t);
            }
        }
        out
    }

    /// Facets the triangles of piece `p`.
    pub fn facet(&mut self, members: &[usize]) {
        for &t in members {
            self.label[t] = FREE;
            self.piece[t] = FREE;
        }
    }

    /// Whether a piece wraps around its surface's periodic directions:
    /// `(u, v)`. The parameters are unwrapped along the piece's edges; a
    /// vertex reached twice a period apart closes a loop around.
    fn wraps(&self, s: &Surface, members: &[usize]) -> (bool, bool) {
        let d = s.domain();
        if d.u_period.is_none() && d.v_period.is_none() {
            return (false, false);
        }
        let mut uv: HashMap<u32, glam::DVec2> = HashMap::new();
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for &t in members {
            let tri = self.tris[t];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                if self.seams.contains_key(&key(a, b)) {
                    continue;
                }
                adj.entry(a).or_default().push(b);
            }
        }
        let (mut wu, mut wv) = (false, false);
        let mut verts: Vec<u32> = adj.keys().copied().collect();
        verts.sort_unstable();
        for &start in &verts {
            if uv.contains_key(&start) {
                continue;
            }
            uv.insert(start, s.project(self.pos[start as usize]));
            let mut stack = vec![start];
            while let Some(a) = stack.pop() {
                let ua = uv[&a];
                for &b in adj.get(&a).map(Vec::as_slice).unwrap_or(&[]) {
                    let mut ub = s.project(self.pos[b as usize]);
                    if let Some(p) = d.u_period {
                        ub.x = nearest_periodic(ub.x, ua.x, p);
                    }
                    if let Some(p) = d.v_period {
                        ub.y = nearest_periodic(ub.y, ua.y, p);
                    }
                    match uv.get(&b) {
                        Some(old) => {
                            if d.u_period.is_some_and(|p| (old.x - ub.x).abs() > 0.5 * p) {
                                wu = true;
                            }
                            if d.v_period.is_some_and(|p| (old.y - ub.y).abs() > 0.5 * p) {
                                wv = true;
                            }
                        }
                        None => {
                            uv.insert(b, ub);
                            stack.push(b);
                        }
                    }
                }
            }
        }
        (wu, wv)
    }

    /// Prepares the pieces on periodic surfaces: a piece reaching a pole
    /// (sphere pole, cone apex), wrapping where no seam can be cut, or still
    /// wrapping after the cut is faceted; a piece of a surface of
    /// revolution wrapping around its axis is cut open along a half plane
    /// through the axis (its seam). Returns whether anything was cut.
    pub fn open_wrapped(&mut self) -> bool {
        let members = self.members();
        let mut cut_any = false;
        for (p, m) in members.iter().enumerate() {
            let s = self.surface(self.pieces[p].region).clone();
            let reach = m
                .iter()
                .flat_map(|&t| {
                    let tri = self.tris[t];
                    (0..3).map(move |k| (tri[k], tri[(k + 1) % 3]))
                })
                .map(|(a, b)| self.pos[a as usize].distance(self.pos[b as usize]))
                .fold(0.0f64, f64::max)
                + self.tol;
            let near_pole = s.poles().iter().any(|pole| {
                m.iter().any(|&t| {
                    self.tris[t]
                        .iter()
                        .any(|&v| self.pos[v as usize].distance(pole.point) <= reach)
                })
            });
            if near_pole {
                self.facet(m);
                continue;
            }
            let (wu, wv) = self.wraps(&s, m);
            if wv || (wu && axis_frame(&s).is_none()) {
                self.facet(m);
                continue;
            }
            if wu && !self.cut(&s, m) {
                self.facet(m);
                continue;
            }
            cut_any |= wu;
        }
        cut_any
    }

    /// Cuts the triangles `m` of a piece on surface of revolution `s` by
    /// the half plane through its axis at the angle where the piece has the
    /// widest gap between vertices. The new edges are seams.
    fn cut(&mut self, s: &Surface, m: &[usize]) -> bool {
        let Some(frame) = axis_frame(s) else {
            return false;
        };
        let mut angles: Vec<f64> = m
            .iter()
            .flat_map(|&t| self.tris[t])
            .map(|v| s.project(self.pos[v as usize]).x.rem_euclid(TAU))
            .collect();
        angles.sort_by(f64::total_cmp);
        angles.dedup();
        let Some(&last) = angles.last() else {
            return false;
        };
        let mut best = (angles[0] + TAU - last, last);
        for w in angles.windows(2) {
            if w[1] - w[0] > best.0 {
                best = (w[1] - w[0], w[0]);
            }
        }
        let u0 = best.1 + 0.5 * best.0;
        let e = frame.x * u0.cos() + frame.y * u0.sin();
        let n = e.cross(frame.z).normalize();
        let o = frame.origin;
        let plane = Surface::Plane(crate::geom::Plane {
            origin: o,
            x: e,
            y: frame.z,
        });
        let side = |p: DVec3| n.dot(p - o) >= 0.0;
        // The cut points of the piece's edges that cross the half plane.
        let mut points: HashMap<(u32, u32), u32> = HashMap::new();
        let cut_id = self.cut_planes.len() as u32;
        for &t in m {
            let tri = self.tris[t];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);
                if side(pa) == side(pb) || points.contains_key(&key(a, b)) {
                    continue;
                }
                let (da, db) = (n.dot(pa - o), n.dot(pb - o));
                let x = pa.lerp(pb, da / (da - db));
                if e.dot(x - o) <= 0.0 {
                    continue;
                }
                let v = self.pos.len() as u32;
                self.pos.push(x);
                self.cut_of.insert(v, cut_id);
                points.insert(key(a, b), v);
            }
        }
        if points.is_empty() {
            return false;
        }
        self.cut_planes.push(plane);
        let in_piece: HashSet<usize> = m.iter().copied().collect();
        let edges = edge_map(&self.tris, &self.alive);
        let mut split: Vec<usize> = m.to_vec();
        for &(a, b) in points.keys() {
            for d in [(a, b), (b, a)] {
                if let Some(&t) = edges.get(&d) {
                    if !in_piece.contains(&(t as usize)) {
                        split.push(t as usize);
                    }
                }
            }
        }
        split.sort_unstable();
        split.dedup();
        for t in split {
            let tri = self.tris[t];
            let cuts: Vec<usize> = (0..3)
                .filter(|&k| points.contains_key(&key(tri[k], tri[(k + 1) % 3])))
                .collect();
            let x = |k: usize| points[&key(tri[k % 3], tri[(k + 1) % 3])];
            let new: Vec<[u32; 3]> = match cuts.as_slice() {
                [] => continue,
                &[k] => {
                    let (a, b, c) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                    let xa = x(k);
                    vec![[a, xa, c], [xa, b, c]]
                }
                &[k0, k1] => {
                    // The corner shared by the two cut edges.
                    let k = if (k0 + 1) % 3 == k1 { k1 } else { k0 };
                    let (a, b, c) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                    let (xab, xca) = (x(k), x(k + 2));
                    if in_piece.contains(&t) {
                        self.seams.insert(key(xab, xca), cut_id);
                    }
                    vec![[a, xab, xca], [xab, b, c], [xab, c, xca]]
                }
                _ => return false,
            };
            self.alive[t] = false;
            for tri in new {
                self.tris.push(tri);
                self.alive.push(true);
                self.origin.push(self.origin[t]);
                self.label.push(self.label[t]);
                self.piece.push(self.piece[t]);
            }
        }
        true
    }
}

/// The frame of a surface of revolution whose `u` turns about `frame.z`.
pub(crate) fn axis_frame(s: &Surface) -> Option<crate::geom::Frame> {
    match s {
        Surface::Cylinder(c) => Some(c.frame),
        Surface::Cone(c) => Some(c.frame),
        Surface::Sphere(c) => Some(c.frame),
        Surface::Torus(c) => Some(c.frame),
        _ => None,
    }
}
