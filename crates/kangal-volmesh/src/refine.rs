// SPDX-License-Identifier: AGPL-3.0-or-later
//! Delaunay refinement of the inside tets. Design:
//! `docs/design/simulation-core.md`, `docs/design/mesher-robustness.md`.
//!
//! **Refinement.** Inside tets with a radius-edge ratio above the bound, a
//! circumradius above the local size, or a dihedral angle below the sliver
//! angle get their circumcentre inserted (Shewchuk 1998). A circumcentre is
//! refused when it lies in the diametral sphere of a segment or subface of
//! its cavity, or when its cavity reaches outside: those boundary pieces are
//! split instead (not for slivers), and the tet is tried again later.
//!
//! **Bounds.** A tet whose shortest edge lies across an acute angle of the
//! part is not split for its shape ([`crate::sharp`]). When far more vertices
//! were made than the sizes ask for, shape is given up as a reason to split
//! altogether and boundary pieces are only split down to the wanted size, so
//! the rest of the work is bounded by the volume; the statistics say so.

use crate::cavity::Cavity;
use crate::delaunay::{face_key, NONE};
use crate::failure::FailedIn;
use crate::mesher::{Mesher, On};
use crate::predicates::{circumcenter, tri_circle, volume6};
use crate::shape::{level, shape};
use crate::sharp::Sharp;
use crate::skin::ekey;
use crate::HashMap;
use crate::MeshError;
use glam::DVec3;
use std::collections::VecDeque;

impl Mesher<'_> {
    /// Delaunay refinement of the inside tets.
    pub(crate) fn refine(&mut self) -> Result<(), MeshError> {
        let b = self.opts.radius_edge;
        let sliver = level(self.opts.sliver_angle);
        let sharp = Sharp::new(self.solid);
        let enough = self.enough_vertices();
        let mut for_shape = true;
        let mut work: VecDeque<(u32, [u32; 4])> = VecDeque::new();
        for (t, tet) in self.dt.tets.iter().enumerate() {
            if tet.alive && tet.inside {
                work.push_back((t as u32, tet.v));
            }
        }
        let mut sliver_tries: HashMap<[u32; 4], u8> = HashMap::default();
        let mut steps = 0usize;
        while let Some((t, verts)) = work.pop_front() {
            steps += 1;
            if steps % 1024 == 0 {
                self.opts.check_stop()?;
            }
            let tet = self.dt.tets[t as usize];
            if !tet.alive || tet.v != verts || !tet.inside {
                continue;
            }
            if self.dt.pts.len() > self.opts.max_nodes {
                return Err(MeshError::TooManyNodes(self.opts.max_nodes));
            }
            self.check_growth(FailedIn::Quality)?;
            if for_shape && self.dt.pts.len() > enough {
                for_shape = false;
                self.notes.push(format!(
                    "refinement for the shape of the elements ended at {enough} nodes"
                ));
            }
            let p = tet.v.map(|v| self.pt(v));
            let cc = circumcenter(p[0], p[1], p[2], p[3]);
            if !cc.is_finite() {
                continue;
            }
            let r = cc.distance(p[0]);
            let (mut lmin, mut short) = (f64::INFINITY, (0, 0));
            for &(i, j) in &kangal_field::TET_EDGES {
                let l = p[i].distance(p[j]);
                if l < lmin {
                    (lmin, short) = (l, (i, j));
                }
            }
            let centroid = (p[0] + p[1] + p[2] + p[3]) * 0.25;
            let h = self.size.at(centroid);
            let too_big = r > 0.8 * h;
            let mut badly_shaped = r / lmin > b;
            let mut is_sliver = shape(p) < sliver;
            if badly_shaped || is_sliver {
                let ends = [short.0, short.1].map(|i| self.on[tet.v[i] as usize]);
                let may = for_shape && lmin > 2.0 * self.hmin && !sharp.across(ends[0], ends[1]);
                badly_shaped &= may;
                is_sliver &= may;
            }
            if !(too_big || badly_shaped || is_sliver) {
                continue;
            }
            let only_sliver = !(too_big || badly_shaped);
            if only_sliver {
                let tries = sliver_tries.entry(verts).or_insert(0);
                if *tries >= 1 {
                    continue;
                }
                *tries += 1;
            }
            let Ok(tc) = self.dt.locate(cc, t) else {
                continue;
            };
            let Ok(cav) = self.dt.cavity(cc, tc) else {
                continue;
            };
            let (segs, subs, outside) = self.encroached(cc, &cav);
            if segs.is_empty() && subs.is_empty() && !outside {
                let v = self.new_vertex(cc, On::Interior);
                let new = self.dt.commit(v, &cav);
                self.set_sides(v, &new);
                for &nt in &new {
                    work.push_back((nt, self.dt.tets[nt as usize].v));
                }
                continue;
            }
            if only_sliver || self.holds_division(&segs, &subs) {
                continue;
            }
            // Split the encroached boundary pieces instead.
            let shortest = if for_shape {
                2.0 * self.hmin
            } else {
                h.max(2.0 * self.hmin)
            };
            let mut split_any = false;
            self.fresh.clear();
            for s in segs {
                let seg = self.segs[s as usize];
                if seg.alive && self.pt(seg.v[0]).distance(self.pt(seg.v[1])) > shortest {
                    self.split_segment(s);
                    split_any = true;
                }
            }
            for s in subs {
                if !self.subs[s as usize].alive {
                    continue;
                }
                // An earlier split may have put another triangle in this place.
                if self.holds_division(&[], &[s]) {
                    continue;
                }
                let (a, bb, l) = self.longest_edge(s);
                if l > shortest {
                    self.split_edge(a, bb);
                    split_any = true;
                }
            }
            if split_any {
                self.restore()?;
                let fresh = std::mem::take(&mut self.fresh);
                for nt in fresh {
                    let tt = self.dt.tets[nt as usize];
                    if tt.alive && tt.inside {
                        work.push_back((nt, tt.v));
                    }
                }
                if self.dt.tets[t as usize].alive {
                    work.push_back((t, verts));
                }
                self.recent.clear();
            }
        }
        Ok(())
    }

    /// Many more vertices than the sizes ask for: ten times the volume over
    /// the cube of the size plus thirty times the skin's vertices (refinement
    /// normally ends at about one and a half times the first).
    fn enough_vertices(&self) -> usize {
        let mut wanted = 0.0;
        for tet in self.dt.tets.iter().filter(|t| t.alive && t.inside) {
            let p = tet.v.map(|v| self.pt(v));
            let c = (p[0] + p[1] + p[2] + p[3]) * 0.25;
            let mean = p
                .iter()
                .map(|&q| self.size.at((c + q) * 0.5).powi(-3))
                .sum::<f64>()
                * 0.25;
            wanted += volume6(p[0], p[1], p[2], p[3]) / 6.0 * mean;
        }
        // Saturates for absurd sizes; `max_nodes` ends those.
        ((10.0 * wanted) as usize).saturating_add(30 * self.dt.pts.len() + 5000)
    }

    /// Whether splitting these boundary pieces would split a piece of an edge
    /// with a given number of divisions.
    fn holds_division(&self, segs: &[u32], subs: &[u32]) -> bool {
        !self.opts.divisions.is_empty()
            && (segs.iter().any(|&s| self.segs[s as usize].fixed)
                || subs.iter().any(|&s| {
                    let (a, b, _) = self.longest_edge(s);
                    self.seg_key
                        .get(&ekey(a, b))
                        .is_some_and(|&s| self.segs[s as usize].fixed)
                }))
    }

    /// Segments and subfaces of the cavity whose diametral sphere holds
    /// `p` (or that the cavity would remove), and whether the cavity
    /// reaches outside the solid.
    fn encroached(&self, p: DVec3, cav: &Cavity) -> (Vec<u32>, Vec<u32>, bool) {
        let mut segs = Vec::new();
        let mut subs = Vec::new();
        let mut outside = false;
        // The cavity and its neighbours: a point can lie in the diametral
        // ball of a subface the cavity does not touch.
        let mut ring: Vec<u32> = cav.tets.clone();
        for &t in &cav.tets {
            for &nb in &self.dt.tets[t as usize].n {
                if nb != NONE && !self.dt.in_last_cavity(nb) && !ring.contains(&nb) {
                    ring.push(nb);
                }
            }
        }
        for (i, &t) in ring.iter().enumerate() {
            let tet = self.dt.tets[t as usize];
            if i < cav.tets.len() && !tet.inside {
                outside = true;
            }
            for k in 0..4 {
                let f = self.dt.face(t, k);
                if let Some(&s) = self.sub_key.get(&face_key(f)) {
                    let v = self.subs[s as usize].v;
                    let (c, r) = tri_circle(self.pt(v[0]), self.pt(v[1]), self.pt(v[2]));
                    let crossed = i < cav.tets.len() && self.dt.in_last_cavity(tet.n[k]);
                    if (crossed || p.distance_squared(c) < r * r * (1.0 - 1e-9))
                        && !subs.contains(&s)
                    {
                        subs.push(s);
                    }
                }
            }
            for &(a, b) in &kangal_field::TET_EDGES {
                if let Some(&s) = self.seg_key.get(&ekey(tet.v[a], tet.v[b])) {
                    let seg = self.segs[s as usize];
                    let (pa, pb) = (self.pt(seg.v[0]), self.pt(seg.v[1]));
                    let mid = (pa + pb) * 0.5;
                    if p.distance_squared(mid) < 0.25 * pa.distance_squared(pb) * (1.0 - 1e-9)
                        && !segs.contains(&s)
                    {
                        segs.push(s);
                    }
                }
            }
        }
        (segs, subs, outside)
    }
}
