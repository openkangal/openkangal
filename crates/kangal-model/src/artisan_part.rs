// SPDX-License-Identifier: AGPL-3.0-or-later
//! What ties Artisan geometry to the part (artisan-core.md §12): the
//! reference node, which reads geometry of the part by a stable reference
//! (a feature, a face or edge by its topological name, a sketch element,
//! a part of an axis system), and the output node, whose geometry becomes
//! the Artisan feature's body.

use crate::artisan_fields::{FieldShape, MeshShape};
use crate::artisan_geometry::{shape_of, Profile, Shape};
use crate::artisan_nodes::eplane;
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::sketch::{ElementId, SketchEntity};
use crate::wireframe::{gather, Geo};
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType};
use kangal_kernel::brep::{BodyKind, Solid};
use std::sync::Arc;

/// The node type that reads geometry of the part.
pub const REFERENCE: &str = "part.reference@1";
/// The node type whose geometry becomes the feature's body.
pub const OUTPUT: &str = "part.output@1";

fn run_reference(c: &mut Call) -> Result<(), String> {
    let values = c.list(0);
    let (mut geometry, mut planes, mut points) = (Vec::new(), Vec::new(), Vec::new());
    let (mut fields, mut meshes) = (Vec::new(), Vec::new());
    for v in values {
        match v {
            // The update writes why it has no value.
            Value::Text(why) => return Err(why),
            Value::Geometry(ref g) => match g.kind() {
                GeometryKind::Field => fields.push(v),
                GeometryKind::Mesh => meshes.push(v),
                _ => geometry.push(v),
            },
            Value::Plane(_) => planes.push(v),
            Value::Point(_) => points.push(v),
            _ => {}
        }
    }
    c.set_list(0, geometry);
    c.set_list(1, planes);
    c.set_list(2, points);
    c.set_list(3, fields);
    c.set_list(4, meshes);
    Ok(())
}

fn run_output(c: &mut Call) -> Result<(), String> {
    let values = c.list(0);
    if let Some(v) = values.iter().find(|v| shape_of(v).is_none()) {
        return Err(format!(
            "only curves, surfaces and bodies go to the part here, not {} (fields and meshes go to Texture to part)",
            v.geometry().map_or(v.ty().name(), |g| g.kind().name())
        ));
    }
    c.set_list(0, values);
    Ok(())
}

pub fn part_geometry_nodes() -> Vec<NodeDef> {
    vec![
        NodeDef {
            id: REFERENCE,
            title: "Part geometry",
            summary: "Reads geometry of the part by reference: a body, a texture, a mesh, a face, an edge, a sketch, a sketch element, a plane, a point or an axis system's part. The reference follows the part through its updates (faces and edges by their names, as features keep them) and is renamed on copy and paste.",
            group: Group::Input,
            inputs: vec![PortSpec::new(
                "value",
                ValueType::Any,
                Access::List,
                "Filled in from the part at each update.",
            )],
            outputs: vec![
                PortSpec::new(
                    "geometry",
                    ValueType::Geometry,
                    Access::List,
                    "The curves, surfaces or bodies: a sketch is one planar curve, a solid feature its whole body, a face a surface, an edge a curve.",
                ),
                PortSpec::new(
                    "planes",
                    ValueType::Plane,
                    Access::List,
                    "The planes: a plane feature, an axis system's plane.",
                ),
                PortSpec::new(
                    "points",
                    ValueType::Point,
                    Access::List,
                    "The points: a reference point, a vertex, a sketch point.",
                ),
                PortSpec::new(
                    "fields",
                    ValueType::Field,
                    Access::List,
                    "The fields: a texture or what acts on one.",
                ),
                PortSpec::new(
                    "meshes",
                    ValueType::Mesh,
                    Access::List,
                    "The meshes: an imported mesh, the result of Convert to Mesh.",
                ),
            ],
            options: vec![OptionSpec {
                name: "reference",
                default: Value::Text(String::new()),
                summary: "What it reads. Set by name (Pad.1, Sketch.2, Plane.1) or as a stored reference (a face or edge picked in the model); kept by reference, so a rename does not break it.",
            }],
            run: run_reference,
        },
        NodeDef {
            id: OUTPUT,
            title: "Output to part",
            summary: "Makes geometry the Artisan feature's result in the part: bodies are united into one solid, else surfaces are shown as one surface body, else curves as one wire body. Several output nodes add up; what is left out is told.",
            group: Group::Output,
            inputs: vec![PortSpec::new(
                "geometry",
                ValueType::Geometry,
                Access::List,
                "The curves, surfaces or bodies.",
            )],
            outputs: vec![PortSpec::new(
                "geometry",
                ValueType::Geometry,
                Access::List,
                "The same geometry, passed on.",
            )],
            options: Vec::new(),
            run: run_output,
        },
    ]
}

/// The reference a reference node holds.
pub fn reference_of(node: &kangal_artisan::Node) -> Option<Reference> {
    let Some(Value::Text(stored)) = node.options.get("reference") else {
        return None;
    };
    serde_json::from_str(stored).ok()
}

/// The stored text of a reference.
pub fn stored(r: &Reference) -> Value {
    Value::Text(serde_json::to_string(r).expect("a reference serializes"))
}

/// The reference that `text` names: a stored reference, or a feature by
/// name.
pub fn parse_reference(doc: &Document, text: &str) -> Option<Reference> {
    if let Ok(r) = serde_json::from_str::<Reference>(text) {
        return Some(r);
    }
    let name = text.trim();
    doc.state
        .features
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(name))
        .map(|f| Reference::Plane(f.id))
}

fn failed(r: &Reference, e: &Failure) -> String {
    let what = match r {
        Reference::Plane(_) => "the feature",
        Reference::Sub(SubName::Face(_)) => "the face",
        Reference::Sub(SubName::Edge(_)) => "the edge",
        Reference::Sub(SubName::Vertex(_)) => "the vertex",
        Reference::Element { .. } => "the sketch element",
        Reference::Frame(_) => "the axis system's part",
    };
    format!(
        "{what} it reads is not in the part now ({})",
        e.text(crate::i18n::Lang::En)
    )
}

/// The field or mesh the feature `id` made, if it is a texture or a mesh.
fn texture_of(doc: &Document, built: &Build, id: FeatureId) -> Option<Result<Value, String>> {
    if let Some(FeatureKind::Mesh(m)) = doc.feature(id).map(|f| &f.kind) {
        // In mm, whatever unit the file was in.
        let w = crate::export::weld(&m.display());
        let mesh = kangal_mesh::MeshBody {
            positions: w.vertices,
            triangles: w.triangles,
        };
        return Some(Ok(MeshShape::new(Arc::new(mesh)).into_value()));
    }
    let made = crate::implicit::made_of(built, id)?;
    if made.mesh_only {
        return Some(Ok(MeshShape::new(made.mesh.clone()).into_value()));
    }
    if made.unbound {
        return Some(Err(crate::implicit::UNBOUND.to_owned()));
    }
    Some(FieldShape::of_made(&made, id).map(FieldShape::into_value))
}

/// What `r` stands for in the part as it is built so far, as node values;
/// an error text when it cannot be read.
pub fn resolve(
    doc: &Document,
    built: &Build,
    body_of: crate::wireframe::BodyOf,
    r: &Reference,
) -> Result<Vec<Value>, String> {
    // A whole feature with a body: the body itself, not its faces.
    if let Reference::Plane(id) = r {
        if let Some(value) = texture_of(doc, built, *id) {
            return value.map(|v| vec![v]);
        }
        if let Some(sketch) = doc.sketch(*id) {
            let plane = crate::build::profile_plane(doc, built, *id)
                .map_err(|_| "the sketch's plane is not in the part now".to_owned())?;
            let curves: Vec<SketchEntity> = sketch
                .profile_elements()
                .into_iter()
                .map(|e| e.curve.clone())
                .collect();
            let points: Vec<Value> = curves
                .iter()
                .filter_map(|c| match c {
                    SketchEntity::Point { p } => Some(Value::Point(plane.point(*p, 0.0))),
                    _ => None,
                })
                .collect();
            let lines: Vec<SketchEntity> = curves
                .into_iter()
                .filter(|c| !matches!(c, SketchEntity::Point { .. }))
                .collect();
            let mut out = points;
            if !lines.is_empty() {
                let s = Shape::of_profile(Profile {
                    plane,
                    curves: lines,
                })?;
                out.insert(0, s.into_value());
            }
            out.push(Value::Plane(eplane(&plane)));
            return Ok(out);
        }
        let is_element = doc
            .feature(*id)
            .is_some_and(|f| f.kind.is_reference_element());
        if doc.plane(*id).is_none() && !is_element {
            if let Some(body) = body_of(*id) {
                if body.solid.kind() != Some(BodyKind::Point) {
                    return Ok(vec![Shape::of_body(body.solid.clone())?.into_value()]);
                }
            }
        }
    }
    let mut g = Geo::default();
    gather(doc, built, body_of, r, &mut g).map_err(|e| failed(r, &e))?;
    let mut out = Vec::new();
    for (body, f) in &g.faces {
        let x = kangal_kernel::body::extract_faces(&body.solid, &[*f])
            .map_err(|e| format!("the face cannot be read: {e}"))?;
        out.push(Shape::new(GeometryKind::Surface, x.sheet, None)?.into_value());
    }
    if !g.curves.is_empty() {
        out.push(Shape::of_pieces(&g.curves)?.into_value());
    }
    out.extend(g.planes.iter().map(|p| Value::Plane(eplane(p))));
    out.extend(g.points.iter().map(|p| Value::Point(*p)));
    Ok(out)
}

/// The name of face `k` of what output node `node` gave.
pub fn face_name(feature: FeatureId, node: u32, k: usize) -> FaceName {
    FaceName {
        feature,
        role: Role::Side,
        // Apart from the point outputs' ids (small numbers).
        element: ElementId(0x4000_0000 | node),
        piece: k as u32,
        instance: None,
        seen: None,
    }
}

/// The bodies, surfaces and curves of the output nodes, each with its node.
fn by_kind(outputs: &[(u32, Vec<Value>)]) -> [Vec<(u32, &Solid)>; 3] {
    let mut out: [Vec<(u32, &Solid)>; 3] = Default::default();
    for (node, values) in outputs {
        for s in values.iter().filter_map(shape_of) {
            let k = match s.kind {
                GeometryKind::Body => 0,
                GeometryKind::Surface => 1,
                _ => 2,
            };
            out[k].push((*node, &s.solid));
        }
    }
    out
}

/// What [`bake`] does not take, by output node: surfaces and curves beside
/// bodies, curves beside surfaces.
pub fn left_out(outputs: &[(u32, Vec<Value>)]) -> Vec<(u32, String)> {
    let all = by_kind(outputs);
    let Some(taken) = all.iter().position(|k| !k.is_empty()) else {
        return Vec::new();
    };
    let names = ["bodies", "surfaces", "curves"];
    let mut out = Vec::new();
    for k in taken + 1..names.len() {
        let mut nodes: Vec<u32> = all[k].iter().map(|s| s.0).collect();
        nodes.dedup();
        for node in nodes {
            let count = all[k].iter().filter(|s| s.0 == node).count();
            let text = format!(
                "{count} {} left out: the part takes the {} of the graph alone; give the {} in a graph of their own",
                names[k], names[taken], names[k]
            );
            out.push((node, text));
        }
    }
    out
}

/// The body of the geometry the output nodes gave: the bodies united, else
/// the surfaces side by side, else the curves side by side. None when
/// they gave nothing.
pub fn bake(id: FeatureId, outputs: &[(u32, Vec<Value>)]) -> Option<Result<Body, Failure>> {
    let fail = |e: String| Failure {
        key: "err_artisan",
        detail: Some(Detail::raw(e)),
    };
    let [bodies, sheets, wires] = by_kind(outputs);
    if !bodies.is_empty() {
        let solids: Vec<&Solid> = bodies.iter().map(|b| b.1).collect();
        let solid = match kangal_kernel::unite_all::unite_all(&solids) {
            Ok(solid) => solid,
            Err(e) => return Some(Err(fail(format!("the bodies cannot be united: {e}")))),
        };
        if let Err(d) = kangal_kernel::check_solid(&solid) {
            return Some(Err(fail(format!(
                "the body is not valid: {}",
                kangal_kernel::check::said(&d)
            ))));
        }
        let node = bodies[0].0;
        let faces = (0..solid.faces.len())
            .map(|k| face_name(id, node, k))
            .collect();
        return Some(Ok(Body::new(solid, faces)));
    }
    if !sheets.is_empty() {
        let parts: Vec<&Solid> = sheets.iter().map(|s| s.1).collect();
        let solid = Solid::side_by_side(&parts);
        if let Err(d) = kangal_kernel::check_sheet(&solid) {
            return Some(Err(fail(format!(
                "the surfaces are not valid: {}",
                kangal_kernel::check::said(&d)
            ))));
        }
        let node = sheets[0].0;
        let faces = (0..solid.faces.len())
            .map(|k| face_name(id, node, k))
            .collect();
        return Some(Ok(Body::new(solid, faces)));
    }
    if !wires.is_empty() {
        let parts: Vec<&Solid> = wires.iter().map(|s| s.1).collect();
        let solid = Solid::side_by_side(&parts);
        if let Err(d) = kangal_kernel::check_wire(&solid) {
            return Some(Err(fail(format!(
                "the curves are not valid: {}",
                kangal_kernel::check::said(&d)
            ))));
        }
        let node = wires[0].0;
        let lone = (0..solid.edges.len())
            .map(|k| (SubRef::Edge(k), face_name(id, node, k)))
            .collect();
        return Some(Ok(Body::with_lone(solid, lone)));
    }
    None
}
