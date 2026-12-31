// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a file must show when opened.

use crate::doc::FeatureKind;
use crate::session::Session;
use kangal_kernel::brep::BodyKind;
use serde_json::{json, Map, Value};

/// What a file must show when opened: feature names and kinds, the number of
/// elements and constraints of every sketch, the solids and their volume (and
/// the sheets, wires and point bodies when there are any).
pub(crate) fn summary(s: &Session) -> Value {
    let kind = |k: &FeatureKind| match k {
        FeatureKind::Plane(_) => "Plane",
        FeatureKind::Body => "Body",
        FeatureKind::Sketch(_) => "Sketch",
        FeatureKind::Pad(_) => "Pad",
        FeatureKind::Pocket(_) => "Pocket",
        FeatureKind::Shaft(_) => "Shaft",
        FeatureKind::Groove(_) => "Groove",
        FeatureKind::Chamfer(_) => "Chamfer",
        FeatureKind::Hole(_) => "Hole",
        FeatureKind::Translation(_) => "Translation",
        FeatureKind::Rotation(_) => "Rotation",
        FeatureKind::Symmetry(_) => "Symmetry",
        FeatureKind::EdgeFillet(_) => "EdgeFillet",
        FeatureKind::Add(_) => "Add",
        FeatureKind::Remove(_) => "Remove",
        FeatureKind::Intersect(_) => "Intersect",
        FeatureKind::Assemble(_) => "Assemble",
        FeatureKind::RectPattern(_) => "RectPattern",
        FeatureKind::CircPattern(_) => "CircPattern",
        FeatureKind::Mirror(_) => "Mirror",
        FeatureKind::GeometricalSet(_) => "GeometricalSet",
        FeatureKind::AxisSystems => "AxisSystems",
        FeatureKind::RefPoint(_) => "RefPoint",
        FeatureKind::RefLine(_) => "RefLine",
        FeatureKind::RefPlane(_) => "RefPlane",
        FeatureKind::AxisSystem(_) => "AxisSystem",
        FeatureKind::Scaling(_) => "Scaling",
        FeatureKind::AxisToAxis(_) => "AxisToAxis",
        FeatureKind::Affinity(_) => "Affinity",
        FeatureKind::UserPattern(_) => "UserPattern",
        FeatureKind::Measure(_) => "Measure",
        FeatureKind::Shell(_) => "Shell",
        FeatureKind::Thickness(_) => "Thickness",
        FeatureKind::DraftAngle(_) => "DraftAngle",
        FeatureKind::Stiffener(_) => "Stiffener",
        FeatureKind::ThreadTap(_) => "ThreadTap",
        FeatureKind::Rib(_) => "Rib",
        FeatureKind::Slot(_) => "Slot",
        FeatureKind::MultiSections(_) => "MultiSections",
        FeatureKind::RemovedMultiSections(_) => "RemovedMultiSections",
        FeatureKind::Extract(_) => "Extract",
        FeatureKind::SurfaceExtrude(_) => "SurfaceExtrude",
        FeatureKind::SurfaceRevolve(_) => "SurfaceRevolve",
        FeatureKind::Circle(_) => "Circle",
        FeatureKind::Polyline(_) => "Polyline",
        FeatureKind::Sphere(_) => "Sphere",
        FeatureKind::Helix(_) => "Helix",
        FeatureKind::Spline(_) => "Spline",
        FeatureKind::Parallel(_) => "Parallel",
        FeatureKind::Sweep(_) => "Sweep",
        FeatureKind::MultiSectionsSurface(_) => "MultiSectionsSurface",
        FeatureKind::Fill(_) => "Fill",
        FeatureKind::Cylinder(_) => "Cylinder",
        FeatureKind::Intersection(_) => "Intersection",
        FeatureKind::Projection(_) => "Projection",
        FeatureKind::Boundary(_) => "Boundary",
        FeatureKind::Join(_) => "Join",
        FeatureKind::Healing(_) => "Healing",
        FeatureKind::Invert(_) => "Invert",
        FeatureKind::Disassemble(_) => "Disassemble",
        FeatureKind::Moved(_) => "Moved",
        FeatureKind::Split(_) => "Split",
        FeatureKind::ThickSurface(_) => "ThickSurface",
        FeatureKind::Layup(_) => "Layup",
        FeatureKind::CloseSurface(_) => "CloseSurface",
        FeatureKind::SurfaceSplit(_) => "SurfaceSplit",
        FeatureKind::Trim(_) => "Trim",
        FeatureKind::DatumSolid(_) => "DatumSolid",
        FeatureKind::Piece(_) => "Piece",
        FeatureKind::MouldHalves(_) => "MouldHalves",
        FeatureKind::DatumShape(_) => "DatumShape",
        FeatureKind::Mesh(_) => "Mesh",
        FeatureKind::Artisan(_) => "Artisan",
        FeatureKind::SmWallOnEdge(_) => "SmWallOnEdge",
        FeatureKind::SmWall(_) => "SmWall",
        FeatureKind::SmCutout(_) => "SmCutout",
        FeatureKind::SmFlange(_) => "SmFlange",
        FeatureKind::SmCorners(_) => "SmCorners",
        FeatureKind::SmOutline(_) => "SmOutline",
        FeatureKind::SmBendFromFlat(_) => "SmBendFromFlat",
        FeatureKind::SmClose(_) => "SmClose",
        FeatureKind::SmRolled(_) => "SmRolled",
        FeatureKind::SmTransition(_) => "SmTransition",
        FeatureKind::SmFromSolid(_) => "SmFromSolid",
        FeatureKind::SmStamp(_) => "SmStamp",
        FeatureKind::SmMark(_) => "SmMark",
        FeatureKind::SheetMetalParameters(_) => "SheetMetalParameters",
        FeatureKind::Rebuild(_) => "Rebuild",
        FeatureKind::ControlPoints(_) => "ControlPoints",
        FeatureKind::MatchCurve(_) => "MatchCurve",
        FeatureKind::MatchSurface(_) => "MatchSurface",
        FeatureKind::Implicit(_) => "Implicit",
        FeatureKind::MeshConversion(_) => "MeshConversion",
        FeatureKind::SolidConversion(_) => "SolidConversion",
        FeatureKind::SurfaceOffset(_) => "SurfaceOffset",
        FeatureKind::Extrapolate(_) => "Extrapolate",
        FeatureKind::Blend(_) => "Blend",
        FeatureKind::SurfaceFillet(_) => "SurfaceFillet",
        FeatureKind::SkinFillet(_) => "SkinFillet",
        FeatureKind::Develop(_) => "Develop",
        FeatureKind::CurveSmooth(_) => "CurveSmooth",
        FeatureKind::TableCurve(_) => "TableCurve",
        FeatureKind::FormFinding(_) => "FormFinding",
        FeatureKind::RemoveFace(_) => "RemoveFace",
        FeatureKind::ReplaceFace(_) => "ReplaceFace",
        FeatureKind::MoveFace(_) => "MoveFace",
        FeatureKind::UnionTrim(_) => "UnionTrim",
        FeatureKind::RemoveLump(_) => "RemoveLump",
        FeatureKind::SolidCombine(_) => "SolidCombine",
        FeatureKind::CurveOffset3D(_) => "CurveOffset3D",
        FeatureKind::Combine(_) => "Combine",
        FeatureKind::ReflectLine(_) => "ReflectLine",
        FeatureKind::Spine(_) => "Spine",
        FeatureKind::IsoCurve(_) => "IsoCurve",
        FeatureKind::Spiral(_) => "Spiral",
        FeatureKind::Law(_) => "Law",
        FeatureKind::SurfaceCheck(_) => "SurfaceCheck",
        FeatureKind::PointRepetition(_) => "PointRepetition",
        FeatureKind::ConnectCurve(_) => "ConnectCurve",
        FeatureKind::Network(_) => "Network",
        FeatureKind::Corner(_) => "Corner",
        FeatureKind::Deform(_) => "Deform",
        FeatureKind::Near(_) => "Near",
        FeatureKind::Untrim(_) => "Untrim",
        FeatureKind::SurfacePattern(_) => "SurfacePattern",
        FeatureKind::Extremum(_) => "Extremum",
        FeatureKind::ExtremumPolar(_) => "ExtremumPolar",
        FeatureKind::SewSurface(_) => "SewSurface",
        FeatureKind::TritangentFillet(_) => "TritangentFillet",
        FeatureKind::FaceFillet(_) => "FaceFillet",
        FeatureKind::BladedWheel(_) => "BladedWheel",
        FeatureKind::Volute(_) => "Volute",
        FeatureKind::MouldHoles(_) => "MouldHoles",
        FeatureKind::Lens(_) => "Lens",
        FeatureKind::StandardPart(_) => "StandardPart",
        FeatureKind::Frame(_) => "Frame",
        FeatureKind::CableBundle(_) => "CableBundle",
        FeatureKind::PipeRun(_) => "PipeRun",
        FeatureKind::Hose(_) => "Hose",
        FeatureKind::CageSkin(_) => "CageSkin",
        // new-tool: summary kind
    };
    let (mut elements, mut constraints) = (Map::new(), Map::new());
    for f in &s.cx.doc.state.features {
        if let FeatureKind::Sketch(sketch) = &f.kind {
            elements.insert(f.name.clone(), sketch.elements.len().into());
            constraints.insert(f.name.clone(), sketch.constraints.len().into());
        }
    }
    let graphics = &s.cx.doc.state.graphics;
    let shapes_of = |kind: BodyKind| {
        s.cx.build
            .shapes
            .iter()
            .filter(move |b| b.solid.kind() == Some(kind))
    };
    let mut summary = json!({
        "name": s.cx.doc.state.name,
        "features": s.cx.doc.state.features.iter().map(|f| json!([f.name, kind(&f.kind)])).collect::<Vec<_>>(),
        "sketch_elements": elements,
        "constraints": constraints,
        "solids": shapes_of(BodyKind::Solid).count(),
        "volume": shapes_of(BodyKind::Solid).map(|b| b.mesh.volume()).sum::<f64>(),
    });
    // Results that are not solids, listed only when there are any.
    for (key, kind) in [
        ("sheets", BodyKind::Sheet),
        ("wires", BodyKind::Wire),
        ("points", BodyKind::Point),
    ] {
        let n = shapes_of(kind).count();
        if n > 0 {
            summary[key] = n.into();
        }
    }
    // Graphic properties, listed only when there are any.
    if !graphics.is_empty() {
        summary["graphics"] = json!({
            "features": graphics.features.len(),
            "faces": graphics.faces.len(),
        });
    }
    // Notes of the update, listed only when there are any.
    let named = |id| s.cx.doc.feature(id).map(|f| f.name.as_str());
    let notes: Vec<_> = (s.cx.build.errors.iter())
        .map(|(id, key)| json!([named(*id), key]))
        .collect();
    if !notes.is_empty() {
        summary["warnings"] = json!(notes);
    }
    // Tree state, listed only when there is any.
    let deactivated: Vec<&str> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.deactivated)
            .map(|f| f.name.as_str())
            .collect();
    if !deactivated.is_empty() {
        summary["deactivated"] = json!(deactivated);
    }
    if let Some(f) =
        s.cx.doc
            .in_work_feature()
            .and_then(|id| s.cx.doc.feature(id))
    {
        summary["in_work_feature"] = json!(f.name);
    }
    // Parameters and relations, listed only when there are any.
    let params = &s.cx.doc.state.parameters;
    if !params.is_empty() {
        summary["parameters"] = json!({
            "user": params.user.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            "relations": params.relations.len(),
        });
        for (key, n) in [
            ("tables", params.tables.len()),
            ("rules", params.rules.len()),
            ("checks", params.checks.len()),
        ] {
            if n > 0 {
                summary["parameters"][key] = json!(n);
            }
        }
    }
    summary
}
