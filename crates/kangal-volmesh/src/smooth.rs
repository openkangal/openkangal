// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving one vertex so that the worst tet around it gets a better shape. An
//! inside vertex moves freely, a vertex on a face stays on the exact
//! surface, one on an edge on the exact curve between its neighbours, one
//! on a corner not at all.
//!
//! Candidates are tried against the worst tet first and dropped at the first
//! tet that is no better than the best place so far, so most cost one shape
//! evaluation instead of the whole star.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::delaunay::face_key;
use crate::feet::Feet;
use crate::improve::better;
use crate::mesher::{Mesher, On};
use crate::on_surface::OnSurface;
use crate::shape::shape;
use crate::skin::ekey;
use glam::DVec3;
use kangal_field::TET_FACES;

/// The surroundings of a vertex, with the points copied.
struct Star {
    /// Inside tets and the vertex's corner in them, worst first.
    tets: Vec<([DVec3; 4], usize)>,
    /// Skin triangles, the vertex first, and their unit normals.
    skin: Vec<([DVec3; 2], DVec3)>,
    /// Mean of the neighbours, each as often as it occurs.
    centre: DVec3,
    /// Mean distance to them.
    reach: f64,
    /// Worst shape now.
    worst: f64,
}

impl Star {
    /// The worst shape with the vertex at `at` when it is better than
    /// `floor` and no skin triangle turns over.
    fn worst_above(&self, at: DVec3, floor: f64) -> Option<f64> {
        let mut q = f64::INFINITY;
        for (p, k) in &self.tets {
            let mut p = *p;
            p[*k] = at;
            q = q.min(shape(p));
            if !better(q, floor) {
                return None;
            }
        }
        for ([b, c], n) in &self.skin {
            let m = (*b - at).cross(*c - at);
            if m.dot(*n) < 0.7 * m.length() {
                return None;
            }
        }
        Some(q)
    }
}

/// Where a vertex that moves is.
enum Place<'a> {
    Free(DVec3),
    /// And how far beside it, where a detail was drawn together.
    Surface(OnSurface<'a>, DVec3),
}

impl Place<'_> {
    fn point(&self) -> DVec3 {
        match self {
            Place::Free(p) => *p,
            Place::Surface(s, off) => s.point() + *off,
        }
    }

    /// The place at `q`, on the surface if it is on one; `None` when that is
    /// far from `q` against the neighbours' distance `reach`.
    fn near(&self, q: DVec3, reach: f64) -> Option<Self> {
        match self {
            Place::Free(_) => Some(Place::Free(q)),
            Place::Surface(s, off) => {
                let on = s.near(q - *off, 0.5 * reach);
                on.map(|s| Place::Surface(s, *off))
            }
        }
    }

    /// The directions a search tries, each also backwards; none where the
    /// surface has no tangent plane.
    fn directions(&self) -> Vec<DVec3> {
        let half: Vec<DVec3> = match self {
            Place::Surface(s, _) => s.plane().map_or_else(Vec::new, |(x, y)| {
                let d = std::f64::consts::FRAC_1_SQRT_2;
                vec![x, y, (x + y) * d, (x - y) * d]
            }),
            Place::Free(_) => {
                let mut d = vec![DVec3::X, DVec3::Y, DVec3::Z];
                for (y, z) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    d.push(DVec3::new(1.0, y, z).normalize());
                }
                d
            }
        };
        half.iter().flat_map(|&d| [d, -d]).collect()
    }
}

/// A vertex on a B-rep edge: its two segments (with the end the vertex is)
/// and the parameters of the neighbours and of itself.
struct OnCurve {
    edge: u32,
    segs: [(u32, usize); 2],
    ends: [f64; 2],
    t: f64,
}

impl Mesher<'_> {
    fn star_of(&self, v: u32) -> Option<(Star, Vec<u32>)> {
        let ids: Vec<u32> = self
            .dt
            .star(v)
            .into_iter()
            .filter(|&t| self.dt.tets[t as usize].inside)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let at = self.pt(v);
        let mut tets = Vec::with_capacity(ids.len());
        let mut skin = Vec::new();
        let (mut centre, mut reach, mut n) = (DVec3::ZERO, 0.0, 0.0);
        let boundary = self.on[v as usize] != On::Interior;
        for &t in &ids {
            let tet = self.dt.tets[t as usize];
            let p = tet.v.map(|x| self.pt(x));
            let k = tet.v.iter().position(|&x| x == v)?;
            for i in (0..4).filter(|&i| i != k) {
                centre += p[i];
                reach += p[i].distance(at);
                n += 1.0;
            }
            tets.push((shape(p), p, k));
            if !boundary {
                continue;
            }
            for (j, f) in TET_FACES.iter().enumerate().filter(|&(j, _)| j != k) {
                if self.sub_key.contains_key(&face_key(self.dt.face(t, j))) {
                    let i = f.iter().position(|&c| c == k)?;
                    let (b, c) = (p[f[(i + 1) % 3]], p[f[(i + 2) % 3]]);
                    skin.push(([b, c], (b - at).cross(c - at).normalize_or_zero()));
                }
            }
        }
        // Stable: the star's order is a function of the mesh.
        tets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let star = Star {
            worst: tets[0].0,
            tets: tets.into_iter().map(|(_, p, k)| (p, k)).collect(),
            skin,
            centre: centre / n,
            reach: reach / n,
        };
        Some((star, ids))
    }

    /// The place of vertex `v`, which can move when it is inside or on a
    /// face.
    fn place_of(&self, v: u32) -> Option<Place<'_>> {
        let at = self.pt(v);
        match self.on[v as usize] {
            // Its twin would have to move as well.
            on if self.is_twinned(on) => None,
            On::Interior => Some(Place::Free(at)),
            On::Face(f) => {
                let surface = &self.solid.faces[f as usize].surface;
                let [off, _] = self.off_face(f, [v, v]);
                let on = at - off;
                let uv = self.feet.of(f, surface, on);
                Some(Place::Surface(OnSurface::at(surface, uv, on), off))
            }
            _ => None,
        }
    }

    /// Where a vertex went is known; the next step from there need not search.
    fn keep_foot(&self, on: On, place: &Place) {
        if let (On::Face(f), Place::Surface(s, _)) = (on, place) {
            // It would only take the room of those that have to be searched.
            if Feet::is_formula(&self.solid.faces[f as usize].surface) {
                return;
            }
            self.feet.keep(f, s.point(), s.uv());
        }
    }

    /// Does every tet around `v` keep a worst shape of `keep`, or nearly the
    /// one it has when that is lower, with `v` at `to`?
    pub(crate) fn moves_well(&self, v: u32, to: DVec3, keep: f64) -> bool {
        self.star_of(v).is_some_and(|(star, _)| {
            let floor = keep.min(0.9 * star.worst);
            star.worst_above(to, floor).is_some()
        })
    }

    /// Try the centre of the neighbours and the point halfway to it.
    pub(crate) fn smooth_cheap(&mut self, v: u32) -> bool {
        let on = self.on[v as usize];
        if !matches!(on, On::Interior | On::Face(_)) {
            return false;
        }
        let Some((star, _)) = self.star_of(v) else {
            return false;
        };
        let Some(place) = self.place_of(v) else {
            return false;
        };
        let at = self.pt(v);
        let mut best = (star.worst, None);
        for q in [star.centre, (at + star.centre) * 0.5] {
            if let Some(p) = place.near(q, star.reach) {
                if let Some(q) = star.worst_above(p.point(), best.0) {
                    best = (q, Some(p));
                }
            }
        }
        let Some(to) = best.1 else {
            return false;
        };
        self.keep_foot(on, &to);
        let to = to.point();
        self.dt.pts[v as usize] = to;
        to != at
    }

    /// Pattern search for the place with the best worst shape, from the
    /// present one. A star already above `good` is left alone.
    pub(crate) fn smooth_search(&mut self, v: u32, good: f64) -> bool {
        let on = self.on[v as usize];
        if matches!(on, On::Vertex(_) | On::Super) {
            return false;
        }
        let Some((star, ids)) = self.star_of(v) else {
            return false;
        };
        if star.worst >= good {
            return false;
        }
        if let On::Edge(e) = on {
            return self.search_curve(v, e, &star, &ids);
        }
        let at = self.pt(v);
        let Some(place) = self.place_of(v) else {
            return false;
        };
        let dirs = place.directions();
        let mut best = (star.worst, place);
        let mut moved = false;
        let mut step = 0.12 * star.reach;
        let mut last = 0;
        // The step halves whenever a round finds nothing.
        for _ in 0..40 {
            let mut found = false;
            for i in 0..dirs.len() {
                let k = (last + i) % dirs.len();
                let to = best.1.point() + dirs[k] * step;
                let Some(p) = best.1.near(to, star.reach) else {
                    continue;
                };
                if let Some(q) = star.worst_above(p.point(), best.0) {
                    best = (q, p);
                    moved = true;
                    last = k;
                    found = true;
                    break;
                }
            }
            if !found {
                step *= 0.5;
                if step < 2e-3 * star.reach {
                    break;
                }
            }
        }
        if moved {
            self.keep_foot(on, &best.1);
        }
        let to = if moved { best.1.point() } else { at };
        self.dt.pts[v as usize] = to;
        to != at
    }

    /// The two segments of a vertex of B-rep edge `edge`.
    fn on_curve(&self, v: u32, edge: u32, star: &[u32]) -> Option<OnCurve> {
        let mut found: Vec<(u32, usize)> = Vec::new();
        for &t in star {
            for x in self.dt.tets[t as usize].v {
                if let Some(&s) = self.seg_key.get(&ekey(v, x)) {
                    let end = usize::from(self.segs[s as usize].v[1] == v);
                    if !found.contains(&(s, end)) {
                        found.push((s, end));
                    }
                }
            }
        }
        let [a, b] = found[..] else {
            return None;
        };
        let (sa, sb) = (&self.segs[a.0 as usize], &self.segs[b.0 as usize]);
        // One edge, one parameter for the vertex, neighbours either side.
        let (t, ta, tb) = (sa.t[a.1], sa.t[1 - a.1], sb.t[1 - b.1]);
        let between = (ta < t && t < tb) || (tb < t && t < ta);
        (sa.edge == edge && sb.edge == edge && sb.t[b.1] == t && between).then_some(OnCurve {
            edge,
            segs: [a, b],
            ends: [ta, tb],
            t,
        })
    }

    /// The search of [`Mesher::smooth_search`] along the curve, within the
    /// middle of the way between the neighbours. The pieces of a given
    /// division stay as they are; others do not outgrow their size.
    fn search_curve(&mut self, v: u32, edge: u32, star: &Star, ids: &[u32]) -> bool {
        let Some(c) = self.on_curve(v, edge, ids) else {
            return false;
        };
        let pieces = c.segs.map(|(s, _)| self.segs[s as usize]);
        if pieces.iter().any(|s| s.fixed) || self.is_twinned(On::Edge(edge)) {
            return false;
        }
        let here = self.pt(v);
        let others = [0, 1].map(|i| self.pt(pieces[i].v[1 - c.segs[i].1]));
        let grown = |p: DVec3| {
            others.iter().any(|&o| {
                let l = p.distance(o);
                l > o.distance(here) && l > 1.3 * self.size.at((p + o) * 0.5)
            })
        };
        let curve = &self.solid.edges[c.edge as usize];
        let off = match self.drawn {
            true => here - curve.eval(c.t),
            false => DVec3::ZERO,
        };
        let (lo, hi) = (c.ends[0].min(c.ends[1]), c.ends[0].max(c.ends[1]));
        let margin = 0.2 * (hi - lo);
        let mut best = (star.worst, c.t, self.pt(v));
        let mut step = 0.1 * (hi - lo);
        for _ in 0..24 {
            let mut found = false;
            for t in [best.1 + step, best.1 - step] {
                if t < lo + margin || t > hi - margin {
                    continue;
                }
                let p = curve.eval(t) + off;
                if !p.is_finite() || grown(p) {
                    continue;
                }
                if let Some(q) = star.worst_above(p, best.0) {
                    best = (q, t, p);
                    found = true;
                    break;
                }
            }
            if !found {
                step *= 0.5;
                if step < 2e-3 * (hi - lo) {
                    break;
                }
            }
        }
        if best.1 == c.t {
            return false;
        }
        for (s, end) in c.segs {
            self.segs[s as usize].t[end] = best.1;
        }
        self.dt.pts[v as usize] = best.2;
        true
    }
}
