// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that are one another turned about an axis: the blades of a wheel. By
//! radius and height they are the same, so one is enough to look at.

use crate::brep::{CoEdge, FaceId, Shell, Solid};
use crate::geom::Frame;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// Some faces of a solid with their edges, as a sheet of its own.
pub(super) fn part(solid: &Solid, faces: &[FaceId]) -> Solid {
    let mut out = Solid::default();
    let mut vertices: HashMap<usize, usize> = HashMap::new();
    let mut edges: HashMap<usize, usize> = HashMap::new();
    for &f in faces {
        let mut face = solid.faces[f].clone();
        for ce in face.loops.iter_mut().flatten() {
            ce.edge = *edges.entry(ce.edge).or_insert_with_key(|&e| {
                let mut edge = solid.edges[e].clone();
                for v in [&mut edge.start, &mut edge.end] {
                    *v = *vertices.entry(*v).or_insert_with_key(|&v| {
                        out.vertices.push(solid.vertices[v]);
                        out.vertices.len() - 1
                    });
                }
                out.edges.push(edge);
                out.edges.len() - 1
            });
        }
        out.faces.push(face);
    }
    out.shells.push(Shell {
        faces: (0..out.faces.len()).collect(),
    });
    out
}

/// What a face is made of, in the frame of the axis: numbers no turn changes,
/// and points.
struct Made {
    form: Vec<f64>,
    points: Vec<DVec3>,
}

/// `None`: a surface that is not compared.
fn made_of(solid: &Solid, face: FaceId, axis: &Frame) -> Option<Made> {
    let face = &solid.faces[face];
    let mut form = Vec::new();
    let mut points = Vec::new();
    // Round an axis of its own: what is told by two points of that.
    let mut round = |frame: &Frame, lengths: &[f64]| {
        form.extend(lengths);
        points.extend([frame.origin, frame.origin + frame.z]);
    };
    match &face.surface {
        Surface::Plane(_) => {}
        Surface::Cylinder(c) => round(&c.frame, &[1.0, c.radius]),
        Surface::Cone(c) => round(&c.frame, &[2.0, c.radius, c.half_angle]),
        Surface::Sphere(s) => round(&s.frame, &[3.0, s.radius]),
        Surface::Torus(t) => round(&t.frame, &[4.0, t.major, t.minor]),
        Surface::Bspline(b) => {
            form.extend([5.0, b.degree()[0] as f64, b.degree()[1] as f64]);
            form.extend(b.knots(0).iter().chain(b.knots(1)));
            form.extend(b.weights().unwrap_or_default());
            points.extend(b.points());
        }
        _ => return None,
    }
    for l in &face.loops {
        form.push(l.len() as f64);
        // Run the way of the loop from its corner farthest out: blades that
        // came out of a union begin their loops anywhere.
        let along = |ce: &CoEdge, s: f64| {
            let e = &solid.edges[ce.edge];
            let s = if ce.reversed { 1.0 - s } else { s };
            e.eval(e.t0 + (e.t1 - e.t0) * s)
        };
        let place = |ce: &CoEdge| {
            let p = axis.to_local(along(ce, 0.0));
            [p.x.hypot(p.y), p.z].map(|v| (v / tol::LINEAR).round())
        };
        let mut first = (0, [f64::NEG_INFINITY; 2]);
        for (k, ce) in l.iter().enumerate() {
            let at = place(ce);
            if at > first.1 {
                first = (k, at);
            }
        }
        for ce in l[first.0..].iter().chain(&l[..first.0]) {
            points.extend([0.0, 0.3, 0.7].map(|s| along(ce, s)));
        }
    }
    let points = points.into_iter().map(|p| axis.to_local(p)).collect();
    Some(Made { form, points })
}

/// Of the `faces` one for each that is not another one turned about `axis`.
pub(super) fn alike(solid: &Solid, faces: &[FaceId], axis: &Frame) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = Vec::new();
    let mut known: Vec<Made> = Vec::new();
    for &f in faces {
        let made = made_of(solid, f, axis);
        if made
            .as_ref()
            .is_some_and(|m| known.iter().any(|k| is_turned(k, m)))
        {
            continue;
        }
        out.push(f);
        known.extend(made);
    }
    out
}

/// Whether `b` is `a` turned about the axis.
fn is_turned(a: &Made, b: &Made) -> bool {
    let near = |(x, y): (&f64, &f64)| (x - y).abs() <= 1e-9;
    let (p, q) = (&a.points, &b.points);
    if (a.form.len(), p.len()) != (b.form.len(), q.len()) || !a.form.iter().zip(&b.form).all(near) {
        return false;
    }
    // The turn that takes the point farthest from the axis to its place.
    let far = |p: &DVec3| p.truncate().length_squared();
    let Some(k) = (0..p.len()).max_by(|&i, &j| far(&p[i]).total_cmp(&far(&p[j]))) else {
        return false;
    };
    let turn = DVec2::from_angle(p[k].truncate().angle_to(q[k].truncate()));
    p.iter().zip(q).all(|(p, q)| {
        let to = turn.rotate(p.truncate()).extend(p.z);
        to.distance_squared(*q) <= tol::LINEAR * tol::LINEAR
    })
}
