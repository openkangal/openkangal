// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh made ready for picking regions of it (docs/design/mesh-fit.md):
//! which triangles lie beside each other, also across the hair-fine gaps of a
//! scan, their directions with the noise taken out, and how large that noise
//! is.

use glam::DVec3;
use std::collections::HashMap;

/// A mesh whose smoothest places ([`FLATTEST`] of all neighbours) turn less than
/// this from one facet to the next has no noise. Clean facets may turn a lot,
/// but some of them lie in one plane; noise is everywhere.
const CLEAN: f64 = 0.003;
const FLATTEST: f64 = 0.05;
/// Rounds of averaging the directions of noisy facets.
const ROUNDS: usize = 6;
/// Directions whose cosine is less belong to another face.
const SAME_FACE: f64 = 0.5;

#[derive(Clone, Debug)]
pub struct Skin {
    pub(super) points: Vec<DVec3>,
    pub(super) triangles: Vec<[u32; 3]>,
    pub(super) middles: Vec<DVec3>,
    pub(super) areas: Vec<f64>,
    pub(super) normals: Vec<DVec3>,
    /// The triangles at a point: `at_point[from[p]..from[p + 1]]`, with those
    /// at points right beside it across a gap.
    from: Vec<u32>,
    at_point: Vec<u32>,
    /// The scatter of the points about the surface (standard deviation), mm.
    pub noise: f64,
    /// The diagonal of the box around it, mm.
    pub size: f64,
    /// How far apart two open edges may lie and still count as joined, mm: 0
    /// for a closed mesh.
    pub gap: f64,
}

impl Skin {
    /// Triangles over shared points; those with no area are left out.
    pub fn new(points: Vec<DVec3>, triangles: &[[u32; 3]]) -> Option<Skin> {
        let mut own = Vec::with_capacity(triangles.len());
        let (mut middles, mut areas, mut normals) = (Vec::new(), Vec::new(), Vec::new());
        for t in triangles {
            let mut p = [DVec3::ZERO; 3];
            for (p, i) in p.iter_mut().zip(t) {
                *p = *points.get(*i as usize)?;
            }
            let n = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]);
            let Some(normal) = n.try_normalize() else {
                continue;
            };
            own.push(*t);
            middles.push((p[0] + p[1] + p[2]) / 3.0);
            areas.push(n.length());
            normals.push(normal);
        }
        if own.is_empty() {
            return None;
        }
        let used = || own.iter().flatten().map(|i| points[*i as usize]);
        let first = points[own[0][0] as usize];
        let (lo, hi) = used().fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let (from, at_point, gap) = beside(&points, &own);
        let mut skin = Skin {
            points,
            triangles: own,
            middles,
            areas,
            normals,
            from,
            at_point,
            noise: 0.0,
            size: hi.distance(lo),
            gap,
        };
        if skin.turning() > CLEAN {
            for _ in 0..ROUNDS {
                skin.even_out();
            }
            skin.noise = skin.scatter();
        }
        Some(skin)
    }

    pub fn triangles(&self) -> usize {
        self.triangles.len()
    }

    /// The corners of triangle `t`.
    pub fn corners(&self, t: u32) -> [DVec3; 3] {
        self.triangles[t as usize].map(|i| self.points[i as usize])
    }

    /// The triangles around `t`, itself and some of them more than once.
    pub(super) fn around(&self, t: u32) -> impl Iterator<Item = u32> + '_ {
        self.triangles[t as usize]
            .into_iter()
            .flat_map(|p| self.at(p).iter().copied())
    }

    pub(super) fn at(&self, point: u32) -> &[u32] {
        let p = point as usize;
        &self.at_point[self.from[p] as usize..self.from[p + 1] as usize]
    }

    /// The angle that [`FLATTEST`] of the triangles side by side stay under, from
    /// up to 20 000 of them.
    fn turning(&self) -> f64 {
        let step = self.triangles.len().div_ceil(20_000);
        let mut turns = Vec::new();
        for t in (0..self.triangles.len()).step_by(step) {
            for other in self.around(t as u32) {
                if other as usize != t {
                    let c = self.normals[t].dot(self.normals[other as usize]);
                    turns.push(c.clamp(-1.0, 1.0).acos());
                }
            }
        }
        if turns.is_empty() {
            return 0.0;
        }
        let k = (FLATTEST * turns.len() as f64) as usize;
        *turns.select_nth_unstable_by(k, f64::total_cmp).1
    }

    /// Each direction becomes the mean of those around it that belong to the
    /// same face.
    fn even_out(&mut self) {
        let next = (0..self.triangles.len()).map(|t| {
            let own = self.normals[t];
            let mut sum = DVec3::ZERO;
            for other in self.around(t as u32) {
                let n = self.normals[other as usize];
                let near = n.dot(own) - SAME_FACE;
                if near > 0.0 {
                    sum += self.areas[other as usize] * near * near * n;
                }
            }
            sum.try_normalize().unwrap_or(own)
        });
        self.normals = next.collect();
    }

    /// How far points lie off the middle of their neighbours, across the face.
    fn scatter(&self) -> f64 {
        let step = self.points.len().div_ceil(20_000);
        let mut off = Vec::new();
        for p in (0..self.points.len()).step_by(step) {
            let own = self.at(p as u32);
            let Some(first) = own.first() else { continue };
            let normal = self.normals[*first as usize];
            if (own.iter()).any(|t| self.normals[*t as usize].dot(normal) < 0.98) {
                continue; // At an edge.
            }
            let (mut sum, mut count) = (DVec3::ZERO, 0.0);
            for i in own.iter().flat_map(|t| self.triangles[*t as usize]) {
                if i as usize != p {
                    sum += self.points[i as usize];
                    count += 1.0;
                }
            }
            off.push((self.points[p] - sum / count).dot(normal).abs());
        }
        // Of a normal distribution; the mean of six neighbours scatters too.
        median(&mut off) * 1.4826 / (7.0f64 / 6.0).sqrt()
    }
}

fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let half = values.len() / 2;
    *values.select_nth_unstable_by(half, f64::total_cmp).1
}

/// The triangles at every point. Two points on open edges no farther apart
/// than the edges are long count as one place: a scan is torn into strips
/// that hardly touch.
fn beside(points: &[DVec3], triangles: &[[u32; 3]]) -> (Vec<u32>, Vec<u32>, f64) {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::with_capacity(triangles.len() * 3 / 2);
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut open: Vec<(u32, u32)> = uses.into_iter().filter(|u| u.1 == 1).map(|u| u.0).collect();
    open.sort_unstable();
    let long = |e: &(u32, u32)| points[e.0 as usize].distance(points[e.1 as usize]);
    let gap = median(&mut open.iter().map(long).collect::<Vec<_>>());
    let links = links(points, &open, gap);
    let mut from = vec![0u32; points.len() + 1];
    for p in triangles.iter().flatten() {
        from[*p as usize + 1] += 1;
    }
    for k in 1..from.len() {
        from[k] += from[k - 1];
    }
    let mut next = from.clone();
    let mut own = vec![0u32; triangles.len() * 3];
    for (n, t) in triangles.iter().enumerate() {
        for p in t {
            own[next[*p as usize] as usize] = n as u32;
            next[*p as usize] += 1;
        }
    }
    if links.is_empty() {
        return (from, own, gap);
    }
    let (mut all_from, mut all) = (vec![0u32], Vec::with_capacity(own.len()));
    let mut links = links.into_iter().peekable();
    let at = |p: u32| &own[from[p as usize] as usize..from[p as usize + 1] as usize];
    for p in 0..points.len() as u32 {
        all.extend_from_slice(at(p));
        while let Some((_, other)) = links.next_if(|l| l.0 == p) {
            all.extend_from_slice(at(other));
        }
        all_from.push(all.len() as u32);
    }
    (all_from, all, gap)
}

/// Pairs of points on open edges right beside each other, sorted.
fn links(points: &[DVec3], open: &[(u32, u32)], gap: f64) -> Vec<(u32, u32)> {
    if gap <= 0.0 {
        return Vec::new();
    }
    let mut ends: Vec<u32> = open.iter().flat_map(|e| [e.0, e.1]).collect();
    ends.sort_unstable();
    ends.dedup();
    let cell = |p: DVec3| (p / gap).floor().as_i64vec3();
    let mut grid: HashMap<glam::I64Vec3, Vec<u32>> = HashMap::new();
    for p in &ends {
        grid.entry(cell(points[*p as usize])).or_default().push(*p);
    }
    let mut out = Vec::new();
    for p in &ends {
        let at = points[*p as usize];
        let c = cell(at);
        for k in 0..27 {
            let by = glam::I64Vec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
            for other in grid.get(&(c + by)).into_iter().flatten() {
                if other != p && points[*other as usize].distance(at) <= gap {
                    out.push((*p, *other));
                }
            }
        }
    }
    out.sort_unstable();
    out
}
