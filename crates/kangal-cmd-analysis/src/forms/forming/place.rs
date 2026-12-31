// SPDX-License-Identifier: AGPL-3.0-or-later
//! From faces picked on parts to the meshes the forming engine takes, in the
//! frame of the blank: it lies at z = 0, the punch moves along +z, x is the
//! rolling direction.

use crate::analysis::{Item, Load};
use crate::analysis_state::face_of;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_volmesh::{surface_mesh_of, MeshOptions};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// Faces of one body.
pub(super) struct Picked {
    pub body: usize,
    pub faces: BTreeSet<usize>,
}

/// The faces of all loads `id` of the study, by body.
pub(super) fn picked(job: &Job, bodies: &[BodyOf], id: &str) -> Vec<Picked> {
    let own = |l: &&Item<Load>| l.what.is_form(id);
    picked_of(job, bodies, job.study.loads.iter().filter(own))
}

/// The faces of these loads, by body.
pub(super) fn picked_of<'a>(
    job: &Job,
    bodies: &[BodyOf],
    items: impl IntoIterator<Item = &'a Item<Load>>,
) -> Vec<Picked> {
    let mut out: Vec<Picked> = Vec::new();
    for l in items {
        for s in job.a.with_groups(&l.supports, &l.groups) {
            let on = bodies.iter().enumerate();
            let mut found = on.filter_map(|(k, b)| Some((k, face_of(b.solid, &s)?)));
            let Some((body, face)) = found.next() else {
                continue;
            };
            match out.iter_mut().find(|p| p.body == body) {
                Some(p) => {
                    p.faces.insert(face);
                }
                None => out.push(Picked {
                    body,
                    faces: BTreeSet::from([face]),
                }),
            }
        }
    }
    out
}

/// Triangles on faces, anticlockwise seen from outside the body.
#[derive(Default)]
pub(super) struct Net {
    pub points: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Net {
    /// The faces as they are drawn: exact for flat ones.
    pub fn drawn(body: &BodyOf, faces: &BTreeSet<usize>) -> Net {
        let mut out = Net::default();
        let all = body.solid.mesh.tris.iter();
        for t in all.filter(|t| faces.contains(&(t.face as usize))) {
            let first = out.points.len() as u32;
            out.points.extend(t.p);
            out.triangles.push([first, first + 1, first + 2]);
        }
        out
    }

    /// Meshes the faces; curved ones finely enough that no triangle leaves
    /// them by more than `sag`.
    pub fn of(
        bodies: &[BodyOf],
        picked: &[Picked],
        [size, sag]: [f64; 2],
        stopped: fn() -> bool,
    ) -> Result<Net, AnalysisError> {
        let mut out = Net::default();
        for p in picked {
            let mut options = MeshOptions::new(size);
            options.sag = Some(sag);
            options.stop = Some(stopped);
            let solid = &bodies[p.body].solid.solid;
            let wanted = |f: usize| p.faces.contains(&f);
            let made = surface_mesh_of(solid, &options, &wanted).map_err(|e| match stopped() {
                true => AnalysisError::Stopped,
                false => refused(format!("{}: {e}", bodies[p.body].name)),
            })?;
            // The mesh has points on the edges of the other faces too.
            let mut number = vec![u32::MAX; made.points.len()];
            for t in &made.triangles {
                let corners = t.map(|n| {
                    let own = &mut number[n as usize];
                    if *own == u32::MAX {
                        *own = out.points.len() as u32;
                        out.points.push(made.points[n as usize]);
                    }
                    *own
                });
                out.triangles.push(corners);
            }
        }
        Ok(out)
    }

    fn corners(&self, t: &[u32; 3]) -> [DVec3; 3] {
        t.map(|n| self.points[n as usize])
    }

    /// The sum of the areas, each along its normal.
    pub fn facing(&self) -> DVec3 {
        let own = |t| {
            let [a, b, c] = self.corners(t);
            0.5 * (b - a).cross(c - a)
        };
        self.triangles.iter().map(own).sum()
    }

    pub fn area(&self) -> f64 {
        let own = |t| {
            let [a, b, c] = self.corners(t);
            0.5 * (b - a).cross(c - a).length()
        };
        self.triangles.iter().map(own).sum()
    }

    pub fn middle(&self) -> DVec3 {
        self.points.iter().sum::<DVec3>() / self.points.len().max(1) as f64
    }

    /// The other way round.
    pub fn turned(mut self) -> Net {
        self.triangles
            .iter_mut()
            .for_each(|t| *t = [t[0], t[2], t[1]]);
        self
    }
}

/// The outermost edge of faces that hang together, seen along the third axis of `at`,
/// where the points of `net` are.
pub(super) fn outline(net: &Net, at: &[[f64; 3]]) -> Result<Vec<u32>, &'static str> {
    const NONE: &str = "pick faces that hang together and have an outline seen along the punch";
    let sides = |t: &[u32; 3]| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
    let all: BTreeSet<[u32; 2]> = net.triangles.iter().flat_map(sides).collect();
    // From point to point along the rims.
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for [a, b] in all.iter().filter(|[a, b]| !all.contains(&[*b, *a])) {
        if next.insert(*a, *b).is_some() {
            return Err(NONE);
        }
    }
    // One piece?
    let mut beside: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for [a, b] in &all {
        beside.entry(*a).or_default().push(*b);
        beside.entry(*b).or_default().push(*a);
    }
    let mut open: Vec<u32> = beside.keys().next().copied().into_iter().collect();
    let mut seen: BTreeSet<u32> = open.iter().copied().collect();
    while let Some(n) = open.pop() {
        open.extend(beside[&n].iter().filter(|m| seen.insert(**m)));
    }
    if seen.len() != beside.len() {
        return Err(NONE);
    }
    let mut best = (0.0, Vec::new());
    while let Some(first) = next.keys().next().copied() {
        let (mut ring, mut area, mut n) = (Vec::new(), 0.0, first);
        while let Some(m) = next.remove(&n) {
            let [p, q] = [n, m].map(|k| at[k as usize]);
            area += 0.5 * (p[0] * q[1] - q[0] * p[1]);
            ring.push(n);
            n = m;
        }
        if area.abs() > best.0 {
            best = (area.abs(), ring);
        }
    }
    match best.1.len() < 3 || best.0 < 1e-6 * net.area() {
        true => Err(NONE),
        false => Ok(best.1),
    }
}

/// Axes of length 1, square to each other, right-handed.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub origin: DVec3,
    pub axes: [DVec3; 3],
}

impl Frame {
    /// `z` of length 1. The first axis is that of the part nearest to lying in
    /// the plane, X before Y, turned by `angle` about `z`.
    pub fn new(origin: DVec3, z: DVec3, angle: f64) -> Frame {
        let near = if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let x = near.reject_from_normalized(z).normalize();
        let y = z.cross(x);
        let (sin, cos) = angle.sin_cos();
        let x = cos * x + sin * y;
        Frame {
            origin,
            axes: [x, z.cross(x), z],
        }
    }

    /// `p` as the frame has it.
    pub fn within(&self, p: DVec3) -> [f64; 3] {
        self.axes.map(|a| a.dot(p - self.origin))
    }

    pub fn back(&self, p: [f64; 3]) -> DVec3 {
        let parts = self.axes.iter().zip(p);
        self.origin + parts.map(|(a, v)| v * *a).sum::<DVec3>()
    }
}

/// How thick a plate is along `normal`.
pub(super) fn thickness(body: &BodyOf, normal: DVec3) -> f64 {
    let all = body.solid.mesh.tris.iter().flat_map(|t| t.p);
    let [lo, hi] = all.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| {
        let h = p.dot(normal);
        [lo.min(h), hi.max(h)]
    });
    hi - lo
}
