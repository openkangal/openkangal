// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges that do not lie on their faces (docs/design/import.md, "Gaps").
//!
//! A file promises its shape only to the accuracy it was written with, often
//! a hundredth of a millimetre: its edges lie that far off its faces, and the
//! faces that far apart. Where the faces of a B-spline edge cross clearly and
//! its corners lie on both, the edge is fitted again onto the line in which
//! they meet. Faces that run into each other smoothly have no such line, and
//! at a corner off its faces no curve could end: that edge stays the file's,
//! drawn to its corners, and keeps its distance as a gap
//! ([`kangal_kernel::brep::Edge::gap`]). No surface is changed for it.

use crate::import::taken::{Changes, Limit};
use glam::DVec3;
use kangal_kernel::along::Along;
use kangal_kernel::brep::{Edge, Solid};
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::curve::Curve;
use kangal_kernel::interrupt;
use kangal_kernel::parallel::map_if;
use kangal_kernel::surface::Surface;
use kangal_kernel::tol;
use std::sync::Arc;

/// Steps along an edge at which its distance is taken: with those of the
/// checker of solids among them.
const STEPS: usize = 32;
/// What a gap is given over the largest distance found at the steps.
const SPARE: f64 = 1.25;
/// Surfaces that meet at a smaller sine than this have no line of meeting
/// that is worth looking for: a hundredth beside it moves it by a millimetre.
const CROSSING: f64 = 1e-2;

/// What was done to a solid so that it holds together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Healed {
    /// Edges fitted again onto the line in which their faces meet, and the
    /// farthest one had lain off them, mm.
    pub refitted: usize,
    pub off: f64,
    /// Edges that keep a gap, and the widest distance between an edge and its
    /// faces or corners, mm.
    pub gaps: usize,
    pub widest: f64,
    /// What became of the surfaces.
    pub surfaces: Changes,
}

impl Healed {
    pub fn is_nothing(&self) -> bool {
        self.refitted + self.gaps == 0 && self.surfaces.is_none()
    }

    /// Of two solids together.
    pub fn and(self, o: Healed) -> Healed {
        Healed {
            refitted: self.refitted + o.refitted,
            off: self.off.max(o.off),
            gaps: self.gaps + o.gaps,
            widest: self.widest.max(o.widest),
            surfaces: self.surfaces.and(o.surfaces),
        }
    }

    /// In words, for the notice; `None` when nothing was done.
    pub fn said(&self, limit: &Limit) -> Option<String> {
        if self.is_nothing() {
            return None;
        }
        let mut done = Vec::new();
        if self.gaps > 0 {
            let more = match limit.is_broken_by(self.widest) {
                true => ", more than the file states",
                false => "",
            };
            done.push(format!(
                "{} edges lie up to {:.1e} mm off their faces{more} and stay so; {}",
                self.gaps,
                self.widest,
                limit.said()
            ));
        }
        if self.refitted > 0 {
            done.push(format!(
                "{} edges, up to {:.1e} mm off, were laid onto their faces",
                self.refitted, self.off
            ));
        }
        match self.surfaces.is_none() {
            true => done.push("no surface was changed".to_owned()),
            false => done.extend(self.surfaces.said()),
        }
        Some(done.join(", "))
    }
}

/// Lays the edges of `solid` onto their faces, or gives them their gap: at
/// most `widest` mm.
pub(crate) fn meet(solid: &mut Solid, widest: f64) -> Healed {
    let s = &*solid;
    let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); s.edges.len()];
    for (f, face) in s.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if !faces_of[ce.edge].contains(&f) {
                faces_of[ce.edge].push(f);
            }
        }
    }
    let healed = map_if(s.edges.len() > 8, s.edges.len(), |i| {
        let faces: Vec<&Surface> = (faces_of[i].iter()).map(|&f| &s.faces[f].surface).collect();
        healed(s, &s.edges[i], &faces, widest)
    });
    let mut out = Healed::default();
    for (e, new) in solid.edges.iter_mut().zip(healed) {
        if let Some((new, done)) = new {
            *e = new;
            out = out.and(done);
        }
    }
    out
}

/// `e` as it has to be changed, `None` when it lies where it should.
fn healed(s: &Solid, e: &Edge, faces: &[&Surface], widest: f64) -> Option<(Edge, Healed)> {
    interrupt::stopped();
    let ends = [s.vertices[e.start], s.vertices[e.end]];
    let off = distance(e, ends, faces, widest);
    if off <= 0.5 * tol::LINEAR {
        return None;
    }
    if let Some(onto) = refitted(e, ends, faces) {
        if distance(&onto, ends, faces, widest) <= tol::LINEAR {
            let done = Healed {
                refitted: 1,
                off,
                ..Healed::default()
            };
            return Some((onto, done));
        }
    }
    let mut kept = drawn_to(e, ends);
    let far = distance(&kept, ends, faces, widest);
    let mut done = Healed::default();
    // Without a gap the checker names it.
    if far > tol::LINEAR && far <= widest {
        kept.gap = (SPARE * far).min(widest);
        (done.gaps, done.widest) = (1, far);
    }
    Some((kept, done))
}

fn at(e: &Edge, k: usize) -> DVec3 {
    e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / STEPS as f64)
}

/// The largest distance of the edge from its ends and from its faces, which
/// are looked for within `reach` first.
fn distance(e: &Edge, ends: [DVec3; 2], faces: &[&Surface], reach: f64) -> f64 {
    let points: Vec<DVec3> = (0..=STEPS).map(|k| at(e, k)).collect();
    let apart = points[0]
        .distance(ends[0])
        .max(points[STEPS].distance(ends[1]));
    faces.iter().fold(apart, |far, face| {
        let mut run = Along::within(face, reach);
        points.iter().map(|p| run.distance(*p)).fold(far, f64::max)
    })
}

/// A B-spline edge moved to end in its corners: by an amount that runs evenly
/// from one end to the other, which the control points take up exactly.
fn drawn_to(e: &Edge, ends: [DVec3; 2]) -> Edge {
    let Curve::Bspline(b) = &e.curve else {
        return e.clone();
    };
    let off = [ends[0] - e.eval(e.t0), ends[1] - e.eval(e.t1)];
    let moved = if e.is_closed() {
        b.map_points(|p| p + off[0])
    } else if b.is_periodic() || b.is_rational() {
        return e.clone();
    } else {
        let (knots, degree) = (b.knots(), b.degree());
        b.map_points_indexed(|i, p| {
            let mean = knots[i + 1..=i + degree].iter().sum::<f64>() / degree as f64;
            p + off[0].lerp(off[1], (mean - e.t0) / (e.t1 - e.t0))
        })
    };
    Edge {
        curve: Curve::Bspline(Arc::new(moved)),
        ..e.clone()
    }
}

/// A B-spline edge fitted onto its faces, its ends held at their vertices;
/// `None` where there is no such curve.
fn refitted(e: &Edge, ends: [DVec3; 2], faces: &[&Surface]) -> Option<Edge> {
    if !matches!(e.curve, Curve::Bspline(_)) || faces.is_empty() || faces.len() > 2 {
        return None;
    }
    let on_faces = |p: &DVec3| faces.iter().all(|f| f.distance(*p) <= tol::LINEAR);
    if !ends.iter().all(on_faces) {
        return None;
    }
    if let [a, b] = faces {
        let crosses = |k: usize| {
            let p = at(e, k);
            let sine = a.normal(a.project(p)).cross(b.normal(b.project(p)));
            sine.length() > CROSSING
        };
        if !(0..=STEPS).step_by(4).all(crosses) {
            return None;
        }
    }
    let onto = |p: DVec3| match faces {
        [a, b] => kangal_kernel::intersect::refine_point(a, b, p, None).unwrap_or(p),
        [a] => a.closest(p).1,
        _ => p,
    };
    let closed = e.is_closed();
    let (t0, t1) = (e.t0, e.t1);
    let fix = [ends[0] - onto(e.eval(t0)), ends[1] - onto(e.eval(t1))];
    let f = |t: f64| {
        let w = if closed { 0.0 } else { (t - t0) / (t1 - t0) };
        onto(e.eval(t)) + fix[0].lerp(fix[1], w)
    };
    let fit = BsplineCurve::approximate(f, t0, t1, closed, 3, 0.25 * tol::LINEAR).ok()?;
    let [t0, t1] = fit.curve.domain();
    Some(Edge {
        curve: Curve::Bspline(Arc::new(fit.curve)),
        t0,
        t1,
        ..e.clone()
    })
}
