// SPDX-License-Identifier: AGPL-3.0-or-later
//! One answer of `find_subs`: what a face, edge or vertex is called and
//! where it is.

use super::{curve_type, edge_middle, face_normal, surface_type};
use crate::state::{self, fmt, num, v3, OnSolid};
use kangal_core::kernel::brep::{Curve, Surface};
use kangal_core::naming::{SubName, SubRef};
use kangal_core::DVec3;
use serde_json::{json, Value};

fn p3(p: DVec3) -> String {
    format!("({}, {}, {})", fmt(p.x), fmt(p.y), fmt(p.z))
}

/// One match: kind, index, its names and its geometry, with a sentence.
pub(super) fn row(
    on: &OnSolid,
    sub: SubRef,
    edge_faces: &[Vec<usize>],
    extent: Option<&Value>,
) -> Value {
    let solid = &on.shape.solid;
    let mut row = json!({
        "index": match sub { SubRef::Face(i) | SubRef::Edge(i) | SubRef::Vertex(i) => i },
        "name": on.text(sub),
        "display": on.display(sub),
    });
    match sub {
        SubRef::Face(i) => {
            let face = &solid.faces[i];
            let ext = extent.unwrap_or(&Value::Null);
            row["kind"] = json!("face");
            row["label"] = json!(on.label(sub));
            if let SubName::Face(f) = on.name(sub) {
                row["made_by"] = json!(on.feature(f.feature));
            }
            row["surface"] = state::surface_json(face);
            for key in ["area", "centre", "area_approximate"] {
                if !ext[key].is_null() {
                    row[key] = ext[key].clone();
                }
            }
            let mut text = surface_type(face).replace('_', " ");
            match &face.surface {
                Surface::Plane(_) => {
                    if let Some(n) = face_normal(face) {
                        text += &format!(", normal {}", p3(n));
                    }
                }
                Surface::Cylinder(c) => {
                    text += &format!(
                        ", axis {} through {}, radius {}",
                        p3(c.frame.z),
                        p3(c.frame.origin),
                        fmt(c.radius)
                    )
                }
                Surface::Cone(c) => {
                    text += &format!(
                        ", axis {} through {}, radius {} there, half angle {} deg",
                        p3(c.frame.z),
                        p3(c.frame.origin),
                        fmt(c.radius),
                        fmt(c.half_angle.to_degrees())
                    )
                }
                Surface::Sphere(sp) => {
                    text += &format!(
                        ", centre {}, radius {}",
                        p3(sp.frame.origin),
                        fmt(sp.radius)
                    )
                }
                Surface::Torus(t) => {
                    text += &format!(
                        ", axis {} through {}, radius {} about {}",
                        p3(t.frame.z),
                        p3(t.frame.origin),
                        fmt(t.minor),
                        fmt(t.major)
                    )
                }
                _ => {}
            }
            if !matches!(face.surface, Surface::Plane(_)) {
                // Material inside the surface (a boss) or outside (a hole).
                text += if face.reversed {
                    ", concave (hole side)"
                } else {
                    ", convex"
                };
            }
            if let Some(c) = ext["centre"].as_array() {
                let c: Vec<f64> = c.iter().filter_map(Value::as_f64).collect();
                if c.len() == 3 {
                    text += &format!(", centre of area {}", p3(DVec3::new(c[0], c[1], c[2])));
                }
            }
            if let Some(a) = ext["area"].as_f64() {
                text += &format!(", area {} mm2", fmt(a));
            }
            row["description"] = json!(text);
        }
        SubRef::Edge(i) => {
            let edge = &solid.edges[i];
            let length = kangal_core::kernel::measure::edge_length(edge);
            let (a, b) = (solid.vertices[edge.start], solid.vertices[edge.end]);
            row["kind"] = json!("edge");
            row["curve"] = state::curve_json(edge);
            row["start"] = v3(a);
            row["end"] = v3(b);
            row["middle"] = v3(edge_middle(edge));
            row["length"] = num(length.value);
            if !length.exact {
                row["length_approximate"] = json!(true);
            }
            row["faces"] = json!(edge_faces[i]
                .iter()
                .map(|&f| on.text(SubRef::Face(f)))
                .collect::<Vec<_>>());
            let mut text = curve_type(edge).to_owned();
            match &edge.curve {
                Curve::Line(_) => text += &format!(" from {} to {}", p3(a), p3(b)),
                Curve::Circle(c) => {
                    text += &format!(
                        ", centre {}, axis {}, radius {}",
                        p3(c.center),
                        p3(c.normal()),
                        fmt(c.radius)
                    )
                }
                Curve::Ellipse(e) => {
                    text += &format!(
                        ", centre {}, axis {}, radii {} and {}",
                        p3(e.center),
                        p3(e.normal()),
                        fmt(e.a),
                        fmt(e.b)
                    )
                }
                _ => text += &format!(" from {} to {}", p3(a), p3(b)),
            }
            text += &format!(", length {} mm", fmt(length.value));
            if edge.seam {
                text += ", seam";
                row["seam"] = json!(true);
            }
            row["description"] = json!(text);
        }
        SubRef::Vertex(i) => {
            row["kind"] = json!("vertex");
            row["position"] = v3(solid.vertices[i]);
            row["description"] = json!(format!("vertex at {}", p3(solid.vertices[i])));
        }
    }
    row
}
