// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of the build: solids, sheets, wires, points, meshes and materials.

use super::*;

pub(super) fn bbox(shape_bounds: Option<(DVec3, DVec3)>) -> Value {
    match shape_bounds {
        Some((lo, hi)) => json!({"min": v3(lo), "max": v3(hi)}),
        None => Value::Null,
    }
}

/// The volume of a body from its exact geometry, and whether it is exact
/// (numeric when intersection curves bound it). Only a body of many
/// free-form faces, which would take minutes, is measured on its display
/// mesh, and is not exact either.
fn exact_volume(shape: &Shape) -> (f64, bool) {
    if shape.solid.kind() != Some(BodyKind::Solid) {
        return (shape.mesh.volume(), false);
    }
    kangal_commands::mass::quick_properties(shape)
        .map_or_else(|| (shape.mesh.volume(), false), |p| (p.volume, p.exact))
}

/// A solid result: its volume, area, centre of gravity and counts. A
/// result that is not a solid is given as what it is (a sheet, a wire, or
/// points with their count and no volume): an Artisan graph that publishes
/// points is never a solid of volume 0.
pub fn solid_json(s: &Session, shape: &Shape) -> Value {
    match shape.solid.kind() {
        Some(BodyKind::Sheet) => return sheet_json(s, shape),
        Some(BodyKind::Wire) => return wire_json(s, shape),
        Some(BodyKind::Point) => return points_json(s, shape),
        Some(BodyKind::Solid) | None => {}
    }
    let props = kangal_commands::mass::quick_properties(shape);
    let (volume, exact) = exact_volume(shape);
    // In a product the material comes with the component.
    let doc = &s.cx.doc;
    let material = match doc.product() {
        Some(_) => (s.cx.build.materials.iter())
            .find(|(id, _)| *id == shape.feature)
            .map(|(_, m)| m),
        None => doc.state.materials.of_body(shape.feature),
    };
    json!({
        "feature": feature_name(s, shape.feature),
        "id": shape.feature.0,
        "volume": num(volume),
        "volume_approximate": !exact,
        "surface_area": props.map(|p| num(p.area)),
        "center_of_gravity": props.map(|p| v3(p.centroid)),
        "bbox": bbox(shape.extents()),
        "faces": shape.solid.faces.len(),
        "edges": shape.solid.edges.len(),
        "vertices": shape.solid.vertices.len(),
        "closed": shape.solid.is_closed(),
        // The material it weighs with (its own, else the part's; none:
        // 1000 kg/m3) and its mass in kg.
        "material": material.map(|m| m.name.clone()),
        "mass_kg": props.map(|p| {
            let density = material
                .and_then(|m| m.usable_density())
                .unwrap_or(kangal_core::material::DEFAULT_DENSITY);
            num(p.volume * density * 1e-9)
        }),
        // Graphic properties: the body's own, and the overrides of its faces.
        "graphics": graphics_json(&s.cx.doc.state.graphics.of(shape.feature)),
        "face_graphics": s.cx.doc.state.graphics.faces.iter()
            .filter(|e| shape.resolve(&SubName::Face(e.face)).is_ok())
            .map(|e| json!({
                "face": s.pick_name(&Pick::Face(e.face)),
                "graphics": graphics_json(&e.graphics),
            }))
            .collect::<Vec<_>>(),
    })
}

/// A material with its values and units.
fn material_json(m: &kangal_core::material::Material) -> Value {
    json!({
        "name": m.name,
        "family": format!("{:?}", m.family),
        "density_kg_m3": num(m.density),
        "young_modulus_mpa": num(m.young_modulus),
        "poisson_ratio": num(m.poisson_ratio),
        "thermal_expansion_per_k": m.thermal_expansion,
        "yield_strength_mpa": num(m.yield_strength),
        "color": format!("#{:02X}{:02X}{:02X}", m.color[0], m.color[1], m.color[2]),
    })
}

/// The materials of the document and the user's library.
pub(super) fn materials_json(s: &Session) -> Value {
    let t = &s.cx.doc.state.materials;
    json!({
        "part": t.part.as_ref().map(material_json),
        "bodies": t.bodies.iter().map(|b| json!({
            "body": feature_name(s, b.body),
            "material": material_json(&b.material),
        })).collect::<Vec<_>>(),
        "library": s.cx.library.user().iter().map(material_json).collect::<Vec<_>>(),
        "default_density_kg_m3": kangal_core::material::DEFAULT_DENSITY,
    })
}

/// The name of an implicit body's generator (`tpms_fill:gyroid`).
pub(super) fn generator_name(x: &kangal_core::implicit::ImplicitBody) -> String {
    use kangal_core::implicit::Generator;
    if let Some(pattern) = x.infill_pattern() {
        return format!("infill:{}", pattern.name());
    }
    if let Some(s) = &x.support {
        return format!("supports:{:?}", s.form).to_lowercase();
    }
    match x.generator {
        Generator::Shell => "shell".into(),
        Generator::Offset => "offset".into(),
        Generator::TpmsFill(t) => format!("tpms_fill:{t:?}").to_lowercase(),
        Generator::LatticeFill(l) => format!("lattice_fill:{l:?}").to_lowercase(),
        Generator::Boolean(op) => format!("boolean:{op:?}").to_lowercase(),
        Generator::Graph => "graph".into(),
        Generator::SurfaceTexture(p) => format!("surface_texture:{p:?}").to_lowercase(),
        Generator::VoronoiFill => "voronoi_fill".into(),
        Generator::VoxelGrid => "voxel_grid".into(),
    }
}

pub(super) fn params_object(params: &[kangal_core::implicit::Param]) -> Value {
    Value::Object(
        params
            .iter()
            .map(|p| (p.name.clone(), num(p.value)))
            .collect(),
    )
}

/// What the update made of a Generative Texture feature: its mesh.
pub(super) fn implicit_reading(s: &Session, id: kangal_core::doc::FeatureId, row: &mut Value) {
    if let Some(m) = kangal_core::implicit::made_of(&s.cx.build, id) {
        row["triangles"] = json!(m.mesh.triangles.len());
        row["watertight"] = json!(m.topology.is_watertight());
        row["manifold"] = json!(m.topology.is_manifold());
        row["volume"] = num(m.volume());
        row["cell"] = num(m.cell);
        row["deviation"] = num(m.deviation);
        if let Some(thin) = m.coarse_for {
            row["thinnest_wall"] = num(thin);
            row["warning"] = json!(format!(
                "preview coarser than the walls: cell {} mm, thinnest wall {} mm",
                kangal_core::command::number_text(m.cell, 3),
                kangal_core::command::number_text(thin, 3)
            ));
        }
    }
}

/// What the update made of a Convert to Solid: its faces by kind, the
/// deviation from the texture, whether the face budget held and how long
/// it took.
pub(super) fn solid_conversion_reading(
    s: &Session,
    id: kangal_core::doc::FeatureId,
    row: &mut Value,
) {
    let Some(FeatureKind::SolidConversion(x)) = s.cx.doc.feature(id).map(|f| &f.kind) else {
        return;
    };
    if let Ok(c) = kangal_core::texture_solid::convert(&s.cx.doc, &s.cx.build, x, id) {
        let t = c.by_type;
        row["faces"] = json!(c.body.solid.faces.len());
        row["exact_faces"] = json!(c.report.exact_faces);
        row["facets"] = json!(c.report.planar_faces);
        row["exact_by_type"] = json!({
            "plane": t[0], "cylinder": t[1], "cone": t[2],
            "sphere": t[3], "torus": t[4], "other": t[5],
        });
        row["deviation"] = num(c.report.deviation);
        row["budget_held"] = json!(c.report.budget_held);
        row["mesh_triangles"] = json!(c.triangles);
        row["seconds"] = num(c.seconds);
    } else if let Some(shape) = s.cx.build.shape(id) {
        // Its texture came with the file as a mesh: nothing to measure on.
        row["faces"] = json!(shape.solid.faces.len());
        row["note"] = json!("taken from the file; Compute Again measures it against the texture");
    }
}

/// A mesh result (an imported or baked mesh, an implicit body, a
/// conversion): triangles, whether it is closed, volume and box, and for a
/// Generative Texture feature its generator and parameters.
pub fn mesh_json(s: &Session, shape: &Shape) -> Value {
    let kind = s.cx.doc.feature(shape.feature).map(|f| &f.kind);
    let mut row = json!({
        "feature": feature_name(s, shape.feature),
        "id": shape.feature.0,
        "triangles": shape.mesh.count(),
        "volume": num(shape.mesh.volume()),
        "bbox": bbox(shape.mesh.bounds()),
    });
    match kind {
        Some(FeatureKind::Implicit(x)) => {
            row["kind"] = json!("implicit");
            row["generator"] = json!(generator_name(x));
            row["params"] = params_object(&x.params);
        }
        Some(FeatureKind::MeshConversion(x)) => {
            row["kind"] = json!("mesh_conversion");
            row["params"] = json!({ "Tolerance": num(x.tolerance) });
            row["method"] = json!(format!("{:?}", x.method));
        }
        Some(FeatureKind::Mesh(x)) => {
            row["kind"] = json!("mesh");
            row["closed"] = json!(x.mesh.is_closed());
            row["watertight"] = json!(x.mesh.is_closed());
            row["source"] = json!(x.source);
        }
        Some(FeatureKind::Artisan(a)) if a.gives_texture() => {
            row["kind"] = json!("artisan_texture");
            if let Some(m) = kangal_core::implicit::made_of(&s.cx.build, shape.feature) {
                row["field"] = json!(!m.mesh_only);
            }
        }
        // A Pad, Pocket, Hole, pattern ... on a texture result (I3b): the
        // result it acted on, and whether it is still a field.
        _ if s.cx.doc.on_texture(shape.feature) => {
            row["kind"] = json!("texture_feature");
            if let Some(on) = s.cx.doc.texture_target(shape.feature) {
                row["acts_on"] = json!(feature_name(s, on));
            }
            if let Some(m) = kangal_core::implicit::made_of(&s.cx.build, shape.feature) {
                row["field"] = json!(!m.mesh_only);
            }
        }
        _ => row["kind"] = json!("mesh"),
    }
    implicit_reading(s, shape.feature, &mut row);
    if let Some(w) = row.get("watertight").cloned() {
        row["closed"] = w;
    }
    row
}

/// The shown results of one kind (`solids`, `sheets`, ... of the state).
pub(super) fn shapes_of(s: &Session, kind: BodyKind) -> impl Iterator<Item = &Shape> {
    s.cx.build
        .shapes
        .iter()
        .filter(move |sh| sh.solid.kind() == Some(kind))
}

/// The name of a kind of result: `solid`, `sheet`, `wire`, `points`.
pub fn body_kind_name(kind: BodyKind) -> &'static str {
    match kind {
        BodyKind::Solid => "solid",
        BodyKind::Sheet => "sheet",
        BodyKind::Wire => "wire",
        BodyKind::Point => "points",
    }
}

/// A sheet result: its area, centre of area and boundary length from the
/// exact geometry, its faces and free edges (no volume: a sheet bounds
/// none).
pub fn sheet_json(s: &Session, shape: &Shape) -> Value {
    let props = kangal_core::measure::sheet_properties(&shape.solid);
    let free = shape.solid.free_edges();
    let on = OnSolid::new(s, shape);
    json!({
        "feature": feature_name(s, shape.feature),
        "id": shape.feature.0,
        "area": props.map(|p| num(p.area)),
        "area_approximate": props.is_none_or(|p| !p.exact),
        "center_of_area": props.map(|p| v3(p.centroid)),
        "boundary_length": props.map(|p| num(p.boundary_length)),
        "bbox": bbox(shape.extents()),
        "faces": shape.solid.faces.len(),
        "edges": shape.solid.edges.len(),
        "free_edges": free.len(),
        "vertices": shape.solid.vertices.len(),
        "closed": free.is_empty(),
        "face_names": (0..shape.faces.len())
            .map(|f| on.text(SubRef::Face(f)))
            .collect::<Vec<_>>(),
    })
}

/// A wire result: its length and edges.
pub fn wire_json(s: &Session, shape: &Shape) -> Value {
    let (length, exact) = kangal_core::measure::wire_length(&shape.solid);
    let on = OnSolid::new(s, shape);
    json!({
        "feature": feature_name(s, shape.feature),
        "id": shape.feature.0,
        "length": num(length),
        "length_approximate": !exact,
        "bbox": bbox(shape.extents()),
        "edges": shape.solid.edges.len(),
        "vertices": shape.solid.vertices.len(),
        "edge_names": (0..shape.solid.edges.len())
            .map(|e| on.text(SubRef::Edge(e)))
            .collect::<Vec<_>>(),
    })
}

/// A point result: its points and their count (no volume, area or
/// length: points bound nothing).
pub fn points_json(s: &Session, shape: &Shape) -> Value {
    let on = OnSolid::new(s, shape);
    json!({
        "feature": feature_name(s, shape.feature),
        "id": shape.feature.0,
        "kind": body_kind_name(BodyKind::Point),
        "count": shape.solid.vertices.len(),
        "points": shape.solid.vertices.iter().map(|&p| v3(p)).collect::<Vec<_>>(),
        "vertex_names": (0..shape.solid.vertices.len())
            .map(|v| on.text(SubRef::Vertex(v)))
            .collect::<Vec<_>>(),
    })
}

/// Every geometrical set: its members and whether it is in work
/// (docs/design/features.md §16).
pub(super) fn sets_json(s: &Session) -> Value {
    let doc = &s.cx.doc;
    doc.sets()
        .into_iter()
        .map(|g| {
            json!({
                "name": feature_name(s, g),
                "id": g.0,
                "in_work": doc.in_work_container() == Some(g),
                // The set it is nested in; null: the part.
                "father": doc.father_of(g).map(|f| feature_name(s, f)),
                "hidden": doc.feature(g).is_some_and(|f| f.hidden),
                "members": doc.members(g).iter().map(|&f| feature_name(s, f)).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// What a reference element is in space, as the update resolved it: a
/// point's coordinates, a line's two ends, a plane's origin, axes and
/// normal (docs/design/features.md §16).
pub fn resolved_json(r: &kangal_core::reference::Resolved) -> Value {
    use kangal_core::reference::Resolved;
    let v = |p: DVec3| json!([num(p.x), num(p.y), num(p.z)]);
    match *r {
        Resolved::Point(p) => json!({ "point": v(p) }),
        Resolved::Line { start, end } => json!({
            "start": v(start),
            "end": v(end),
            "length": num(start.distance(end)),
        }),
        Resolved::Plane(p) => json!({
            "origin": v(p.origin),
            "normal": v(p.normal()),
            "x": v(p.x),
            "y": v(p.y),
        }),
        Resolved::Frame { origin, x, y, z } => json!({
            "origin": v(origin),
            "x": v(x),
            "y": v(y),
            "z": v(z),
        }),
    }
}

/// A point stored in a definition.
pub(super) fn arr(p: &[f64; 3]) -> Value {
    json!([num(p[0]), num(p[1]), num(p[2])])
}

/// Where an external reference comes from (in-context.md); `null` once it
/// is isolated.
pub(super) fn link_json(link: &Option<kangal_core::in_context::Link>) -> Value {
    match link {
        Some(l) => json!({
            "product": l.product,
            "instance": l.instance,
            "source": l.source,
            "document": l.document,
            "feature": l.feature.0,
            "element": format!("{:?}", l.element),
            "offer": l.offer.as_ref().map(|o| o.name.clone()),
            "frozen": l.frozen,
            "taken": l.taken,
        }),
        None => Value::Null,
    }
}
