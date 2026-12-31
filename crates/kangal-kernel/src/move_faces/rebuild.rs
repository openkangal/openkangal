// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid on its changed surfaces with the same build of faces, edges and
//! corners (docs/design/move-face.md §3). Corners and edges of faces that did
//! not change stay as they are to the last bit.

use super::error::MoveError;
use super::round::{contact, smooth};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::check::{check_solid, check_solid_deep};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::intersect::{signed_distance, surface_surface, Aabb, IsectGeom};
use crate::shell::offset::{defect_faces, fits, mapped, range_on, reversed, solve_rows, CLOSE};
use crate::surface::Surface;
use crate::tol;
use crate::transform::Transform;
use glam::DVec3;
use std::f64::consts::PI;
use std::sync::Arc;

/// What changes: `surfaces` holds the new surface of every face that gets one;
/// the faces marked in `carried` move by `by` as a whole.
pub(super) struct Change<'a> {
    pub surfaces: Vec<Option<Surface>>,
    pub carried: &'a [bool],
    pub by: Transform,
}

/// `solid` after the change. `deep`: also looks for faces that cross without
/// having an edge in common.
pub(super) fn rebuild(solid: &Solid, change: &Change<'_>, deep: bool) -> Result<Solid, MoveError> {
    let work = Work {
        solid,
        change,
        lines: lines(solid, change),
    };
    let mut out = solid.clone();
    for (f, s) in change.surfaces.iter().enumerate() {
        if let Some(s) = s {
            out.faces[f].surface = s.clone();
        }
    }
    let mut edges_at: Vec<Vec<EdgeId>> = vec![Vec::new(); solid.vertices.len()];
    for (e, edge) in solid.edges.iter().enumerate() {
        edges_at[edge.start].push(e);
        if edge.end != edge.start {
            edges_at[edge.end].push(e);
        }
    }
    let mut moved = vec![false; solid.vertices.len()];
    for v in 0..solid.vertices.len() {
        let faces = solid.vertex_faces(v);
        if faces.iter().any(|&f| change.surfaces[f].is_some()) {
            out.vertices[v] = work.corner(v, &faces, &edges_at[v])?;
            moved[v] = true;
        }
    }
    for e in 0..solid.edges.len() {
        let edge = &solid.edges[e];
        let touched = solid
            .edge_faces(e)
            .iter()
            .any(|&f| change.surfaces[f].is_some());
        if !(touched || moved[edge.start] || moved[edge.end]) {
            continue;
        }
        let ends = [out.vertices[edge.start], out.vertices[edge.end]];
        let (curve, range) = work.edge(e, ends)?;
        let edge = &mut out.edges[e];
        edge.curve = curve;
        [edge.t0, edge.t1] = range;
        edge.gap = 0.0;
    }
    let fail = |d: Vec<_>| MoveError::DoesNotFit {
        faces: defect_faces(&out, &d),
        reached: 0.0,
    };
    check_solid(&out).map_err(fail)?;
    if deep {
        check_solid_deep(&out).map_err(fail)?;
    }
    Ok(out)
}

/// A surface that crosses the faces of an edge along it: where two smooth
/// faces touch, or the plane through the axis that holds a seam.
struct Crossing {
    /// The face it crosses.
    face: FaceId,
    surface: Surface,
    /// The seam of a ball or a ring, a circle.
    seam: Option<Curve>,
}

/// The crossings of the edges that change.
fn lines(solid: &Solid, change: &Change<'_>) -> Vec<Option<Crossing>> {
    let now = |f: FaceId| {
        change.surfaces[f]
            .as_ref()
            .unwrap_or(&solid.faces[f].surface)
    };
    let line = |e: EdgeId| {
        let faces = solid.edge_faces(e);
        if faces.iter().all(|&f| change.surfaces[f].is_none()) {
            return None;
        }
        let [a, b] = [faces[0], faces[faces.len() - 1]];
        if solid.edges[e].seam || a == b {
            return seam(solid, e, a, now(a));
        }
        if !smooth(solid, e, a, b) {
            return None;
        }
        let (second, surface) = contact(now(a), now(b))?;
        Some(Crossing {
            face: if second { b } else { a },
            surface,
            seam: None,
        })
    };
    (0..solid.edges.len()).map(line).collect()
}

/// The half plane of a seam of a face of revolution: it keeps its angle.
fn seam(solid: &Solid, e: EdgeId, face: FaceId, now: &Surface) -> Option<Crossing> {
    let old = &solid.faces[face].surface;
    let edge = &solid.edges[e];
    let u = |k: f64| old.project(edge.eval(edge.t0 + (edge.t1 - edge.t0) * k)).x;
    let at = u(0.5);
    let same = |x: f64| (x - at).sin().abs() < 1e-7 && (x - at).cos() > 0.0;
    if !(same(u(0.3)) && same(u(0.7))) {
        return None;
    }
    let frame = match now {
        Surface::Cylinder(c) => c.frame,
        Surface::Cone(c) => c.frame,
        Surface::Sphere(s) => s.frame,
        Surface::Torus(t) => t.frame,
        _ => return None,
    };
    let out = frame.x * at.cos() + frame.y * at.sin();
    let circle = |center, radius| {
        Some(Curve::Circle(Circle {
            center,
            x: out,
            y: frame.z,
            radius,
        }))
    };
    Some(Crossing {
        face,
        surface: Surface::Plane(Plane {
            origin: frame.origin,
            x: out,
            y: frame.z,
        }),
        seam: match now {
            Surface::Sphere(s) => circle(frame.origin, s.radius),
            Surface::Torus(t) => circle(frame.origin + out * t.major, t.minor),
            _ => None,
        },
    })
}

struct Work<'a> {
    solid: &'a Solid,
    change: &'a Change<'a>,
    lines: Vec<Option<Crossing>>,
}

impl Work<'_> {
    fn now(&self, f: FaceId) -> &Surface {
        let old = &self.solid.faces[f].surface;
        self.change.surfaces[f].as_ref().unwrap_or(old)
    }

    /// The new place of corner `v`: where the surfaces of its faces, and the
    /// lines where smooth ones touch, meet.
    fn corner(&self, v: usize, faces: &[FaceId], edges: &[EdgeId]) -> Result<DVec3, MoveError> {
        let p = self.solid.vertices[v];
        let on: Vec<&Surface> = (faces.iter().map(|&f| self.now(f)))
            .chain(
                edges
                    .iter()
                    .filter_map(|&e| Some(&self.lines[e].as_ref()?.surface)),
            )
            .collect();
        let off = |x: DVec3| {
            let all = on.iter().map(|s| signed_distance(s, x).abs());
            all.fold(0.0, f64::max)
        };
        let carried = self.change.by.point(p);
        let with_it = faces.iter().any(|&f| self.change.carried[f]);
        let mut starts = if with_it { vec![carried, p] } else { vec![p] };
        // The tip of a cone, the pole of a ball.
        for &f in faces {
            if let Some(pole) = self.solid.faces[f].surface.pole_at(p, 10.0 * tol::LINEAR) {
                let poles = self.now(f).poles().into_iter();
                let tip = poles.filter(|q| q.side == pole.side).map(|q| q.point);
                starts = tip.collect();
                break;
            }
        }
        for start in starts {
            let mut x = start;
            for _ in 0..40 {
                if off(x) <= 1e-3 * tol::LINEAR {
                    break;
                }
                let rows: Vec<(DVec3, f64)> = on
                    .iter()
                    .map(|s| (s.normal(s.project(x)), signed_distance(s, x)))
                    .collect();
                let step = solve_rows(&rows);
                if !step.is_finite() {
                    break;
                }
                x -= step;
            }
            if x.is_finite() && off(x) <= CLOSE {
                return Ok(x);
            }
        }
        Err(MoveError::Unsupported {
            faces: faces.to_vec(),
            what: "the faces around a corner do not meet in one point",
        })
    }

    /// The new curve of edge `e` between its new `ends`, and its range.
    fn edge(&self, e: EdgeId, [a, b]: [DVec3; 2]) -> Result<(Curve, [f64; 2]), MoveError> {
        let edge = &self.solid.edges[e];
        let faces = self.solid.edge_faces(e);
        let [fa, fb] = [faces[0], faces[faces.len() - 1]];
        let (sa, sb) = (self.now(fa), self.now(fb));
        let closed = edge.is_closed();
        let away = || MoveError::DoesNotFit {
            faces: vec![fa, fb],
            reached: 0.0,
        };
        let by = &self.change.by;
        let both = self.change.carried[fa] && self.change.carried[fb];
        let old_dir = edge.curve.d1(edge.t0).normalize_or_zero();
        let dir = if both { by.vector(old_dir) } else { old_dir };
        let turned = |curve: &Curve, range: [f64; 2]| {
            let arcs = matches!(curve, Curve::Circle(_) | Curve::Ellipse(_))
                && matches!(edge.curve, Curve::Circle(_) | Curve::Ellipse(_));
            let span = (range[1] - range[0]) - (edge.t1 - edge.t0);
            curve.d1(range[0]).normalize_or_zero().dot(dir) < 0.0
                || (arcs && !closed && span.abs() > 0.5 * PI)
        };
        // Curves that are known without cutting two surfaces.
        let straight = match edge.curve {
            Curve::Line(_) if !closed => {
                let along = (b - a).try_normalize().ok_or_else(away)?;
                if (b - a).dot(dir) <= tol::LINEAR {
                    return Err(away());
                }
                Some(Curve::Line(Line {
                    origin: a,
                    dir: along,
                }))
            }
            _ => None,
        };
        let carried = edge.curve.transformed(by);
        let ring = self.lines[e].as_ref().and_then(|l| l.seam.clone());
        let ring = ring.map(|c| match c.d1(c.project(a)).dot(dir) < 0.0 {
            true => reversed(&c),
            false => c,
        });
        let known = [
            straight,
            mapped(&edge.curve, a),
            mapped(&carried, a),
            Some(edge.curve.clone()),
            Some(carried),
            ring,
        ];
        for curve in known.into_iter().flatten() {
            let Some(range) = range_on(&curve, a, b, closed) else {
                continue;
            };
            if fits(&curve, range, a, b, sa, sb) {
                return match turned(&curve, range) {
                    true => Err(away()),
                    false => Ok((curve, range)),
                };
            }
        }
        // Where the two surfaces cut each other; smooth ones: where the first
        // is cut by the line of contact.
        let (s, t) = match &self.lines[e] {
            Some(l) => (self.now(l.face), &l.surface),
            None if fa != fb => (sa, sb),
            None => return Err(self.apart(fa, fb)),
        };
        let mid = edge.eval(0.5 * (edge.t0 + edge.t1));
        let ends = [
            self.solid.vertices[edge.start],
            self.solid.vertices[edge.end],
        ];
        let shift = 0.5 * ((a - ends[0]) + (b - ends[1]));
        let (mut lo, mut hi) = (a.min(b), a.max(b));
        for k in 0..=8 {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0) + shift;
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let room = DVec3::splat(shift.length() + 0.1 * (hi - lo).length() + 1.0);
        let region = Aabb::new(lo - room, hi + room);
        let cut = surface_surface(s, t, &region).map_err(|_| self.apart(fa, fb))?;
        let mut best: Option<(f64, Curve, [f64; 2])> = None;
        for branch in cut.curves() {
            let curve = match &branch.geom {
                IsectGeom::Exact { curve, .. } => curve.clone(),
                IsectGeom::Marched(m) => Curve::Intersection(Arc::new((**m).clone())),
            };
            if curve.distance(a) > tol::LINEAR || curve.distance(b) > tol::LINEAR {
                continue;
            }
            let curve = match curve.d1(curve.project(a)).dot(dir) < 0.0 {
                true => reversed(&curve),
                false => curve,
            };
            let Some(range) = range_on(&curve, a, b, closed) else {
                continue;
            };
            if !fits(&curve, range, a, b, sa, sb) {
                continue;
            }
            let far = curve
                .eval(0.5 * (range[0] + range[1]))
                .distance(mid + shift);
            if best.as_ref().is_none_or(|b| far < b.0) {
                best = Some((far, curve, range));
            }
        }
        let (_, curve, range) = best.ok_or_else(|| self.apart(fa, fb))?;
        match turned(&curve, range) {
            true => Err(away()),
            false => Ok((curve, range)),
        }
    }

    fn apart(&self, a: FaceId, b: FaceId) -> MoveError {
        MoveError::Unsupported {
            faces: vec![a, b],
            what: "the faces no longer meet along their edge",
        }
    }
}
