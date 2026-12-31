// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names of workbenches, features, references, sub-elements and selected
//! items, as text and JSON.

use super::*;

// ---- names -----------------------------------------------------------------------

pub fn workbench_key(w: WorkbenchId) -> &'static str {
    match w {
        WorkbenchId::PartDesign => "part_design",
        WorkbenchId::Sketcher => "sketcher",
        WorkbenchId::Assembly => "assembly_design",
        WorkbenchId::Drafting => "drafting",
        WorkbenchId::Analysis => "analysis",
        WorkbenchId::DesignGraph => "design_graph",
    }
}

pub fn feature_name(s: &Session, id: FeatureId) -> String {
    let own = s.cx.doc.feature(id).map(|f| f.name.clone());
    own.or_else(|| shown_name(s, id))
        .unwrap_or_else(|| numbered(id))
}

/// The name of what is no feature of the open document: a component, a
/// constraint or a joint of a product, a thing of a drawing, a row of an
/// analysis, a solid of
/// another document or a feature of the analysed part.
fn shown_name(s: &Session, id: FeatureId) -> Option<String> {
    use kangal_core::product;
    if s.is_drawing() {
        return s.drawing_item_name(id);
    }
    if let Some(p) = s.cx.doc.product() {
        if product::is_root_item(id) {
            return Some(s.cx.doc.state.name.clone());
        }
        if let Some(k) = product::constraint_of(id) {
            let mut kinematic = p.mechanisms.iter().flat_map(|m| {
                let joints = m.joints.iter().map(|j| (j.id, &j.name));
                std::iter::once((m.id, &m.name)).chain(joints)
            });
            let constraint = p.constraint(k).map(|c| &c.name);
            if let Some((_, name)) = p.look(k) {
                return Some(name.to_owned());
            }
            let name = constraint
                .or_else(|| p.cut(k).map(|c| &c.name))
                .or_else(|| p.seam(k).map(|w| &w.name))
                .or_else(|| Some(kinematic.find(|(i, _)| *i == k)?.1));
            let row = || p.feature_of(k).map(|f| f.name().to_owned());
            return name.cloned().or_else(row);
        }
        // The component itself; its other solids are told apart below.
        let component = product::component_at(p, id);
        if let Some(c) = component.filter(|c| product::view_id(c.id, 0) == id) {
            return Some(c.instance.clone());
        }
    }
    if let Some(a) = s.cx.doc.analysis() {
        if let Some(name) = kangal_core::analysis::item_of(id).and_then(|i| a.name_of(i)) {
            return Some(name.to_owned());
        }
    }
    let on = s.names_on(id);
    match on.solid() {
        "" => on.feature(id).map(str::to_owned),
        solid => Some(solid.to_owned()),
    }
}

pub fn kind_name(kind: &FeatureKind) -> &'static str {
    match kind {
        FeatureKind::Plane(_) => "plane",
        FeatureKind::Body => "body",
        FeatureKind::Sketch(_) => "sketch",
        FeatureKind::Pad(_) => "pad",
        FeatureKind::Pocket(_) => "pocket",
        FeatureKind::Shaft(_) => "shaft",
        FeatureKind::Groove(_) => "groove",
        FeatureKind::Chamfer(_) => "chamfer",
        FeatureKind::Hole(_) => "hole",
        FeatureKind::Translation(_) => "translation",
        FeatureKind::Rotation(_) => "rotation",
        FeatureKind::Symmetry(_) => "symmetry",
        FeatureKind::EdgeFillet(_) => "edge_fillet",
        FeatureKind::Add(_) => "add",
        FeatureKind::Remove(_) => "remove",
        FeatureKind::Intersect(_) => "intersect",
        FeatureKind::Assemble(_) => "assemble",
        FeatureKind::RectPattern(_) => "rect_pattern",
        FeatureKind::CircPattern(_) => "circ_pattern",
        FeatureKind::Mirror(_) => "mirror",
        FeatureKind::GeometricalSet(_) => "geometrical_set",
        FeatureKind::AxisSystems => "axis_systems",
        FeatureKind::RefPoint(_) => "ref_point",
        FeatureKind::RefLine(_) => "ref_line",
        FeatureKind::RefPlane(_) => "ref_plane",
        FeatureKind::AxisSystem(_) => "axis_system",
        FeatureKind::Scaling(_) => "scaling",
        FeatureKind::AxisToAxis(_) => "axis_to_axis",
        FeatureKind::Affinity(_) => "affinity",
        FeatureKind::UserPattern(_) => "user_pattern",
        FeatureKind::Measure(_) => "measure",
        FeatureKind::Shell(_) => "shell",
        FeatureKind::Thickness(_) => "thickness",
        FeatureKind::DraftAngle(_) => "draft_angle",
        FeatureKind::Stiffener(_) => "stiffener",
        FeatureKind::ThreadTap(_) => "thread_tap",
        FeatureKind::Rib(_) => "rib",
        FeatureKind::Slot(_) => "slot",
        FeatureKind::MultiSections(_) => "multi_sections",
        FeatureKind::RemovedMultiSections(_) => "removed_multi_sections",
        FeatureKind::Extract(_) => "extract",
        FeatureKind::SurfaceExtrude(_) => "surface_extrude",
        FeatureKind::SurfaceRevolve(_) => "surface_revolve",
        FeatureKind::Circle(_) => "circle",
        FeatureKind::Polyline(_) => "polyline",
        FeatureKind::Sphere(_) => "sphere",
        FeatureKind::Helix(_) => "helix",
        FeatureKind::Spline(_) => "spline",
        FeatureKind::Parallel(_) => "parallel",
        FeatureKind::Sweep(_) => "sweep",
        FeatureKind::MultiSectionsSurface(_) => "multi_sections_surface",
        FeatureKind::Fill(_) => "fill",
        FeatureKind::Cylinder(_) => "cylinder",
        FeatureKind::Intersection(_) => "intersection",
        FeatureKind::Projection(_) => "projection",
        FeatureKind::Boundary(_) => "boundary",
        FeatureKind::Join(_) => "join",
        FeatureKind::Healing(_) => "healing",
        FeatureKind::Invert(_) => "invert",
        FeatureKind::Disassemble(_) => "disassemble",
        FeatureKind::Moved(_) => "moved",
        FeatureKind::Split(_) => "pd_split",
        FeatureKind::ThickSurface(_) => "pd_thick_surface",
        FeatureKind::Layup(_) => "cmp_layup",
        FeatureKind::CloseSurface(_) => "pd_close_surface",
        FeatureKind::SurfaceSplit(_) => "gsd_split",
        FeatureKind::Trim(_) => "gsd_trim",
        FeatureKind::DatumSolid(_) => "datum_solid",
        FeatureKind::Piece(_) => "piece",
        FeatureKind::MouldHalves(_) => "mould_halves",
        FeatureKind::DatumShape(_) => "datum_shape",
        FeatureKind::Mesh(_) => "mesh",
        FeatureKind::Artisan(_) => "artisan",
        FeatureKind::SmWallOnEdge(_) => "sm_wall_on_edge",
        FeatureKind::SmWall(_) => "sm_wall",
        FeatureKind::SmCutout(_) => "sm_cutout",
        FeatureKind::SmFlange(x) => match x.shape {
            kangal_core::doc::SmFlangeShape::Flange => "sm_flange",
            kangal_core::doc::SmFlangeShape::Hem => "sm_hem",
            kangal_core::doc::SmFlangeShape::TearDrop => "sm_tear_drop",
        },
        FeatureKind::SmBendFromFlat(x) if x.step.is_some() => "sm_joggle",
        FeatureKind::SmBendFromFlat(_) => "sm_bend_from_flat",
        FeatureKind::SmCorners(_) => "sm_corners",
        FeatureKind::SmClose(_) => "sm_close",
        FeatureKind::SmRolled(_) => "sm_rolled",
        FeatureKind::SmTransition(_) => "sm_transition",
        FeatureKind::SmFromSolid(_) => "sm_from_solid",
        FeatureKind::SmStamp(_) => "sm_stamp",
        FeatureKind::SmMark(_) => "sm_mark",
        FeatureKind::SmOutline(_) => "sm_outline",
        FeatureKind::SheetMetalParameters(_) => "sheet_metal_parameters",
        FeatureKind::Rebuild(_) => "ff_rebuild",
        FeatureKind::ControlPoints(_) => "ff_control_points",
        FeatureKind::MatchCurve(_) => "ff_match_curve",
        FeatureKind::MatchSurface(_) => "ff_match_surface",
        FeatureKind::Implicit(x) if x.support.is_some() => "make_supports",
        FeatureKind::Implicit(x) => match x.generator {
            kangal_core::implicit::Generator::Shell | kangal_core::implicit::Generator::Offset => {
                "gt_shell_field"
            }
            kangal_core::implicit::Generator::TpmsFill(_) => "gt_tpms_fill",
            kangal_core::implicit::Generator::LatticeFill(_) => "gt_lattice_fill",
            kangal_core::implicit::Generator::Boolean(_) => "gt_field_boolean",
            kangal_core::implicit::Generator::Graph if x.infill_pattern().is_some() => "gt_infill",
            kangal_core::implicit::Generator::Graph => "gt_graph",
            kangal_core::implicit::Generator::SurfaceTexture(
                kangal_core::implicit::SurfacePattern::Image,
            ) => "gt_image_texture",
            kangal_core::implicit::Generator::SurfaceTexture(_) => "gt_surface_texture",
            kangal_core::implicit::Generator::VoronoiFill => "gt_voronoi_fill",
            kangal_core::implicit::Generator::VoxelGrid => "gt_voxel_grid",
        },
        FeatureKind::MeshConversion(_) => "gt_convert_mesh",
        FeatureKind::SolidConversion(_) => "gt_convert_solid",
        FeatureKind::SurfaceOffset(_) => "offset",
        FeatureKind::Extrapolate(_) => "extrapolate",
        FeatureKind::Blend(_) => "blend",
        FeatureKind::SurfaceFillet(_) => "surface_fillet",
        FeatureKind::SkinFillet(_) => "surface_edge_fillet",
        FeatureKind::Develop(_) => "develop",
        FeatureKind::CurveSmooth(_) => "curve_smooth",
        FeatureKind::TableCurve(_) => "table_curve",
        FeatureKind::FormFinding(_) => "form_finding",
        FeatureKind::RemoveFace(_) => "remove_face",
        FeatureKind::ReplaceFace(_) => "replace_face",
        FeatureKind::MoveFace(_) => "move_face",
        FeatureKind::UnionTrim(_) => "union_trim",
        FeatureKind::RemoveLump(_) => "remove_lump",
        FeatureKind::SolidCombine(_) => "solid_combine",
        FeatureKind::CurveOffset3D(_) => "curve_offset_3d",
        FeatureKind::Combine(_) => "combine",
        FeatureKind::ReflectLine(_) => "reflect_line",
        FeatureKind::Spine(_) => "spine",
        FeatureKind::IsoCurve(_) => "isoparametric",
        FeatureKind::Spiral(_) => "spiral",
        FeatureKind::Law(_) => "law",
        FeatureKind::SurfaceCheck(_) => "surface_check",
        FeatureKind::PointRepetition(_) => "points_repetition",
        FeatureKind::ConnectCurve(_) => "connect_curve",
        FeatureKind::Network(_) => "network",
        FeatureKind::Corner(_) => "corner",
        FeatureKind::Deform(_) => "deform",
        FeatureKind::Near(_) => "near",
        FeatureKind::Untrim(_) => "untrim",
        FeatureKind::SurfacePattern(_) => "surface_pattern",
        FeatureKind::Extremum(_) => "extremum",
        FeatureKind::ExtremumPolar(_) => "extremum_polar",
        FeatureKind::SewSurface(_) => "sew_surface",
        FeatureKind::TritangentFillet(_) => "tritangent_fillet",
        FeatureKind::FaceFillet(_) => "face_fillet",
        FeatureKind::BladedWheel(_) => "bladed_wheel",
        FeatureKind::Volute(_) => "volute",
        FeatureKind::MouldHoles(_) => "mould_holes",
        FeatureKind::Lens(_) => "lens",
        FeatureKind::StandardPart(_) => "standard_part",
        FeatureKind::Frame(_) => "frame",
        FeatureKind::CableBundle(_) => "cable_bundle",
        FeatureKind::PipeRun(_) => "pipe_run",
        FeatureKind::Hose(_) => "hose",
        FeatureKind::CageSkin(_) => "cage_skin",
        // new-tool: kind name
    }
}

/// The kept measures (C9): name, mode, the measured references and the
/// readings as the dialog rows give them (a failed one is listed under
/// `failed_features` instead).
pub(super) fn kept_measures_json(s: &Session) -> Value {
    s.kept_measures()
        .iter()
        .map(|(id, report)| {
            let mode = match s.cx.doc.feature(*id).map(|f| &f.kind) {
                Some(FeatureKind::Measure(def)) => match def.mode {
                    kangal_core::measure::MeasureMode::Item => "item",
                    kangal_core::measure::MeasureMode::Between => "between",
                },
                _ => "",
            };
            json!({
                "name": feature_name(s, *id),
                "mode": mode,
                "readings": report.rows.iter().map(|f| field_json(s, f)).collect::<Vec<_>>(),
            })
        })
        .collect()
}

pub fn role_name(role: ElementRole) -> &'static str {
    match role {
        ElementRole::Standard => "standard",
        ElementRole::Construction => "construction",
        ElementRole::Axis => "axis",
    }
}

/// The name of a part in tool arguments and results (`point_<k>` for a
/// spline's interpolation point `k`).
pub fn part_name(part: Part) -> String {
    match part {
        Part::Start => "start".into(),
        Part::End => "end".into(),
        Part::Center => "center".into(),
        Part::Curve => "curve".into(),
        Part::Through(k) => format!("point_{k}"),
        Part::Handle(k) => format!("handle_{k}"),
        Part::FarSide => "far_side".into(),
    }
}

/// The readable name of sketch geometry (`Line.3`, `Line.3 (end)`, `H Axis`).
pub fn ref_name(s: &Session, r: Ref) -> String {
    s.pick_name(&Pick::Sketch(r))
}

/// A dimension's value as the user sees it: degrees for angles, mm otherwise.
pub fn shown_value(kind: &ConstraintKind) -> Option<(f64, &'static str)> {
    let v = kind.value()?;
    Some(match kind {
        ConstraintKind::Angle { .. }
        | ConstraintKind::ArcAngle { .. }
        | ConstraintKind::Pattern { .. } => (v.to_degrees(), "deg"),
        _ => (v, "mm"),
    })
}

/// The topological name of a face, edge or vertex as text, each face with
/// the feature that made it: `Face(Pad.1:Side.2)`,
/// `Edge(Pad.1:EndCap.1,Pad.1:Side.2)` ([`kangal_core::naming::sub_text`]).
/// `on` is the solid it lies on, or a feature of that: the faces are named
/// in the words of its part.
pub fn sub_text(s: &Session, on: FeatureId, name: &SubName) -> String {
    sub_text_in(s, on, None, name)
}

/// [`sub_text`] with the faces `owner` made written without their feature
/// (`Face(Side.2)` asked of Pad.1): the short form names had before T14-p,
/// which an agent may still give.
pub fn sub_text_short(s: &Session, owner: FeatureId, name: &SubName) -> String {
    sub_text_in(s, owner, Some(owner), name)
}

fn sub_text_in(s: &Session, on: FeatureId, owner: Option<FeatureId>, name: &SubName) -> String {
    let names = s.names_on(on);
    let feature = |id| names.feature(id).map(str::to_owned);
    kangal_core::naming::sub_text(name, owner, &|id| {
        feature(id).unwrap_or_else(|| feature_name(s, id))
    })
}

/// A face, edge or vertex as the dialogs name it (`Pad.1 Edge.2`, audit
/// T12-g): the feature that made it (the newest feature among its faces)
/// and its number in the body's solid, 1-based, so `Edge.2` is list_subs
/// index 1. The same text as `Session::pick_name` gives a selection box;
/// for many of one solid see [`OnSolid`].
pub fn sub_display(s: &Session, shape: &Shape, sub: SubRef) -> String {
    let owner = shape.owner(&shape.name_of(sub));
    s.names_on(shape.feature).sub(owner, sub)
}

/// A selected or picked object, for an agent.
pub fn item_json(s: &Session, item: &SelItem) -> Value {
    match item {
        SelItem::Feature(id) => {
            json!({"type": "feature", "id": id.0, "name": feature_name(s, *id)})
        }
        SelItem::Sub { feature, name } => {
            let kind = match name {
                SubName::Face(_) => "face",
                SubName::Edge(_) => "edge",
                SubName::Vertex(_) => "vertex",
            };
            let resolved =
                s.cx.build
                    .shape(*feature)
                    .and_then(|shape| Some((shape, shape.resolve(name).ok()?)));
            let index = resolved.map(|(_, r)| match r {
                SubRef::Face(i) | SubRef::Edge(i) | SubRef::Vertex(i) => i,
            });
            json!({
                "type": kind,
                "feature": feature_name(s, *feature),
                // The standalone body whose solid shows it.
                "body": feature_name(s, s.cx.build.home(*feature)),
                "name": sub_text(s, *feature, name),
                "index": index,
                // As the dialogs show it (audit T12-g).
                "display": resolved.map(|(shape, r)| sub_display(s, shape, r)),
            })
        }
        SelItem::Element { id, .. } => {
            json!({"type": "element", "id": id.0, "name": ref_name(s, Ref::curve(*id))})
        }
        SelItem::Point { at, .. } => json!({
            "type": "point",
            "element": at.element().map(|e| e.0),
            "part": match at.geom {
                Geom::Element(_) => part_name(at.part),
                Geom::Origin => "origin".into(),
                Geom::HAxis => "h_axis".into(),
                Geom::VAxis => "v_axis".into(),
            },
            "name": ref_name(s, *at),
        }),
        SelItem::Constraint { sketch, id } => {
            let name =
                s.cx.doc
                    .sketch(*sketch)
                    .and_then(|sk| sk.constraint(*id))
                    .map_or_else(|| format!("Constraint.{}", id.0), |c| c.name());
            json!({"type": "constraint", "id": id.0, "name": name})
        }
        SelItem::Frame(frame) => json!({
            "type": "frame",
            "system": frame.system.map(|id| feature_name(s, id)),
            "part": frame.part.code(),
            "name": s.frame_name(frame),
        }),
    }
}

pub(super) fn item_text(s: &Session, item: &SelItem) -> String {
    let v = item_json(s, item);
    let name = v["name"].as_str().unwrap_or("?");
    match item {
        // `Pad.1/Face(EndCap.1)`: the feature in front, so its own faces
        // are written without it.
        SelItem::Sub { feature, name } => format!(
            "{}/{}",
            v["feature"].as_str().unwrap_or("?"),
            sub_text_short(s, *feature, name)
        ),
        _ => name.to_owned(),
    }
}

// ---- pieces of state -------------------------------------------------------------

pub(crate) fn filter_name(f: SelFilter) -> &'static str {
    match f {
        SelFilter::Plane => "plane or planar face",
        SelFilter::SketchSupport => "plane, planar face or sketch",
        SelFilter::PlaneOrCircle => {
            "plane or face, planar or curved (click / click_sub_at; on a curved face the hole is normal to it at the point), or a circular edge (click_sub) to make the hole concentric to it, or straight edges, lines or a point (click_sub / click) that place the hole by constraints, or a sketch of points or circles (click): a hole at each"
        }
        SelFilter::Sketch => "sketch",
        SelFilter::Profile => {
            "profile: a sketch (click), a planar face (click_sub), or a planar curve or face of a surface workbench (click)"
        }
        SelFilter::ProfileOutline => {
            "outline of the profile sketch, by one of its curves (click_element with sketch); picked again it leaves"
        }
        SelFilter::Selectable => {
            "any feature or component, face, edge or vertex (click / click_sub / select_trapped)"
        }
        SelFilter::Positions => {
            "positions: a sketch, a reference point, or an Artisan graph that publishes points (click it)"
        }
        SelFilter::SketchGeometry => "sketch curve or point",
        SelFilter::SketchLine => {
            "line of the profile sketch (click_element with sketch), a reference line (click), an axis of an axis system (click_frame), or a straight edge or cylindrical face of the body (click_sub)"
        }
        SelFilter::Body => "body (or one of its faces, edges, vertices)",
        SelFilter::Geometry => "face, edge, vertex or plane",
        SelFilter::MeasureGeometry => {
            "face, edge, vertex or plane (click_sub / click), or an element of a sketch shown (click_element with sketch)"
        }
        SelFilter::Measurable => {
            "face, edge, vertex, plane or body (click_sub / click), or an element of a sketch shown (click_element with sketch)"
        }
        SelFilter::EdgeOrFace => {
            "edge or face of a body (click_sub; a selected one again removes it)"
        }
        SelFilter::Face => "face of a body (click_sub; a selected one again removes it)",
        SelFilter::FaceOrBody => {
            "face of a body (click_sub; a selected one again removes it), or a body in the tree for all of it"
        }
        SelFilter::Edge => "edge of a body (click_sub; a selected one again removes it)",
        SelFilter::Direction => {
            "plane, planar face, straight edge or sketch line (click_element with sketch)"
        }
        SelFilter::Axis => {
            "straight edge, cylindrical or conical face, or sketch line (click_element with sketch)"
        }
        SelFilter::SymmetryElement => {
            "plane, planar face, vertex, straight edge, sketch line or sketch point"
        }
        SelFilter::RotationElement => {
            "point (a reference point, vertex or sketch point), straight edge or line, or plane or planar face"
        }
        SelFilter::AxisSystem => {
            "axis system (click it in the tree, or click_frame its origin, an axis or a plane; the part origin's arrows stand for the part axes)"
        }
        SelFilter::ScalingReference => {
            "point (a reference point, a vertex, a sketch point, an axis system's origin: click_frame) or plane (a plane, a planar face, an axis system's plane)"
        }
        SelFilter::AsmElement => {
            "face, edge or vertex of a component (click_sub it): planar, cylindrical, conical or spherical face, straight or circular edge, vertex"
        }
        SelFilter::AsmEdge => "edge of a component, of any curve (click_sub it)",
        SelFilter::AsmConstraint => {
            "assembly constraint (click it with its id from list_constraints)"
        }
        SelFilter::DrawingView => "view of the drawing (click_feature with its name or id from get_state's drawing)",
        SelFilter::DrawingSheet => "sheet of the drawing (click_feature with its name or id from get_state's drawing)",
        SelFilter::DrawingDimension => "dimension of a drawing view (click_feature with its id from get_state's drawing)",
        SelFilter::DrawingNote => {
            "annotation, tolerance frame or datum of a drawing (click_feature with its id from get_state's drawing)"
        }
        SelFilter::DrawingReference => {
            "plane or planar face of a part or product: make that document active and click it; the drawing takes it"
        }
        SelFilter::Component => {
            "component of the product (click with its id from list_components, or click_sub a face of it)"
        }
        SelFilter::BodyNode => {
            "body (click it in the tree, a feature of it, or click_sub a face of its solid)"
        }
        SelFilter::TreeNode => {
            "feature or body in the tree (click it, or click_sub a face it made)"
        }
        SelFilter::PatternObject => {
            "feature to copy (click it in the tree, or click_sub a face it made; again removes it), or the body for its current solid"
        }
        SelFilter::RefPoint => {
            "point: a reference point (click it), a vertex (click_sub) or a sketch point (click_element with sketch)"
        }
        SelFilter::RefCurve => {
            "curve: a reference line (click it), a straight or circular edge (click_sub), a sketch line, circle or arc (click_element with sketch), or a sketch of one curve (click it)"
        }
        SelFilter::RefCenter => {
            "circular edge, cylindrical or spherical face (click_sub), or a sketch circle or arc (click_element with sketch)"
        }
        SelFilter::RefLine => {
            "straight line: a reference line (click it), a straight edge or the axis of a cylindrical face (click_sub), or a sketch line (click_element with sketch)"
        }
        SelFilter::RefAxis => {
            "point or straight line: a reference point or line (click it), a vertex, a straight edge or a cylindrical face for its axis (click_sub), or a sketch point or line (click_element with sketch)"
        }
        SelFilter::RefSurface => {
            "surface: a planar, cylindrical, conical, spherical or toroidal face of a solid (click_sub), or a reference or origin plane (click it)"
        }
        SelFilter::AnySurface => {
            "surface: any face of a solid or a sheet (click_sub), or a reference or origin plane (click it)"
        }
        SelFilter::RefTouched => {
            "circle or point: a circular edge or a vertex (click_sub), a reference point (click it), or a sketch circle, arc or point (click_element with sketch)"
        }
        SelFilter::Project3d => {
            "elements to project: an edge, vertex or face of a solid (click_sub; a face gives its edges; again removes it), a reference point or line, or another sketch (click it), or one element of another sketch (click_element with sketch)"
        }
        SelFilter::Intersect3d => {
            "elements to intersect: a face or edge of a solid (click_sub; again removes it), a reference line, reference plane, origin plane or another sketch (click it), or one element of another sketch (click_element with sketch)"
        }
        SelFilter::Course => {
            "direction or curve: a plane or reference line (click it), a planar face or straight edge (click_sub), a sketch line (click_element with sketch); or a curve to go along: a sketch or curve feature (click it), a curved edge (click_sub)"
        }
        SelFilter::CenterCurve => {
            "center curve: a sketch (click it), a curve of a sketch shown (click_element with sketch; its chain), or an edge of a solid (click_sub; its tangent chain)"
        }
        SelFilter::Wireframe | SelFilter::WireframeElement => {
            "an element: a plane, reference element, sketch, body or surface/curve/point feature (click it), a face, edge or vertex (click_sub), a sketch element (click_element with sketch); point boxes want one point, support boxes a plane or planar face; list boxes take several (again removes one)"
        }
        SelFilter::Section => {
            "section: a sketch or a closed planar curve (click it), or a planar face of a solid (click_sub; its outer boundary); a listed one again removes it"
        }
        SelFilter::SketchGeometryOrEdge => {
            "sketch curve (click_element), or an edge of a solid (click_sub; it is projected into the sketch and offset; again removes it)"
        }
    }
}
