// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signed distance from points to a solid's boundary, prepared once and
//! queried many times (docs/design/implicit-core.md §6).
//!
//! [`SolidDistance::new`] charts every face once (the same [`FaceChart`] the
//! booleans use) and puts a conservative box around every face and edge.
//! A query then:
//!
//! - finds the nearest boundary point: the critical points of the distance on
//!   each face's surface ([`surface_candidates`]) that lie inside the face,
//!   and the projections onto the edges; faces and edges whose box is
//!   farther than the best point so far are skipped;
//! - decides the side: when the nearest point lies inside a face (not on an
//!   edge), the segment to it runs along the face normal and the normal
//!   gives the side exactly; when it lies inside an edge, the point is on
//!   the outer (inner) side of every face at the edge, to first order,
//!   exactly when it is outside (inside); otherwise rays are cast from the
//!   point and the hits inside faces are counted, as the booleans'
//!   point-in-solid test does.
//!
//! The answer is exact on analytic faces; marched edges and free-form
//! faces are as exact as their projections.

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::check::{check_body, check_solid, Defect};
use crate::curve::{Curve, Line};
use crate::intersect::{curve_surface_in, Aabb, Contact};
use crate::measure::surface_candidates;
use crate::tol;
use glam::{DVec2, DVec3};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

mod crossing;
mod order;
#[cfg(test)]
mod tests_marched;

/// Why a solid could not be prepared for distance queries.
#[derive(Clone, Debug, PartialEq)]
pub enum SolidDistanceError {
    /// The solid does not pass [`check_solid`].
    InvalidInput(Vec<Defect>),
    /// The solid has no faces.
    Empty,
    /// A face could not be mapped to its parameter plane.
    Chart { face: FaceId },
}

impl std::fmt::Display for SolidDistanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SolidDistanceError::InvalidInput(d) => {
                write!(f, "the solid is not valid ({} defects)", d.len())
            }
            SolidDistanceError::Empty => write!(f, "the solid has no faces"),
            SolidDistanceError::Chart { face } => {
                write!(f, "face {face} cannot be mapped to its parameters")
            }
        }
    }
}

impl std::error::Error for SolidDistanceError {}

/// Where the nearest boundary point lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Inside a face.
    Face(FaceId),
    /// On an edge (or at one of its vertices).
    Edge(EdgeId),
}

/// The nearest boundary point of a query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    pub point: DVec3,
    pub distance: f64,
    pub feature: Feature,
}

struct FaceEntry {
    chart: FaceChart,
    bx: Aabb,
}

struct EdgeEntry {
    id: EdgeId,
    curve: Curve,
    range: [f64; 2],
    bx: Aabb,
}

/// A solid prepared for distance and inside / outside queries. The solid
/// itself is not kept: the entry holds copies of its faces and edges.
pub struct SolidDistance {
    /// Tells this one from every other of the run.
    id: u64,
    faces: Vec<FaceEntry>,
    edges: Vec<EdgeEntry>,
    /// The boxes of the faces, then of the edges.
    boxes: order::Boxes,
    /// The faces each edge bounds (one for a seam).
    edge_faces: Vec<Vec<usize>>,
    bbox: Aabb,
}

impl std::fmt::Debug for SolidDistance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SolidDistance")
            .field("faces", &self.faces.len())
            .field("edges", &self.edges.len())
            .field("bbox", &self.bbox)
            .finish()
    }
}

/// The box of `pts` grown by `margin`.
fn grown_box(pts: &[DVec3], margin: f64) -> Aabb {
    let (lo, hi) = pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let m = DVec3::splat(margin + 10.0 * tol::LINEAR);
    Aabb::new(lo - m, hi + m)
}

/// Largest distance between neighbours of a row-major `n × n` grid.
fn grid_gap(pts: &[DVec3], n: usize) -> f64 {
    let mut gap = 0.0f64;
    for i in 0..n {
        for j in 0..n {
            let p = pts[i * n + j];
            if i + 1 < n {
                gap = gap.max(p.distance(pts[(i + 1) * n + j]));
            }
            if j + 1 < n {
                gap = gap.max(p.distance(pts[i * n + j + 1]));
            }
        }
    }
    gap
}

/// Fixed, well spread ray directions (a deterministic sequence).
fn directions() -> Vec<DVec3> {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut out = Vec::new();
    while out.len() < 24 {
        let v = DVec3::new(next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0);
        let l = v.length();
        if l > 0.2 && l <= 1.0 {
            out.push(v / l);
        }
    }
    out
}

/// Parameter window of the line `origin + t dir` inside `bx`.
fn line_window(origin: DVec3, dir: DVec3, bx: &Aabb) -> Option<[f64; 2]> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        let (o, d) = (origin[k], dir[k]);
        if d.abs() < 1e-15 {
            if o < bx.min[k] || o > bx.max[k] {
                return None;
            }
        } else {
            let (a, b) = ((bx.min[k] - o) / d, (bx.max[k] - o) / d);
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        }
    }
    (lo < hi).then_some([lo, hi])
}

impl SolidDistance {
    /// Prepares `solid` (checked with [`check_solid`]).
    pub fn new(solid: &Solid) -> Result<SolidDistance, SolidDistanceError> {
        check_solid(solid).map_err(SolidDistanceError::InvalidInput)?;
        Self::prepared(solid)
    }

    /// The same of a solid or a sheet: nothing lies inside a sheet, only
    /// distances may be asked for.
    pub fn of_body(body: &Solid) -> Result<SolidDistance, SolidDistanceError> {
        check_body(body).map_err(SolidDistanceError::InvalidInput)?;
        Self::prepared(body)
    }

    fn prepared(solid: &Solid) -> Result<SolidDistance, SolidDistanceError> {
        if solid.faces.is_empty() {
            return Err(SolidDistanceError::Empty);
        }
        const N: usize = 17;
        let mut edges = Vec::with_capacity(solid.edges.len());
        let mut edge_pts: Vec<Vec<DVec3>> = Vec::with_capacity(solid.edges.len());
        for (id, e) in solid.edges.iter().enumerate() {
            let pts: Vec<DVec3> = (0..N)
                .map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / (N - 1) as f64))
                .collect();
            let gap = pts
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .fold(0.0, f64::max);
            edges.push(EdgeEntry {
                id,
                curve: e.curve.clone(),
                range: [e.t0, e.t1],
                bx: grown_box(&pts, gap),
            });
            edge_pts.push(pts);
        }
        let mut faces = Vec::with_capacity(solid.faces.len());
        let mut edge_faces = vec![Vec::new(); solid.edges.len()];
        for (id, face) in solid.faces.iter().enumerate() {
            let mut fe: Vec<usize> = face.loops.iter().flatten().map(|ce| ce.edge).collect();
            fe.sort_unstable();
            fe.dedup();
            for &e in &fe {
                if let Some(f) = edge_faces.get_mut(e) {
                    f.push(id);
                }
            }
            let chart = FaceChart::new(&solid.vertices, &solid.edges, face)
                .map_err(|_| SolidDistanceError::Chart { face: id })?;
            // The surface over the face's whole parameter rectangle, plus the
            // edges: a superset of the face. The grid's largest spacing bounds
            // the bulge between samples of a smooth surface.
            let (lo, hi) = (chart.lo, chart.hi);
            let mut pts = Vec::with_capacity(N * N);
            for i in 0..N {
                for j in 0..N {
                    let uv = DVec2::new(
                        lo.x + (hi.x - lo.x) * i as f64 / (N - 1) as f64,
                        lo.y + (hi.y - lo.y) * j as f64 / (N - 1) as f64,
                    );
                    pts.push(face.surface.eval(uv));
                }
            }
            let gap = grid_gap(&pts, N);
            for ce in face.loops.iter().flatten() {
                pts.extend_from_slice(&edge_pts[ce.edge]);
            }
            if pts.iter().any(|p| !p.is_finite()) {
                return Err(SolidDistanceError::Chart { face: id });
            }
            faces.push(FaceEntry {
                chart,
                bx: grown_box(&pts, gap),
            });
        }
        let bbox = faces
            .iter()
            .map(|f| f.bx)
            .reduce(|a, b| Aabb::new(a.min.min(b.min), a.max.max(b.max)))
            .expect("at least one face");
        static IDS: AtomicU64 = AtomicU64::new(0);
        Ok(SolidDistance {
            id: IDS.fetch_add(1, Ordering::Relaxed),
            boxes: order::Boxes::new(faces.iter().map(|f| f.bx).chain(edges.iter().map(|e| e.bx))),
            faces,
            edges,
            edge_faces,
            bbox,
        })
    }

    /// A box holding the whole solid (conservative, a little larger).
    pub fn bounds(&self) -> (DVec3, DVec3) {
        (self.bbox.min, self.bbox.max)
    }

    /// The nearest point of the boundary. The last one of each thread is
    /// remembered: the leaves of one expression ask at the same point.
    pub fn nearest(&self, p: DVec3) -> Nearest {
        thread_local! {
            static LAST: Cell<Option<(u64, DVec3, Nearest)>> = const { Cell::new(None) };
        }
        if let Some((id, q, n)) = LAST.get() {
            if id == self.id && q == p {
                return n;
            }
        }
        let n = self
            .nearest_in(p, self.boxes.by_distance(p), f64::INFINITY)
            .expect("a prepared solid has faces");
        LAST.set(Some((self.id, p, n)));
        n
    }

    /// Whether the face the nearest point `n` lies on, or one its edge
    /// bounds, is marked in `faces`.
    pub fn on_marked(&self, n: &Nearest, faces: &[bool]) -> bool {
        let marked = |f: usize| faces.get(f).copied().unwrap_or(false);
        match n.feature {
            Feature::Face(f) => marked(f),
            Feature::Edge(e) => self.edge_faces[e].iter().any(|&f| marked(f)),
        }
    }

    /// The faces edge `e` bounds.
    pub(crate) fn edge_faces(&self, e: EdgeId) -> &[FaceId] {
        self.edge_faces.get(e).map_or(&[], Vec::as_slice)
    }

    /// The number of faces.
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// The nearest point of the faces whose index `faces` marks (their
    /// insides and bounding edges); `None` when it marks none.
    pub fn nearest_on_faces(&self, p: DVec3, faces: &[bool]) -> Option<Nearest> {
        self.nearest_on_faces_within(p, faces, f64::INFINITY)
    }

    /// [`Self::nearest_on_faces`] when it is at most `reach` away, else
    /// `None`: what is farther is not looked at.
    pub fn nearest_on_faces_within(&self, p: DVec3, faces: &[bool], reach: f64) -> Option<Nearest> {
        let nf = self.faces.len();
        let marked = |f: usize| faces.get(f).copied().unwrap_or(false);
        if !(0..nf).any(marked) {
            return None;
        }
        let order = self.boxes.by_distance(p).filter(|&(_, i)| {
            if i < nf {
                marked(i)
            } else {
                self.edge_faces[i - nf].iter().any(|&f| marked(f))
            }
        });
        self.nearest_in(p, order, reach)
    }

    /// The nearest point among the faces and edges of `order` (faces by
    /// index, edges by `faces + index`, each with the distance to its
    /// box), visited by increasing box distance and stopping at the first
    /// box farther than the best point. A face's candidate points are
    /// cheap; whether one lies inside the face is not, so candidates wait
    /// and are tested nearest first, only once no box left can hold a
    /// nearer point: one inside test per query in the usual case. On a tie
    /// an edge wins (its side is decided without guessing). `None` when
    /// nothing in `order` is within `reach`.
    fn nearest_in(
        &self,
        p: DVec3,
        order: impl Iterator<Item = (f64, usize)>,
        reach: f64,
    ) -> Option<Nearest> {
        let nf = self.faces.len();
        let mut best = Nearest {
            point: p,
            distance: reach,
            feature: Feature::Face(0),
        };
        // Face candidates not yet tested: (distance, face, point).
        let mut waiting: Vec<(f64, usize, DVec3)> = Vec::new();
        let mut found = false;
        for (lower, i) in order {
            found |= self.settle(&mut waiting, &mut best, lower);
            if lower > best.distance {
                break;
            }
            if i < nf {
                for q in surface_candidates(&self.faces[i].chart.surface, p) {
                    let d = q.distance(p);
                    if d < best.distance {
                        waiting.push((d, i, q));
                    }
                }
            } else {
                let e = &self.edges[i - nf];
                let q = e.curve.eval(e.curve.project_in(p, e.range[0], e.range[1]));
                let d = q.distance(p);
                if d <= best.distance {
                    found = true;
                    best = Nearest {
                        point: q,
                        distance: d,
                        feature: Feature::Edge(e.id),
                    };
                }
            }
        }
        found |= self.settle(&mut waiting, &mut best, f64::INFINITY);
        found.then_some(best)
    }

    /// Tests the waiting face candidates nearer than `limit` (nothing
    /// still to visit is nearer), nearest first: the first inside its face
    /// and nearer than `best` becomes it, and the rest are farther. Whether
    /// one did.
    fn settle(
        &self,
        waiting: &mut Vec<(f64, usize, DVec3)>,
        best: &mut Nearest,
        limit: f64,
    ) -> bool {
        let mut found = false;
        while let Some(k) = waiting
            .iter()
            .enumerate()
            .filter(|(_, c)| c.0 < limit)
            .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.0.cmp(&b.0)))
            .map(|(k, _)| k)
        {
            let (d, f, q) = waiting.remove(k);
            if d >= best.distance {
                waiting.retain(|c| c.0 < best.distance);
                continue;
            }
            if self.faces[f].chart.contains(q) == Where::In {
                *best = Nearest {
                    point: q,
                    distance: d,
                    feature: Feature::Face(f),
                };
                waiting.retain(|c| c.0 < d);
                found = true;
            }
        }
        found
    }

    /// Unsigned distance from `p` to the boundary.
    pub fn distance(&self, p: DVec3) -> f64 {
        self.nearest(p).distance
    }

    /// Whether `p` is inside the solid, by ray casting. `None` when no ray
    /// gave a trustworthy answer (the point lies on the boundary, or every
    /// ray grazed a face).
    pub fn contains(&self, p: DVec3) -> Option<bool> {
        if !self.bbox.contains(p, 10.0 * tol::LINEAR) {
            return Some(false);
        }
        let reach = p.distance(self.bbox.center()) + self.bbox.diagonal() + 1.0;
        'dirs: for d in directions() {
            let line = Curve::Line(Line { origin: p, dir: d });
            let mut count = 0usize;
            for f in &self.faces {
                let Some(w) = line_window(p, d, &f.bx) else {
                    continue;
                };
                if w[1] < 0.0 || w[0] > reach {
                    continue;
                }
                let Ok(r) = curve_surface_in(&line, 0.0, reach, &f.chart.surface) else {
                    continue 'dirs;
                };
                if r.on_surface.is_some() {
                    continue 'dirs;
                }
                for h in r.hits {
                    let at = f.chart.contains(h.point);
                    if at == Where::Out {
                        continue;
                    }
                    if h.t <= 10.0 * tol::LINEAR
                        || h.contact != Contact::Transversal
                        || at != Where::In
                    {
                        continue 'dirs;
                    }
                    count += 1;
                }
            }
            return Some(count % 2 == 1);
        }
        None
    }

    /// Signed distance: negative inside the solid, positive outside, zero
    /// on the boundary (within [`tol::LINEAR`]).
    pub fn signed_distance(&self, p: DVec3) -> f64 {
        self.signed_with_gradient(p).0
    }

    /// Signed distance and its gradient (the unit vector from the nearest
    /// point, away from the material). On the boundary the gradient is the
    /// outward normal of the face, or zero on an edge.
    pub fn signed_with_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let n = self.nearest(p);
        if n.distance <= tol::LINEAR {
            let g = match n.feature {
                Feature::Face(f) => self.outward(f, n.point),
                Feature::Edge(_) => DVec3::ZERO,
            };
            return (0.0, g);
        }
        let inside = match n.feature {
            Feature::Face(f) => self.side_of_face(f, p, n.point),
            Feature::Edge(e) => self
                .side_of_edge(e, p, n.point, n.distance)
                .or_else(|| self.contains(p))
                .unwrap_or_else(|| self.side_near(p, n.point)),
        };
        let dir = (p - n.point) / n.distance;
        if inside {
            (-n.distance, -dir)
        } else {
            (n.distance, dir)
        }
    }

    /// The outward unit normal of face `f` at its point `q`.
    fn outward(&self, f: usize, q: DVec3) -> DVec3 {
        let c = &self.faces[f].chart;
        let n = c.surface.normal(c.surface.project(q));
        if c.reversed {
            -n
        } else {
            n
        }
    }

    /// Whether `p`, whose nearest boundary point is `q` inside edge `e`
    /// (not at its ends), is inside: the ball round `p` through `q` holds
    /// no boundary, so it is on one side; near `q` it lies along `p - q`,
    /// which is, to first order, outside when it leaves every face at the
    /// edge to their outer side and inside when it enters every one.
    /// `None` when it does not (a direction between the faces' planes) or
    /// `q` is at a vertex, where other faces meet.
    fn side_of_edge(&self, e: usize, p: DVec3, q: DVec3, distance: f64) -> Option<bool> {
        let edge = self.edges.get(e)?;
        let faces = self.edge_faces.get(e)?;
        if faces.is_empty() || faces.len() > 2 {
            return None;
        }
        let near = 1e-9 * (1.0 + q.abs().max_element());
        for t in edge.range {
            if edge.curve.eval(t).distance(q) <= near {
                return None;
            }
        }
        let dir = (p - q) / distance;
        let mut side = None;
        for &f in faces {
            let s = dir.dot(self.outward(f, q));
            let inside = if s > 1e-6 {
                false
            } else if s < -1e-6 {
                true
            } else {
                return None;
            };
            if side.is_some_and(|x| x != inside) {
                return None;
            }
            side = Some(inside);
        }
        side
    }

    /// Whether `p` is on the material side of face `f` at its point `q`.
    fn side_of_face(&self, f: usize, p: DVec3, q: DVec3) -> bool {
        (p - q).dot(self.outward(f, q)) < 0.0
    }

    /// Whether `q` is a point of face `i` itself (inside or on its
    /// boundary), not only of its untrimmed surface: a face whose surface
    /// merely passes through `q` outside the face's trim (a coplanar face
    /// across a gap, the far side of a cylinder) says nothing about the side.
    fn face_holds(&self, i: usize, q: DVec3) -> bool {
        let f = &self.faces[i];
        f.bx.contains(q, 10.0 * tol::LINEAR)
            && f.chart.surface.closest(q).1.distance(q) <= 10.0 * tol::LINEAR
            && f.chart.contains(q) != Where::Out
    }

    /// Fallback when no ray decided (the point is on the boundary to
    /// rounding, or every ray grazed): the side of the face through the
    /// nearest point `q` that faces `p` most squarely.
    fn side_near(&self, p: DVec3, q: DVec3) -> bool {
        let dir = (p - q).normalize_or_zero();
        let mut best: Option<(f64, usize)> = None;
        for i in 0..self.faces.len() {
            if !self.face_holds(i, q) {
                continue;
            }
            let score = dir.dot(self.outward(i, q)).abs();
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, i));
            }
        }
        best.is_some_and(|(_, f)| self.side_of_face(f, p, q))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::subtract;
    use crate::geom::Frame;
    use crate::primitive::{make_box, make_cylinder, make_sphere};

    fn at(x: f64, y: f64, z: f64) -> Frame {
        Frame {
            origin: DVec3::new(x, y, z),
            ..Frame::WORLD
        }
    }

    /// Exact signed distance of the axis-aligned box `[lo, hi]`.
    fn box_sdf(lo: DVec3, hi: DVec3, p: DVec3) -> f64 {
        let c = (lo + hi) * 0.5;
        let h = (hi - lo) * 0.5;
        let q = (p - c).abs() - h;
        q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
    }

    #[test]
    fn box_distance_matches_the_analytic_one() {
        let s = make_box(&at(0.0, 0.0, 0.0), 30.0, 20.0, 10.0).unwrap();
        let sd = SolidDistance::new(&s).unwrap();
        let (lo, hi) = (DVec3::ZERO, DVec3::new(30.0, 20.0, 10.0));
        let mut state = 7u64;
        let mut r = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..300 {
            let p = DVec3::new(r() * 50.0 - 10.0, r() * 40.0 - 10.0, r() * 30.0 - 10.0);
            let want = box_sdf(lo, hi, p);
            let got = sd.signed_distance(p);
            assert!((got - want).abs() < 1e-9, "{p}: {got} vs {want}");
        }
    }

    #[test]
    fn sphere_and_a_drilled_block() {
        let s = make_sphere(&at(1.0, 2.0, 3.0), 5.0).unwrap();
        let sd = SolidDistance::new(&s).unwrap();
        for p in [
            DVec3::new(1.0, 2.0, 3.5),
            DVec3::new(9.0, 2.0, 3.0),
            DVec3::new(1.0, -1.0, 6.0),
        ] {
            let want = p.distance(DVec3::new(1.0, 2.0, 3.0)) - 5.0;
            assert!((sd.signed_distance(p) - want).abs() < 1e-7, "{p}");
        }
        // A 40 × 30 × 10 block with a hole of radius 4 through it.
        let block = make_box(&at(0.0, 0.0, 0.0), 40.0, 30.0, 10.0).unwrap();
        let hole = make_cylinder(&at(20.0, 15.0, -1.0), 4.0, 12.0).unwrap();
        let drilled = subtract(&block, &hole).unwrap();
        let sd = SolidDistance::new(drilled.solid().unwrap()).unwrap();
        // In the hole: outside, 4 - 1 = 3 from the wall.
        let p = DVec3::new(21.0, 15.0, 5.0);
        assert!((sd.signed_distance(p) - 3.0).abs() < 1e-7);
        // In the material between the hole and the side wall.
        let p = DVec3::new(30.0, 15.0, 5.0);
        assert!((sd.signed_distance(p) + 5.0).abs() < 1e-7);
        assert_eq!(sd.contains(p), Some(true));
        // Near the hole's rim, above the top: nearest point on the edge.
        let p = DVec3::new(20.0 + 4.0 + 1.0, 15.0, 11.0);
        let n = sd.nearest(DVec3::new(20.0 + 3.0, 15.0, 11.0));
        assert!(matches!(n.feature, Feature::Edge(_)));
        assert!((sd.signed_distance(p) - 1.0).abs() < 1e-7);
    }

    /// The side read off the faces at an edge agrees with ray casting, at
    /// the block's straight edges and the hole's circular rims, wherever
    /// it decides.
    #[test]
    fn the_side_at_an_edge_agrees_with_rays() {
        let block = make_box(&at(0.0, 0.0, 0.0), 40.0, 30.0, 10.0).unwrap();
        let hole = make_cylinder(&at(20.0, 15.0, -1.0), 4.0, 12.0).unwrap();
        let drilled = subtract(&block, &hole).unwrap();
        let sd = SolidDistance::new(drilled.solid().unwrap()).unwrap();
        let mut state = 11u64;
        let mut r = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut decided = 0;
        for _ in 0..3000 {
            let p = DVec3::new(r() * 50.0 - 5.0, r() * 40.0 - 5.0, r() * 20.0 - 5.0);
            let n = sd.nearest(p);
            let Feature::Edge(e) = n.feature else {
                continue;
            };
            if n.distance <= tol::LINEAR {
                continue;
            }
            if let Some(inside) = sd.side_of_edge(e, p, n.point, n.distance) {
                decided += 1;
                assert_eq!(Some(inside), sd.contains(p), "{p}");
            }
        }
        assert!(decided > 100, "{decided} decided at edges");
    }

    #[test]
    fn broken_solids_are_refused() {
        let mut s = make_box(&at(0.0, 0.0, 0.0), 1.0, 1.0, 1.0).unwrap();
        s.faces.pop();
        assert!(matches!(
            SolidDistance::new(&s),
            Err(SolidDistanceError::InvalidInput(_))
        ));
    }

    /// The fallback side test takes no face for its untrimmed surface alone.
    /// Here a slab with a square hole hangs over a post standing in the hole:
    /// the slab's bottom face (outward -z) lies in the plane of the post's top
    /// (outward +z), and its parameter rectangle covers the hole, so it ties
    /// with the post's top and could put a point above the post inside the
    /// material.
    #[test]
    fn side_fallback_ignores_untrimmed_extensions() {
        let slab = make_box(&at(0.0, 0.0, 10.0), 30.0, 30.0, 10.0).unwrap();
        let hole = make_box(&at(10.0, 10.0, 9.0), 10.0, 10.0, 12.0).unwrap();
        let slab = subtract(&slab, &hole).unwrap();
        let post = make_box(&at(13.0, 13.0, 0.0), 4.0, 4.0, 10.0).unwrap();
        let both = crate::boolean::unite(slab.solid().unwrap(), &post).unwrap();
        let sd = SolidDistance::new(both.solid().unwrap()).unwrap();
        // The middle of the post's top edge at y = 13, and a point above and
        // in front of it (in the hole, outside the material).
        let q = DVec3::new(15.0, 13.0, 10.0);
        let p = DVec3::new(15.0, 12.5, 12.0);
        let n = sd.nearest(p);
        assert!(matches!(n.feature, Feature::Edge(_)), "{n:?}");
        assert!(n.point.distance(q) < 1e-9, "{n:?}");
        // The slab's bottom face: plane z = 10 with outward -z.
        let bottom = (0..sd.faces.len())
            .find(|&i| {
                let c = &sd.faces[i].chart;
                (c.surface.distance(DVec3::new(5.0, 5.0, 10.0))) < 1e-9
                    && sd.outward(i, DVec3::new(5.0, 5.0, 10.0)).z < -0.9
            })
            .expect("the slab's bottom face");
        assert!(sd.faces[bottom].bx.contains(q, 10.0 * tol::LINEAR));
        assert!(!sd.face_holds(bottom, q));
        assert!(!sd.side_near(p, q));
        assert!(sd.signed_distance(p) > 0.0);
    }
}
