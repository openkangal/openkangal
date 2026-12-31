// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of tree operations, reference elements and projections.

use super::*;

// ---- Tree operations ---------------------------------------------------

pub(super) fn tree_feature(s: &Session, name: &str) -> kangal_core::doc::FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// The Reorder dialog with both boxes filled: Pocket.2 after Pad.1.
#[test]
fn reorder_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    s.run("fit_all");
    let (p2, pad) = (tree_feature(s, "Pocket.2"), tree_feature(s, "Pad.1"));
    s.click(p2, false);
    assert!(s.run("reorder"));
    s.click(pad, false);
    assert_eq!(s.active_id(), Some("reorder"));
    h.run_steps(60);
    snap(&mut h, "reorder_dialog");
}

/// The tree with Pocket.1 deactivated (struck through) and the In Work
/// Object on Pocket.2, the middle of PartBody: Pocket.3 after it greyed.
#[test]
fn tree_with_deactivated_feature() {
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    super::shaft_tests::profile_sketch(s, [18.0, 14.0, 22.0, 18.0], false);
    s.run("pocket");
    s.set_field("f_length", kangal_core::command::FieldValue::Length(4.0));
    s.ok();
    s.click_empty();
    let f = tree_feature(s, "Pocket.1");
    s.click(f, false);
    assert!(s.run("deactivate"));
    s.click_empty();
    let f = tree_feature(s, "Pocket.2");
    s.click(f, false);
    assert!(s.run("define_in_work_object"));
    s.click_empty();
    s.run("fit_all");
    assert_eq!(s.cx.build.not_applied.len(), 2, "Pocket.3 and its sketch");
    h.run_steps(60);
    snap(&mut h, "tree_with_deactivated_feature");
}

/// The Parents/Children window on Sketch.2: the xy plane on the left,
/// Pocket.1 on the right.
#[test]
fn parents_children_window() {
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    s.run("fit_all");
    let f = tree_feature(s, "Sketch.2");
    s.click(f, false);
    assert!(s.run("parents_children"));
    h.run_steps(60);
    snap(&mut h, "parents_children_window");
}

/// The Delete dialog of a sketch a pocket uses: the child listed and
/// "Delete all children" on.
#[test]
fn delete_with_children_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    s.run("fit_all");
    let f = tree_feature(s, "Sketch.2");
    s.click(f, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    h.run_steps(60);
    snap(&mut h, "delete_with_children_dialog");
}

/// Options > Origin display set to Both: the three arrows with their
/// letters and the three plane squares, in the isometric view.
#[test]
fn origin_axis_and_planes_both() {
    use kangal_core::options::{Options, OriginDisplay};
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    let mut options = Options::default();
    options.origin_display = OriginDisplay::Both;
    s.set_options(options);
    s.run("view_iso");
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "origin_axis_and_planes_both");
}

/// The tree with one feature of every kind (the features after the pocket
/// are added to the document only, so they are not built: the picture is
/// about the tree), one failed, one deactivated, one hidden, one not applied.
#[test]
fn tree_icons_all_kinds() {
    use kangal_core::doc::{
        BodyOperation, Chamfer, CircPattern, EdgeFillet, FeatureKind, Hole, Mirror, RectPattern,
        Reference, Revolution, Rotation, Symmetry, Translation,
    };
    use kangal_core::sketch::ElementId;
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1280.0, 1000.0));
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    let xy = s.cx.doc.state.features[0].id;
    let sketch = tree_feature(s, "Sketch.2");
    let part_body =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::Body))
            .expect("PartBody")
            .id;
    let others: Vec<_> = (0..4).map(|_| s.cx.doc.add_body()).collect();
    let doc = &mut s.cx.doc;
    let plane = Reference::Plane(xy);
    let mut add = |name: &str, kind: FeatureKind| doc.add_to(Some(part_body), name, kind);
    add(
        "Shaft",
        FeatureKind::Shaft(Revolution::new(sketch, ElementId(1))),
    );
    let groove = add(
        "Groove",
        FeatureKind::Groove(Revolution::new(sketch, ElementId(1))),
    );
    add("Hole", FeatureKind::Hole(Hole::new(sketch)));
    add("Chamfer", FeatureKind::Chamfer(Chamfer::new(Vec::new())));
    let fillet = add(
        "EdgeFillet",
        FeatureKind::EdgeFillet(EdgeFillet::new(Vec::new())),
    );
    let translation = Translation {
        mode: Default::default(),
        direction: Some(plane.clone()),
        distance: 10.0,
        vector: Default::default(),
        points: Vec::new(),
    };
    add("Translation", FeatureKind::Translation(translation));
    let rotation = Rotation {
        mode: Default::default(),
        axis: Some(plane.clone()),
        angle: 1.0,
        elements: Vec::new(),
    };
    add("Rotation", FeatureKind::Rotation(rotation));
    let symmetry = Symmetry {
        reference: plane.clone(),
    };
    add("Symmetry", FeatureKind::Symmetry(symmetry));
    let mirror = Mirror {
        element: plane,
        objects: Vec::new(),
        sheet: false,
    };
    add("Mirror", FeatureKind::Mirror(mirror));
    add("RectPattern", FeatureKind::RectPattern(RectPattern::new()));
    add("CircPattern", FeatureKind::CircPattern(CircPattern::new()));
    let ops = [
        FeatureKind::Add as fn(BodyOperation) -> FeatureKind,
        FeatureKind::Remove,
        FeatureKind::Intersect,
        FeatureKind::Assemble,
    ];
    for (op, body) in ops.into_iter().zip(others) {
        add("Op", op(BodyOperation { body }));
    }
    // The states: failed, deactivated, hidden, not applied.
    s.cx.build.errors.push((fillet, "err_value"));
    s.cx.doc.feature_mut(groove).expect("Groove").deactivated = true;
    let hole = tree_feature(s, "Hole.1");
    s.cx.doc.feature_mut(hole).expect("Hole").hidden = true;
    let chamfer = tree_feature(s, "Chamfer.1");
    s.cx.build.not_applied.push(chamfer);
    h.run_steps(60);
    snap(&mut h, "tree_icons_all_kinds");
}

// ---- Geometrical sets and reference elements ------------------------

/// A reference point by coordinates.
pub(super) fn ref_point_at(s: &mut Session, p: [f64; 3]) -> kangal_core::doc::FeatureId {
    use kangal_core::command::FieldValue;
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p[0]));
    s.set_field("f_pt_y", FieldValue::Length(p[1]));
    s.set_field("f_pt_z", FieldValue::Length(p[2]));
    s.ok();
    assert_eq!(s.error, None);
    match s.cx.selection.as_slice() {
        [kangal_core::command::SelItem::Feature(id)] => *id,
        other => panic!("{other:?}"),
    }
}

/// Chooses the type `ty` of the running reference element dialog.
fn ref_type(s: &mut Session, key: &str, options: &'static [&'static str], ty: usize) {
    s.set_field(
        key,
        kangal_core::command::FieldValue::Choice {
            options,
            selected: ty,
        },
    );
}

/// A geometrical set beside PartBody with two points, a line between them
/// and two planes, all shown in the view and listed under the set.
#[test]
fn geometrical_set_in_tree() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let a = ref_point_at(s, [0.0, 30.0, 0.0]);
    let b = ref_point_at(s, [40.0, 30.0, 15.0]);
    s.click_empty();
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    s.ok();
    let xy = tree_feature(s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(25.0));
    s.ok();
    let zx = tree_feature(s, "zx plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(zx, false);
    s.set_field("f_pl_offset", FieldValue::Length(-40.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.visible().elements.len(), 5);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "geometrical_set_in_tree");
}

/// The Plane Definition dialog, Offset from plane on the xy plane, 20 mm:
/// the plane's patch previewed through the model.
#[test]
fn plane_definition_offset_preview() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    s.run("fit_all");
    assert!(s.run("ref_plane"));
    let f = tree_feature(s, "xy plane");
    s.click(f, false);
    s.set_field("f_pl_offset", FieldValue::Length(20.0));
    assert!(s.preview.is_some(), "the plane is previewed");
    h.run_steps(60);
    snap(&mut h, "plane_definition_offset_preview");
}

/// The Point Definition dialog, On curve at 0.3 of a top edge of the block.
#[test]
fn point_definition_on_curve() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    s.run("fit_all");
    let pad = tree_feature(s, "Pad.1");
    let shape = s.cx.build.shape(pad).unwrap();
    let edge = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            p.z.abs() < 1e-9 && q.z.abs() < 1e-9 && p.y.abs() < 1e-9 && q.y.abs() < 1e-9
        })
        .expect("the front top edge");
    let owner = shape.feature;
    assert!(s.run("ref_point"));
    ref_type(
        s,
        "f_pt_type",
        kangal_commands::commands::REF_POINT_TYPES,
        1,
    );
    s.click_sub(owner, kangal_core::naming::SubRef::Edge(edge), false);
    ref_type(
        s,
        "f_pt_measure",
        kangal_commands::commands::CURVE_MEASURES,
        1,
    );
    s.set_field("f_pt_ratio", FieldValue::Number(0.3));
    assert!(s.overlay().points.len() == 1, "the point is previewed");
    h.run_steps(60);
    snap(&mut h, "point_definition_on_curve");
}

/// The Line Definition dialog, Point-Direction: through a point on the
/// block along the xy plane's normal, 30 mm.
#[test]
fn line_definition_point_direction() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    let p = ref_point_at(s, [20.0, 10.0, 0.0]);
    s.run("fit_all");
    s.click_empty();
    assert!(s.run("ref_line"));
    ref_type(s, "f_ln_type", kangal_commands::commands::REF_LINE_TYPES, 1);
    s.click(p, false);
    let f = tree_feature(s, "xy plane");
    s.click(f, false);
    s.set_field("f_ln_end", FieldValue::Length(30.0));
    assert_eq!(s.overlay().lines.len(), 1, "the line is previewed");
    h.run_steps(60);
    snap(&mut h, "line_definition_point_direction");
}

// ---- Project / Intersect 3D Elements and snapping to the solid ---------

/// The Projection dialog with the front top edge of the block in its box and
/// its preview, in a sketch on the top face.
#[test]
fn project_3d_dialog_with_selection() {
    use super::projection_tests::{screen, sketch_on_top_face};
    let _gpu = gpu();
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Project 3D Elements");
    let on_edge = screen(&h, kangal_core::DVec3::new(20.0, 0.0, 20.0));
    click_at(&mut h, on_edge);
    assert!(!h.state().session.rubber().is_empty(), "the preview");
    h.run_steps(10);
    snap(&mut h, "project_3d_dialog_with_selection");
}

/// The Line tool with the cursor near a corner of the support face: the
/// corner snap symbol.
#[test]
fn sketch_on_face_snapping_to_corner() {
    use super::projection_tests::{screen, sketch_on_top_face};
    let _gpu = gpu();
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Line");
    h.run_steps(90);
    let near = screen(&h, kangal_core::DVec3::new(40.0, 20.0, 20.0)) + egui::vec2(3.0, -2.0);
    h.event(egui::Event::PointerMoved(near));
    h.run_steps(5);
    // The cursor stays: the symbol is drawn where it snaps.
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "sketch_on_face_snapping_to_corner") {
        panic!("{message}");
    }
}

/// The top face's edges projected into the sketch (yellow, linked) and a
/// line from a corner snap (which only placed its start).
#[test]
fn sketch_with_projected_edges() {
    use super::projection_tests::{screen, sketch_on_top_face};
    let _gpu = gpu();
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Line");
    let corner = screen(&h, kangal_core::DVec3::new(0.0, 20.0, 20.0)) + egui::vec2(2.0, 2.0);
    click_at(&mut h, corner);
    let inside = screen(&h, kangal_core::DVec3::new(18.0, 7.0, 20.0));
    click_at(&mut h, inside);
    let s = &mut h.state_mut().session;
    let pad = tree_feature(s, "Pad.1");
    let shape = s.cx.build.shape(pad).unwrap();
    let top = shape
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane()
                .is_some_and(|p| p.origin.z == 20.0 && p.normal().z > 0.5)
        })
        .expect("the top face");
    assert!(s.run("project_3d"));
    s.click_sub(pad, kangal_core::naming::SubRef::Face(top), false);
    s.ok();
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    // The corner snap only placed the line's start: no link of its own.
    assert_eq!(sketch.links.len(), 4, "the four edges");
    click_at(&mut h, egui::pos2(300.0, 700.0));
    h.run_steps(10);
    snap(&mut h, "sketch_with_projected_edges");
}
