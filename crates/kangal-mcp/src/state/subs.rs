// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces, edges and vertices of a shape, with their surfaces and curves.

use super::*;

/// Where face `i` is (audit F-04): `box` (the bounding box in model
/// coordinates, of the face itself and not of its triangles), `area` (the kernel's, exact or numeric),
/// `centre` (its exact centre of area, which may lie off the face) and
/// `inside`, a point of the face away from its edges, safe for `click_sub`'s
/// `at` (the centre of its largest triangle, put on the surface; holes are
/// never under it; not the middle of the face). A cylinder or cone also gets `axial_range`: the face's
/// extent along its axis, from the surface origin.
pub fn face_extent(
    row: &mut Value,
    solid: &kangal_core::kernel::brep::Solid,
    i: usize,
    tris: &[&kangal_core::kernel::geom::Tri],
) {
    if tris.is_empty() {
        return;
    }
    if let Some(e) = kangal_core::kernel::extents::face_extents(solid, &[i]) {
        row["box"] = json!({"min": v3(e.lo), "max": v3(e.hi)});
    }
    let area =
        |t: &kangal_core::kernel::geom::Tri| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
    // The exact area and centre of area where one quadrature pass gives
    // them; otherwise those of the display triangles, marked approximate:
    // the numeric integration of a B-spline or torus face can take seconds,
    // and list_subs is for choosing faces (audit T14-m).
    match kangal_core::kernel::measure::face_area_if_exact(solid, i) {
        Some(p) => {
            row["area"] = num(p.area);
            // The centre of area: where Hole goes on a face picked without
            // a point. It may lie off the face (a ring, an L shape).
            row["centre"] = v3(p.centroid);
        }
        None => {
            let (mut sum, mut moment) = (0.0, DVec3::ZERO);
            for t in tris {
                let a = 0.5 * area(t);
                sum += a;
                moment += a * (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            }
            if sum > 0.0 {
                row["area"] = num(sum);
                row["centre"] = v3(moment / sum);
                row["area_approximate"] = json!(true);
            }
        }
    }
    let best = tris
        .iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .expect("a triangle");
    let centre = (best.p[0] + best.p[1] + best.p[2]) / 3.0;
    let surface = &solid.faces[i].surface;
    row["inside"] = v3(surface.closest(centre).1);
    let axis = match surface {
        Surface::Cylinder(c) => Some((c.frame.origin, c.frame.z)),
        Surface::Cone(c) => Some((c.frame.origin, c.frame.z)),
        _ => None,
    };
    if let Some((o, z)) = axis {
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for t in tris {
            for p in t.p {
                let h = (p - o).dot(z);
                a = a.min(h);
                b = b.max(h);
            }
        }
        row["axial_range"] = json!([num(a), num(b)]);
    }
}

/// The thread a face carries (thread_tap.md): the Thread/Tap whose lateral
/// face it is, or a pattern's copy of one, with the pattern and instance.
fn face_thread(s: &Session, name: &kangal_core::naming::FaceName) -> Option<Value> {
    let same = |a: &kangal_core::naming::FaceName| {
        a.feature == name.feature
            && a.role == name.role
            && a.element == name.element
            && a.instance == name.instance
    };
    if let Some(c) = s.cx.build.thread_copy_on(name) {
        return Some(json!({
            "feature": feature_name(s, c.thread),
            "pattern": feature_name(s, c.pattern),
            "instance": c.number,
        }));
    }
    s.cx.build
        .threads
        .iter()
        .find(|(_, t)| t.face.as_ref().is_some_and(same))
        .map(|(id, _)| json!({"feature": feature_name(s, *id)}))
}

/// The faces, edges and vertices of a solid with enough geometry to choose.
/// `owner` is the feature the agent asked for.
pub fn subs_json(s: &Session, shape: &Shape, owner: FeatureId) -> Value {
    let solid = &shape.solid;
    // Edges of one face only: the boundary of a sheet (drawn in their own
    // colour). A wire's curves have no face; a solid's edges have two.
    let uses = solid.edge_use_counts();
    // The display triangles of every face: its extent (audit F-04).
    let tris = face_tris(shape);
    let on = OnSolid::new(s, shape);
    let faces: Vec<Value> = (0..solid.faces.len())
        .map(|i| {
            let mut row = json!({
                "index": i,
                "name": on.text(SubRef::Face(i)),
                "display": on.display(SubRef::Face(i)),
                "label": on.label(SubRef::Face(i)),
                "surface": surface_json(&solid.faces[i]),
            });
            face_extent(&mut row, solid, i, &tris[i]);
            if let SubName::Face(name) = on.name(SubRef::Face(i)) {
                if let Some(thread) = face_thread(s, name) {
                    row["thread"] = thread;
                }
            }
            row
        })
        .collect();
    let edges: Vec<Value> = solid
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            json!({
                "index": i,
                "name": on.text(SubRef::Edge(i)),
                "display": on.display(SubRef::Edge(i)),
                "start": v3(solid.vertices[e.start]),
                "end": v3(solid.vertices[e.end]),
                "curve": curve_json(e),
                "seam": e.seam,
                "free": uses.get(i) == Some(&1),
            })
        })
        .collect();
    let vertices: Vec<Value> = solid
        .vertices
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({
                "index": i,
                "name": on.text(SubRef::Vertex(i)),
                "display": on.display(SubRef::Vertex(i)),
                "position": v3(*p),
            })
        })
        .collect();
    json!({
        "feature": feature_name(s, owner),
        "kind": solid.kind().map(body_kind_name),
        "faces": faces,
        "edges": edges,
        "vertices": vertices,
    })
}

/// The display triangles of every face of a shape, by face.
pub fn face_tris(shape: &Shape) -> Vec<Vec<&kangal_core::kernel::geom::Tri>> {
    let mut tris: Vec<Vec<&kangal_core::kernel::geom::Tri>> =
        vec![Vec::new(); shape.solid.faces.len()];
    for t in &shape.mesh.tris {
        if let Some(list) = tris.get_mut(t.face as usize) {
            list.push(t);
        }
    }
    tris
}

/// A face's surface: its type and the numbers that place it (`outward`
/// tells whether the material is on the inner side of the surface, a boss,
/// or on the outer side, a hole).
pub fn surface_json(face: &kangal_core::kernel::brep::Face) -> Value {
    let outward = !face.reversed;
    match face.surface {
        Surface::Plane(p) => {
            let n = if face.reversed {
                -p.normal()
            } else {
                p.normal()
            };
            json!({"type": "plane", "origin": v3(p.origin), "normal": v3(n)})
        }
        Surface::Cylinder(c) => json!({
            "type": "cylinder", "origin": v3(c.frame.origin), "axis": v3(c.frame.z),
            "radius": num(c.radius), "outward": outward
        }),
        Surface::Cone(c) => json!({
            "type": "cone", "origin": v3(c.frame.origin), "axis": v3(c.frame.z),
            "radius": num(c.radius), "half_angle": num(c.half_angle.to_degrees()),
            "outward": outward
        }),
        Surface::Sphere(sp) => json!({
            "type": "sphere", "center": v3(sp.frame.origin),
            "radius": num(sp.radius), "outward": outward
        }),
        Surface::Torus(t) => json!({
            "type": "torus", "center": v3(t.frame.origin), "axis": v3(t.frame.z),
            "major": num(t.major), "minor": num(t.minor), "outward": outward
        }),
        Surface::Extrusion(ref x) => json!({
            "type": "extruded_spline", "origin": v3(x.frame.origin),
            "direction": v3(x.frame.z), "outward": outward
        }),
        Surface::Sweep(_) => json!({"type": "swept", "outward": outward}),
        Surface::Bspline(ref b) => json!({
            "type": "bspline", "degree": b.degree(), "poles": b.count(),
            "rational": b.is_rational(), "outward": outward
        }),
    }
}

/// An edge's curve: its type and the numbers that place it; a general
/// curve gives a few points along the edge.
pub fn curve_json(e: &kangal_core::kernel::brep::Edge) -> Value {
    let points = || -> Vec<Value> {
        (0..=4)
            .map(|k| v3(e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0)))
            .collect()
    };
    match &e.curve {
        Curve::Line(_) => json!({"type": "line"}),
        Curve::Intersection(_) => json!({"type": "intersection", "points": points()}),
        Curve::Bspline(_) => json!({"type": "bspline", "points": points()}),
        Curve::Circle(c) => json!({
            "type": "circle", "center": v3(c.center), "axis": v3(c.normal()),
            "radius": num(c.radius)
        }),
        Curve::Ellipse(el) => json!({
            "type": "ellipse", "center": v3(el.center), "axis": v3(el.normal()),
            "major": num(el.a), "minor": num(el.b)
        }),
        // A planar spline.
        Curve::Spline(_) => json!({"type": "spline", "points": points()}),
    }
}
