// SPDX-License-Identifier: AGPL-3.0-or-later
//! Local thickness of a solid: how far the opposite face is, through the
//! material (a wall) or through the air (a gap), and the report of the
//! thinnest places a window can show.
//!
//! A ray along the exact normal leaves a point of a face, inwards for a
//! wall and outwards for a gap. The first face it crosses counts only when
//! it faces back within [`OPPOSED_ANGLE`]: the neighbour behind a corner is
//! not an opposite wall. On curved faces the triangles only find the face;
//! the distance is worked out on the exact surfaces.
//!
//! Two faces that meet in a sharp edge (or a point) have a thickness that
//! runs out to zero. Such pairs are marked, and listed as sharp edges with
//! their angle instead of as a wall of thickness zero.
//!
//! Design: `docs/design/proximity-sizing.md`.

use crate::predicates::point_triangle_distance;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use kangal_geom::bvh::Bvh;
use kangal_geom::geom::{Mesh, Ray, Tri};
use kangal_geom::surface::Surface;
use std::collections::{BTreeMap, BTreeSet};

/// Two faces are opposite each other when they are at most this far from
/// parallel, degrees.
pub const OPPOSED_ANGLE: f64 = 40.0;

/// Triangles of a free-form face that tell how far they are from it: its
/// largest ones.
const LOOKED_AT: usize = 64;
/// What the others may be farther off.
const OTHERS: f64 = 1.5;
/// The triangles are near enough to a free-form face where they are off by
/// less than this part of the thickness.
const NEAR_ENOUGH: f64 = 0.02;

/// What lies between two opposite faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Space {
    /// Material.
    Wall,
    /// Air.
    Gap,
}

/// A measured thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thickness {
    pub space: Space,
    /// Distance between the two points, mm.
    pub value: f64,
    /// The two ends, on `faces[0]` and `faces[1]`.
    pub at: [DVec3; 2],
    pub faces: [FaceId; 2],
}

/// An edge where two faces meet at a small angle: the thickness runs out to
/// zero there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharpEdge {
    pub edge: EdgeId,
    pub faces: [FaceId; 2],
    /// `Wall`: a sharp edge of material; `Gap`: a sharp groove.
    pub space: Space,
    /// Angle between the faces at the middle of the edge, degrees.
    pub angle: f64,
    pub at: DVec3,
}

/// The thickness of a solid.
#[derive(Clone, Debug, Default)]
pub struct ThicknessReport {
    pub smallest_wall: Option<Thickness>,
    pub smallest_gap: Option<Thickness>,
    /// The smallest thickness of every pair of opposite faces, thinnest
    /// first. Pairs that meet at a sharp angle are not in it.
    pub pairs: Vec<Thickness>,
    pub sharp_edges: Vec<SharpEdge>,
}

/// Keep the thinnest hit of each pair of faces.
pub(crate) fn keep_thinnest(best: &mut BTreeMap<(Space, FaceId, FaceId), Hit>, hit: Hit) {
    let [a, b] = hit.faces;
    best.entry((hit.space, a.min(b), a.max(b)))
        .and_modify(|h| {
            if hit.t < h.t {
                *h = hit;
            }
        })
        .or_insert(hit);
}

/// One measurement.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub space: Space,
    pub t: f64,
    pub p: DVec3,
    /// Unit direction from `p` to the opposite face.
    pub dir: DVec3,
    pub faces: [FaceId; 2],
    /// The two faces meet at a small angle somewhere.
    pub sharp: bool,
}

impl Hit {
    pub fn thickness(&self) -> Thickness {
        Thickness {
            space: self.space,
            value: self.t,
            at: [self.p, self.p + self.dir * self.t],
            faces: self.faces,
        }
    }
}

/// How densely [`Probe::walk`] measures.
pub(crate) struct Plan<L: Fn(Space) -> f64, R: Fn(&Hit) -> f64> {
    /// What is measured: walls, gaps or both.
    pub spaces: &'static [Space],
    /// Largest edge of a piece.
    pub spacing: f64,
    /// Thicknesses above this are of no interest.
    pub limit: L,
    /// Where the thickness changes, pieces are cut down to this edge length.
    pub resolve: R,
}

/// The solid ready to be measured.
pub(crate) struct Probe<'a> {
    pub solid: &'a Solid,
    pub tris: &'a [Tri],
    tree: Bvh,
    /// Distance of the triangles of each face from its surface.
    deviation: Vec<f64>,
    largest_deviation: f64,
    /// Pairs of faces (smaller id first) that meet at a small angle.
    sharp: BTreeSet<(FaceId, FaceId)>,
    pub sharp_edges: Vec<SharpEdge>,
    pub diagonal: f64,
    /// Lengths below this are zero.
    eps: f64,
    /// Smallest cosine between a ray and the normal of an opposite face.
    opposed: f64,
}

impl<'a> Probe<'a> {
    /// `tess` is a triangulation of `solid` with outward normals.
    pub fn new(solid: &'a Solid, tess: &'a Mesh) -> Probe<'a> {
        let boxes: Vec<(DVec3, DVec3)> = tess
            .tris
            .iter()
            .map(|t| {
                (
                    t.p[0].min(t.p[1]).min(t.p[2]),
                    t.p[0].max(t.p[1]).max(t.p[2]),
                )
            })
            .collect();
        let (lo, hi) = boxes.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), b| (lo.min(b.0), hi.max(b.1)),
        );
        let diagonal = if boxes.is_empty() {
            0.0
        } else {
            (hi - lo).length()
        };
        let deviation = deviations(solid, &tess.tris);
        let mut probe = Probe {
            solid,
            tris: &tess.tris,
            tree: Bvh::new(&boxes),
            largest_deviation: deviation.iter().copied().fold(0.0, f64::max),
            deviation,
            sharp: BTreeSet::new(),
            sharp_edges: Vec::new(),
            diagonal,
            eps: 1e-9 * diagonal,
            opposed: OPPOSED_ANGLE.to_radians().cos(),
        };
        probe.find_sharp();
        probe
    }

    /// `wanted`, or more when the faces would fall into too many pieces.
    pub fn spacing(&self, wanted: f64) -> f64 {
        let area: f64 = self
            .tris
            .iter()
            .map(|t| 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length())
            .sum();
        wanted.max((area / 1e4).sqrt())
    }

    /// The pairs of faces that meet at a small angle: at a shared vertex or
    /// in the middle of a shared edge their normals are opposed.
    fn find_sharp(&mut self) {
        let solid = self.solid;
        let mut at_vertex: Vec<Vec<FaceId>> = vec![Vec::new(); solid.vertices.len()];
        // For each edge its uses: the face and whether it runs backwards.
        let mut uses: Vec<Vec<(FaceId, bool)>> = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                uses[ce.edge].push((f, ce.reversed));
                let e = &solid.edges[ce.edge];
                for v in [e.start, e.end] {
                    if !at_vertex[v].contains(&f) {
                        at_vertex[v].push(f);
                    }
                }
            }
        }
        let normal = |f: FaceId, p: DVec3| {
            let face = &solid.faces[f];
            face.normal(face.surface.project(p))
        };
        for (v, faces) in at_vertex.iter().enumerate() {
            let p = solid.vertices[v];
            let is_apex = |f: FaceId| {
                matches!(&solid.faces[f].surface, Surface::Cone(c)
                    if c.apex().distance(p) <= 1e-6 * self.diagonal)
            };
            let normals: Vec<DVec3> = faces.iter().map(|&f| normal(f, p)).collect();
            for (i, &a) in faces.iter().enumerate() {
                for (&b, m) in faces[i..].iter().zip(&normals[i..]) {
                    let sharp = if is_apex(a) && is_apex(b) {
                        true
                    } else {
                        a != b && normals[i].dot(*m) <= -self.opposed
                    };
                    if sharp {
                        self.sharp.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
        for (id, u) in uses.iter().enumerate() {
            let &[(a, reversed), (b, _)] = u.as_slice() else {
                continue;
            };
            let e = &solid.edges[id];
            let t = 0.5 * (e.t0 + e.t1);
            let p = e.eval(t);
            let (na, nb) = (normal(a, p), normal(b, p));
            let c = na.dot(nb);
            if a == b || !p.is_finite() || !c.is_finite() || c > -self.opposed {
                continue;
            }
            self.sharp.insert((a.min(b), a.max(b)));
            // The face lies to the left of its use of the edge.
            let along = e.curve.d1(t) * if reversed { -1.0 } else { 1.0 };
            let into_a = na.cross(along);
            self.sharp_edges.push(SharpEdge {
                edge: id,
                faces: [a, b],
                space: if into_a.dot(nb) < 0.0 {
                    Space::Wall
                } else {
                    Space::Gap
                },
                angle: 180.0 - c.clamp(-1.0, 1.0).acos().to_degrees(),
                at: p,
            });
        }
    }

    /// The thickness at `p` on a triangle of `face` with normal `flat`.
    pub fn measure(&self, face: FaceId, p: DVec3, flat: DVec3, space: Space) -> Option<Hit> {
        // A closest point of a free-form face is a search over all of it: only
        // where the triangles are not near enough.
        if is_free(&self.solid.faces[face].surface) {
            let hit = self.along(face, p, flat, space)?;
            if self.near_enough(hit.faces, hit.t) {
                return Some(hit);
            }
        }
        self.measure_exactly(face, p, flat, space)
    }

    /// Are the triangles of both faces near enough for a thickness of `t`?
    fn near_enough(&self, faces: [FaceId; 2], t: f64) -> bool {
        let off = 2.0 * (self.deviation[faces[0]] + self.deviation[faces[1]]);
        off <= NEAR_ENOUGH * t
    }

    /// `hit` measured on the exact faces.
    pub fn exactly(&self, hit: &Hit) -> Hit {
        let [face, other] = hit.faces;
        let free = [face, other].map(|f| is_free(&self.solid.faces[f].surface));
        if free == [false; 2] {
            return *hit;
        }
        let outwards = match hit.space {
            Space::Wall => -hit.dir,
            Space::Gap => hit.dir,
        };
        let mut exact = (self.measure_exactly(face, hit.p, outwards, hit.space))
            .filter(|h| h.faces == hit.faces)
            .unwrap_or(*hit);
        let slack = 2.0 * (self.deviation[face] + self.deviation[other]);
        if let Some(t) = self.exact_distance(exact.p, exact.dir, other, exact.t, slack) {
            exact.t = t;
        }
        exact
    }

    fn measure_exactly(&self, face: FaceId, p: DVec3, flat: DVec3, space: Space) -> Option<Hit> {
        let brep = &self.solid.faces[face];
        let (mut start, mut n) = (p, flat);
        if !matches!(brep.surface, Surface::Plane(_)) {
            let uv = brep.surface.project(p);
            let (q, m) = (brep.surface.eval(uv), brep.normal(uv));
            // Kept to the triangle at a pole or where the projection fails.
            if q.is_finite()
                && q.distance(p) <= 2.0 * self.deviation[face] + self.eps
                && m.dot(flat) > 0.7
            {
                (start, n) = (q, m);
            }
        }
        self.along(face, start, n, space)
    }

    /// The thickness from `start` on `face`, whose normal there is `n`.
    fn along(&self, face: FaceId, start: DVec3, n: DVec3, space: Space) -> Option<Hit> {
        // `sense * dir . normal` is positive where the ray leaves the space
        // it runs through.
        let (dir, sense) = match space {
            Space::Wall => (-n, 1.0),
            Space::Gap => (n, -1.0),
        };
        // The triangles of a very thin curved wall can lie behind the exact
        // start: look back by the deviation.
        let slack = |other: f64| 2.0 * (self.deviation[face] + other);
        let back = slack(self.largest_deviation) + self.eps;
        let ray = Ray {
            origin: start - dir * back,
            dir,
        };
        // Nearest crossing: (distance, cosine, triangle).
        let mut near: Option<(f64, f64, usize)> = None;
        self.tree.query(
            &ray,
            |_| self.eps,
            |i| {
                let tri = &self.tris[i];
                let Some((t, m)) = cross(start, dir, &tri.p) else {
                    return;
                };
                let c = sense * dir.dot(m);
                let s = slack(self.deviation[tri.face as usize]);
                let least = if c >= self.opposed && s > 0.0 {
                    -s
                } else {
                    s + self.eps
                };
                if c <= 1e-6 || t <= least {
                    return;
                }
                let better = near
                    .is_none_or(|(nt, nc, _)| t < nt - self.eps || (t <= nt + self.eps && c > nc));
                if better {
                    near = Some((t, c, i));
                }
            },
        );
        let (t0, c, i) = near?;
        if c < self.opposed {
            return None;
        }
        let other = self.tris[i].face as usize;
        let free = is_free(&self.solid.faces[other].surface);
        let t = if free && self.near_enough([face, other], t0) {
            t0
        } else {
            self.exact_distance(start, dir, other, t0, slack(self.deviation[other]))?
        };
        Some(Hit {
            space,
            t,
            p: start,
            dir,
            faces: [face, other],
            sharp: self.sharp.contains(&(face.min(other), face.max(other))),
        })
    }

    /// Where the ray meets the exact surface of `face`, by Newton's method
    /// from `t0`; `t0` itself when that leads elsewhere.
    fn exact_distance(
        &self,
        p: DVec3,
        dir: DVec3,
        face: FaceId,
        t0: f64,
        slack: f64,
    ) -> Option<f64> {
        let f = &self.solid.faces[face];
        let mut t = t0;
        if !matches!(f.surface, Surface::Plane(_)) {
            for _ in 0..12 {
                let q = p + dir * t;
                let uv = f.surface.project(q);
                let m = f.normal(uv);
                let step = (f.surface.eval(uv) - q).dot(m) / dir.dot(m);
                if !step.is_finite() {
                    t = t0;
                    break;
                }
                t += step;
                if step.abs() <= 1e-3 * self.eps {
                    break;
                }
            }
            if (t - t0).abs() > 0.5 * t0.abs() + 2.0 * slack {
                t = t0;
            }
        }
        (t > self.eps).then_some(t)
    }

    /// Is `p` on the bounded face, as far as its triangles tell?
    fn on_face(&self, face: FaceId, p: DVec3) -> bool {
        let tol = self.eps + 2.0 * self.deviation[face];
        let r = DVec3::splat(tol);
        self.tree.overlapping(p - r, p + r).into_iter().any(|i| {
            let t = &self.tris[i];
            t.face as usize == face && point_triangle_distance(p, t.p[0], t.p[1], t.p[2]) <= tol
        })
    }

    /// Follow the thickness down to its smallest value near `hit` (a search
    /// with shrinking steps on the exact surfaces, never leaving the two
    /// faces).
    pub fn descend(&self, hit: &Hit) -> Hit {
        let [a, b] = hit.faces;
        let (sa, sb) = (&self.solid.faces[a].surface, &self.solid.faces[b].surface);
        let mut best = *hit;
        let less = 1e-3 * self.eps;
        // The shortest way from `p` to the other face. On one surface facing
        // itself the nearest point is `p`: there the ray measures.
        let shortest = |p: DVec3, now: &Hit| -> Option<Hit> {
            let q = sb.eval(sb.project(p));
            let (d, t) = (q - p, q.distance(p));
            if t <= 0.5 * now.t {
                let n = self.solid.faces[a].normal(sa.project(p));
                return self
                    .measure(a, p, n, now.space)
                    .filter(|h| h.faces == now.faces && h.t < now.t - less && self.on_face(a, p));
            }
            (t.is_finite()
                && t < now.t - less
                && d.dot(now.dir) > 0.7 * t
                && self.on_face(a, p)
                && self.on_face(b, q))
            .then(|| Hit {
                t,
                p,
                dir: d / t,
                ..*now
            })
        };
        if let Some(h) = shortest(best.p, &best) {
            best = h;
        }
        let mut step = 0.5 * hit.t.min(0.1 * self.diagonal);
        let mut tries = 0;
        while step > self.eps && tries < 2000 {
            let (x, y) = best.dir.any_orthonormal_pair();
            let next = [x, -x, y, -y].into_iter().find_map(|d| {
                tries += 1;
                let p = best.p + d * step;
                shortest(sa.eval(sa.project(p)), &best)
            });
            match next {
                Some(h) => best = h,
                None => step *= 0.5,
            }
        }
        best
    }
}

/// Is a closest point of the surface a search and no formula?
fn is_free(surface: &Surface) -> bool {
    matches!(surface, Surface::Bspline(_))
}

/// About the largest distance of the triangles of each face from its surface.
fn deviations(solid: &Solid, tris: &[Tri]) -> Vec<f64> {
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); solid.faces.len()];
    for (i, t) in tris.iter().enumerate() {
        of[t.face as usize].push(i);
    }
    kangal_geom::parallel::map(of.len(), |f| {
        let surface = &solid.faces[f].surface;
        if matches!(surface, Surface::Plane(_)) {
            return 0.0;
        }
        let mut own = of[f].clone();
        let some = is_free(surface) && own.len() > LOOKED_AT;
        if some {
            let long = |i: &usize| longest(&tris[*i].p).1;
            own.sort_by(|a, b| long(b).total_cmp(&long(a)).then(a.cmp(b)));
            own.truncate(LOOKED_AT);
        }
        let mut most = 0.0f64;
        for i in own {
            // Leaves when the mesher is stopped (`crate::stop`).
            kangal_geom::interrupt::stopped();
            let p = &tris[i].p;
            let c = (p[0] + p[1] + p[2]) / 3.0;
            let d = surface.eval(surface.project(c)).distance(c);
            if d.is_finite() {
                most = most.max(d.min(0.5 * longest(p).1));
            }
        }
        most * if some { OTHERS } else { 1.0 }
    })
}

/// The longest side of a triangle: its first corner and its length.
pub(crate) fn longest(p: &[DVec3; 3]) -> (usize, f64) {
    let mut best = (0, -1.0);
    for i in 0..3 {
        let l = p[i].distance(p[(i + 1) % 3]);
        if l > best.1 {
            best = (i, l);
        }
    }
    best
}

/// Where the line `o + t d` crosses the triangle, and the unit normal of the
/// triangle. The triangle is taken a little larger, so that a line through
/// the common side of two triangles never slips between them.
pub(crate) fn cross(o: DVec3, d: DVec3, p: &[DVec3; 3]) -> Option<(f64, DVec3)> {
    const GROW: f64 = 1e-9;
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let n = e1.cross(e2);
    let nl = n.length();
    let den = d.dot(n);
    if nl <= 0.0 || den.abs() <= 1e-9 * nl {
        return None;
    }
    let s = p[0] - o;
    let t = s.dot(n) / den;
    let q = o + d * t - p[0];
    let n2 = nl * nl;
    let u = q.cross(e2).dot(n) / n2;
    let v = e1.cross(q).dot(n) / n2;
    (u >= -GROW && v >= -GROW && u + v <= 1.0 + GROW).then(|| (t, n / nl))
}
