// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks of meshes (docs/design/artisan-core.md §20): a field or body as
//! triangles, triangles as a solid, their sizes, their points and faces, and
//! what two of them make together.

use crate::artisan_fields::{key_words, words, FieldShape, MeshShape, Mix};
use crate::artisan_geometry::Shape;
use crate::artisan_nodes::{list, node, num, opt, port};
use crate::artisan_solids::choice;
use crate::implicit::{mesh_failure, mesh_within};
use crate::texture_solid::solid_of;
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_implicit::{Limits, Tape};
use kangal_mesh::boolean::{boolean as combined, MeshOp};
use kangal_mesh::{MeshBody, Quality};
use std::sync::Arc;

/// The field on input 0, whatever it is given as.
fn field_of(c: &Call) -> Result<FieldShape, String> {
    let mut m = Mix::default();
    let root = m.input(c, 0)?;
    m.into_field(root)
}

/// The mesh in `v`.
fn mesh_in(v: &Value) -> Result<&MeshShape, String> {
    v.geometry()
        .and_then(|g| g.downcast::<MeshShape>())
        .ok_or_else(|| format!("a mesh is needed, not {}", v.ty().name()))
}

fn of_field(c: &mut Call) -> Result<(), String> {
    let tolerance = c.num(1)?;
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(key_words("err_gt_tolerance"));
    }
    let quality = choice(
        c,
        "edges",
        &[("sharp", Quality::Export), ("soft", Quality::Preview)],
    )?;
    let field = field_of(c)?.expression()?;
    crate::implicit::grids::check_reach(&field.graph, field.root).map_err(|f| words(&f))?;
    let tape = Tape::new(&field.graph, field.root).map_err(|e| e.to_string())?;
    let limit = Limits::default().max_cells;
    let (made, _) = mesh_within(&tape, field.bounds, 2.0 * tolerance, quality, limit, 0)
        .map_err(|e| words(&mesh_failure(e)))?;
    if made.mesh.triangles.is_empty() {
        return Err(key_words("err_gt_empty"));
    }
    if made.deviation > tolerance {
        c.warn(format!(
            "the mesh is up to {:.4} mm from the surface",
            made.deviation
        ));
    }
    c.set(1, num(made.deviation));
    c.set(0, MeshShape::new(Arc::new(made.mesh)).into_value());
    Ok(())
}

fn to_solid(c: &mut Call) -> Result<(), String> {
    let (tolerance, faces) = (c.num(1)?, c.int(2)?);
    let faces = u32::try_from(faces.max(1)).unwrap_or(u32::MAX);
    let is_mesh = c.value(0)?.geometry().map(|g| g.kind()) == Some(GeometryKind::Mesh);
    let made = if is_mesh {
        mesh_in(c.value(0)?)?.as_made()?
    } else {
        field_of(c)?.unmeshed()?
    };
    let solid = solid_of(&made, tolerance, faces, c.option_bool("exact")).map_err(|f| words(&f))?;
    c.set(0, Shape::new(GeometryKind::Body, solid, None)?.into_value());
    Ok(())
}

fn sizes(c: &mut Call) -> Result<(), String> {
    let mesh = mesh_in(c.value(0)?)?;
    let (area, volume, count) = (
        mesh.mesh.area(),
        mesh.mesh.volume(),
        mesh.mesh.triangles.len(),
    );
    let closed = mesh.topology.is_watertight();
    c.set(0, num(area));
    if closed {
        c.set(1, num(volume));
    } else {
        c.warn("the mesh is open: it has no volume");
    }
    c.set(2, Value::Integer(count as i64));
    c.set(3, Value::Bool(closed));
    Ok(())
}

fn parts(c: &mut Call) -> Result<(), String> {
    let mesh = mesh_in(c.value(0)?)?.mesh.clone();
    let points = mesh.positions.iter().map(|p| Value::Point(*p)).collect();
    let corners = mesh.triangles.iter().flatten();
    let corners = corners.map(|v| Value::Integer(i64::from(*v))).collect();
    c.set_list(0, points);
    c.set_list(1, corners);
    Ok(())
}

fn made_of_parts(c: &mut Call) -> Result<(), String> {
    let positions = c
        .list(0)
        .iter()
        .map(|v| match v {
            Value::Point(p) if p.is_finite() => Ok(*p),
            _ => Err("the corners are points".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let count = positions.len();
    let corners = c
        .list(1)
        .iter()
        .map(|v| match v {
            Value::Integer(k) => u32::try_from(*k)
                .ok()
                .filter(|k| (*k as usize) < count)
                .ok_or_else(|| format!("there is no point {k}: {count} are given, counted from 0")),
            _ => Err("a triangle is given by three whole numbers".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if corners.is_empty() || corners.len() % 3 != 0 {
        return Err(format!(
            "three numbers make a triangle: {} are given",
            corners.len()
        ));
    }
    let mesh = MeshShape::new(Arc::new(MeshBody {
        positions,
        triangles: corners
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect(),
    }));
    if !mesh.topology.is_watertight() {
        c.warn("the mesh is open, or its triangles look different ways");
    }
    c.set(0, mesh.into_value());
    Ok(())
}

fn boolean(c: &mut Call) -> Result<(), String> {
    let op = choice(
        c,
        "operation",
        &[
            ("union", MeshOp::Union),
            ("difference", MeshOp::Difference),
            ("intersection", MeshOp::Intersection),
        ],
    )?;
    let mut made = (*mesh_in(c.value(0)?)?.mesh).clone();
    for (k, tool) in c.list(1).iter().enumerate() {
        if c.cancelled() {
            return Ok(());
        }
        let tool = mesh_in(tool)?;
        made = combined(&made, &tool.mesh, op).map_err(|e| format!("tool {}: {e}", k + 1))?;
    }
    if made.triangles.is_empty() {
        c.warn("nothing is left");
        return Ok(());
    }
    c.set(0, MeshShape::new(Arc::new(made)).into_value());
    Ok(())
}

// ---- The registry ----

fn length(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

fn mesh_port(summary: &'static str) -> PortSpec {
    port("mesh", T::Mesh, summary)
}

fn convert_nodes() -> Vec<NodeDef> {
    let g = Group::Fields;
    vec![
        node(
            "mesh.of_field@1",
            "Mesh",
            g,
            "Lays triangles over the surface of a body or field, as Convert to Mesh does.",
            vec![
                port("field", T::Field, "The body or field."),
                length(
                    "tolerance",
                    0.1,
                    "How far the triangles may be from the surface, in mm.",
                ),
            ],
            vec![
                mesh_port("The triangles."),
                port("deviation", T::Number, "How far they are from it, in mm."),
            ],
            vec![opt(
                "edges",
                Value::Text("sharp".into()),
                "sharp keeps edges and corners; soft is quicker and rounds them.",
            )],
            of_field,
        ),
        node(
            "mesh.to_solid@1",
            "Solid of a mesh",
            g,
            "Makes a body of a mesh or field, as Convert to Solid does.",
            vec![
                port("geometry", T::Any, "The mesh, field or body."),
                length("tolerance", 0.25, "How far the body may be from it, in mm."),
                port(
                    "faces",
                    T::Integer,
                    "The most faces, if the tolerance allows it.",
                )
                .default(Value::Integer(20_000)),
            ],
            vec![port("body", T::Body, "The body.")],
            vec![opt(
                "exact",
                Value::Bool(true),
                "Give faces of the bodies a field was made from back exactly.",
            )],
            to_solid,
        ),
    ]
}

fn read_nodes() -> Vec<NodeDef> {
    let g = Group::Fields;
    let points = |summary| list("points", T::Point, summary);
    let corners = |summary| list("corners", T::Integer, summary);
    vec![
        node(
            "mesh.sizes@1",
            "Mesh sizes",
            g,
            "Gives the area, the volume and the number of triangles of a mesh.",
            vec![mesh_port("The mesh.")],
            vec![
                port("area", T::Number, "The area, in mm2."),
                port("volume", T::Number, "The volume, in mm3 (nothing for an open mesh)."),
                port("triangles", T::Integer, "How many triangles there are."),
                port("closed", T::Bool, "The mesh has no hole."),
            ],
            vec![],
            sizes,
        ),
        node(
            "mesh.parts@1",
            "Points of a mesh",
            g,
            "Takes a mesh apart into its points and the three point numbers of every triangle.",
            vec![mesh_port("The mesh.")],
            vec![
                points("The points."),
                corners("The numbers of the points of the triangles, three for each."),
            ],
            vec![],
            parts,
        ),
        node(
            "mesh.of_points@1",
            "Mesh of points",
            g,
            "Makes a mesh of points and three point numbers for every triangle, counter-clockwise seen from outside.",
            vec![
                points("The points."),
                corners("The numbers of the points of the triangles, three for each, counted from 0."),
            ],
            vec![mesh_port("The mesh.")],
            vec![],
            made_of_parts,
        ),
        node(
            "mesh.boolean@1",
            "Mesh boolean",
            g,
            "Joins closed meshes, cuts them from each other or keeps what they share.",
            vec![
                mesh_port("The first mesh."),
                list("tools", T::Mesh, "The others, one after the other."),
            ],
            vec![mesh_port("The result.")],
            vec![opt(
                "operation",
                Value::Text("union".into()),
                "union, difference or intersection.",
            )],
            boolean,
        ),
    ]
}

/// The blocks of this file, for the part's registry.
pub fn mesh_nodes() -> Vec<NodeDef> {
    let mut out = convert_nodes();
    out.extend(read_nodes());
    out
}
