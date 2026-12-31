// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of parameters, open bodies, products and drawing sheets.

use super::*;

/// The Formula dialog opened on a user parameter of a pad whose length is
/// driven by it (Tools > Formula..., a double-click in the tree).
#[test]
fn formula_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    super::params_tests::driven_pad(&mut h);
    let target = h.state().session.resolve_param("H").unwrap();
    assert!(h.state_mut().session.edit_parameter(&target));
    snap(&mut h, "formula_dialog");
}

/// The Pad dialog of a pad whose length is driven by a formula: the row shows
/// the value with the f(x) mark, the others their drag fields.
#[test]
fn formula_driven_row() {
    let _gpu = gpu();
    let mut h = harness();
    super::params_tests::driven_pad(&mut h);
    let pad = h.state().session.cx.doc.state.features.last().unwrap().id;
    h.state_mut().session.activate(pad);
    snap(&mut h, "formula_driven_row");
}

/// The Parameters and Relations nodes after the origin planes: two user
/// parameters, one driven, and two relations.
#[test]
fn tree_with_parameters_and_relations() {
    let _gpu = gpu();
    let mut h = harness();
    super::params_tests::driven_pad(&mut h);
    let s = &mut h.state_mut().session;
    s.add_parameter(
        kangal_core::params::ParamKind::Angle,
        Some("Tilt"),
        Some("H / 1mm * 3deg"),
    )
    .unwrap();
    s.click_empty();
    snap(&mut h, "tree_with_parameters_and_relations");
}

/// Inch and radian display: the Pad dialog of the driven pad and the tree's
/// parameter values, with lengths in inches.
#[test]
fn inch_display() {
    let _gpu = gpu();
    let mut h = harness();
    let mut o = h.state().session.options().clone();
    o.length_unit = kangal_core::units::LengthUnit::Inch;
    o.angle_unit = kangal_core::units::AngleUnit::Rad;
    h.state_mut().session.set_options(o);
    super::params_tests::driven_pad(&mut h);
    let s = &mut h.state_mut().session;
    // Typed in the display units: half an inch, a quarter radian.
    let height = s.resolve_param("H").unwrap();
    s.set_parameter(&height, "0.5").unwrap();
    s.add_parameter(
        kangal_core::params::ParamKind::Angle,
        Some("Tilt"),
        Some("0.25"),
    )
    .unwrap();
    s.run("fit_all");
    let pad = s.cx.doc.state.features.last().unwrap().id;
    s.activate(pad);
    snap(&mut h, "inch_display");
}

/// The sample `extract` (a 60 x 40 x 10 plate with a bore, an Extract of its
/// top face, of two of its top edges and of two of its top corners), and
/// with `sheet` an Extract of the top face and the bore together: an open
/// sheet whose boundary is the plate's outline and the bore's bottom circle,
/// the bore's top circle shared by its two faces.
fn plate_with_open_bodies(h: &mut Harness<'static, App>, sheet: bool) {
    use kangal_core::kernel::surface::Surface;
    use kangal_core::naming::SubRef;
    let s = &mut h.state_mut().session;
    let text = include_str!("../../../kangal-core/tests/samples/extract.kpart");
    assert!(s.opened(text, Some("plate.kpart".into())));
    if sheet {
        let body = id_named(s, "PartBody");
        let shape = s.cx.build.shape(body).unwrap();
        let faces: Vec<_> = (0..shape.solid.faces.len())
            .filter(|&f| {
                let face = &shape.solid.faces[f];
                matches!(face.surface, Surface::Cylinder(_))
                    || face
                        .plane()
                        .is_some_and(|p| p.normal().z > 0.999 && (p.origin.z - 10.0).abs() < 1e-9)
            })
            .map(|f| shape.name_of(SubRef::Face(f)))
            .collect();
        assert_eq!(faces.len(), 2);
        s.extract(faces).unwrap();
        assert_eq!(s.cx.build.errors, vec![]);
    }
    s.click_empty();
    h.run_steps(3);
}

fn id_named(s: &Session, name: &str) -> kangal_core::doc::FeatureId {
    let f = s.cx.doc.state.features.iter().find(|f| f.name == name);
    f.unwrap_or_else(|| panic!("no {name}")).id
}

/// Hides the features named.
fn hide(h: &mut Harness<'static, App>, names: &[&str]) {
    let s = &mut h.state_mut().session;
    s.click_empty();
    for (i, name) in names.iter().enumerate() {
        let id = id_named(s, name);
        s.click(id, i > 0);
    }
    assert!(s.run("hide_show"));
    s.click_empty();
}

/// G3: an open sheet (a plate's top face and bore, the plate hidden) seen
/// from above: the top face's front, the far wall of the bore inside. Its
/// free edges (outline, bore bottom) are green, the shared bore top dark.
#[test]
fn open_sheet_seen_from_above() {
    let _gpu = gpu();
    let mut h = harness();
    plate_with_open_bodies(&mut h, true);
    hide(&mut h, &["PartBody", "Extract.1", "Extract.2", "Extract.3"]);
    let state = h.state_mut();
    let up = kangal_core::DVec3::new(-1.0, -1.0, 2.0);
    state
        .viewport
        .look_for_tests(&state.session, kangal_core::DVec3::new(-1.0, 1.0, 0.0), up);
    snap(&mut h, "open_sheet_seen_from_above");
}

/// G3: the same sheet from below: the top face's back and the bore's outer
/// side are lit as seen (two-sided shading), not culled away.
#[test]
fn open_sheet_seen_from_below() {
    let _gpu = gpu();
    let mut h = harness();
    plate_with_open_bodies(&mut h, true);
    hide(&mut h, &["PartBody", "Extract.1", "Extract.2", "Extract.3"]);
    let state = h.state_mut();
    let up = kangal_core::DVec3::new(1.0, 1.0, -2.0);
    state
        .viewport
        .look_for_tests(&state.session, kangal_core::DVec3::new(-1.0, 1.0, 0.0), up);
    snap(&mut h, "open_sheet_seen_from_below");
}

/// G3: a wire of two top edges and a point body of two corners on the
/// plate, in Shading (no edges): the wire's curves and the points' crosses
/// are still drawn, in the colour of open bodies.
#[test]
fn wire_and_points_on_a_shaded_plate() {
    let _gpu = gpu();
    let mut h = harness();
    plate_with_open_bodies(&mut h, false);
    hide(&mut h, &["Extract.1"]);
    h.state_mut().session.run("view_shading");
    snap(&mut h, "wire_and_points_on_a_shaded_plate");
}

/// A harness of the snapshot kind on `files`.
pub(super) fn harness_on(files: MemoryFiles) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .with_theme(egui::Theme::Dark)
        .renderer(super::test_gpu::renderer())
        .build_eframe(|cc| App::with_context(cc, Box::new(files)));
    h.run_steps(3);
    h
}

/// A new product in Assembly Design: its ribbon (PRODUCT STRUCTURE) and the
/// product alone in the tree.
#[test]
fn assembly_design_ribbon() {
    let _gpu = gpu();
    let mut h = harness();
    menu(&mut h, "File", "New Product");
    snap(&mut h, "assembly_design_ribbon");
}

/// A product of a bracket plate, a shaft and a bolt inserted with Existing
/// Component, each where its part has it; the shaft selected.
#[test]
fn product_with_three_components() {
    let _gpu = gpu();
    let files = MemoryFiles::default();
    super::assembly_tests::saved_parts(&files);
    let mut h = harness_on(files.clone());
    super::assembly_tests::product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt"]);
    press(&mut h, "Shaft (Shaft.1)");
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    snap(&mut h, "product_with_three_components");
}

/// A product after moves: the bracket fixed (an anchor in the tree), the bolt
/// turned a quarter and moved along x by the compass dialog, the shaft lifted
/// 20 mm with the compass left on it, drawn at its place.
#[test]
fn product_moved_with_the_compass() {
    use kangal_core::command::FieldValue;
    use kangal_core::product::view_id;
    let _gpu = gpu();
    let files = MemoryFiles::default();
    super::assembly_tests::saved_parts(&files);
    let mut h = harness_on(files.clone());
    super::assembly_tests::product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt"]);
    {
        let s = &mut h.state_mut().session;
        let p = s.active_document().unwrap();
        let ids: Vec<u64> = s.components(p).iter().map(|c| c.id).collect();
        s.click(view_id(ids[0], 0), false);
        assert!(s.run("asm_fix"));
        let button = FieldValue::Button { enabled: true };
        let axis = |selected| FieldValue::Choice {
            options: &[],
            selected,
        };
        // The bolt: a quarter about U, then 30 along U.
        s.click_empty();
        assert!(s.run("compass_edit"));
        s.click(view_id(ids[2], 0), false);
        s.set_field(
            "f_compass_angle",
            FieldValue::Angle(std::f64::consts::FRAC_PI_2),
        );
        s.set_field("f_compass_turn_plus", button);
        s.set_field("f_compass_step", FieldValue::Length(30.0));
        s.set_field("f_compass_plus", button);
        // The shaft: 20 up along W; the compass stays on it.
        s.click(view_id(ids[1], 0), false);
        s.set_field("f_compass_axis", axis(2));
        s.set_field("f_compass_step", FieldValue::Length(20.0));
        s.set_field("f_compass_plus", button);
        assert!(s.error.is_none(), "{:?}", s.error);
        s.ok();
        s.click_empty();
        s.run("view_iso");
        s.run("fit_all");
    }
    snap(&mut h, "product_moved_with_the_compass");
}

/// A product with constraints: the plate fixed, the shaft and the bolt
/// standing on it (Contact), applied by Update; then an Offset of the
/// shaft's top not yet applied. The tree ends with the Constraints node:
/// Fix, the two contacts, and the offset marked as waiting for Update.
#[test]
fn product_with_constraints() {
    use kangal_core::command::FieldValue;
    use kangal_core::product::view_id;
    use kangal_core::DVec3;
    let _gpu = gpu();
    let files = MemoryFiles::default();
    super::assembly_tests::saved_parts(&files);
    let mut h = harness_on(files.clone());
    super::assembly_tests::product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt"]);
    {
        let s = &mut h.state_mut().session;
        let p = s.active_document().unwrap();
        let ids: Vec<u64> = s.components(p).iter().map(|c| c.id).collect();
        s.click(view_id(ids[0], 0), false);
        assert!(s.run("asm_fix"));
        let plate_top = |o: DVec3, n: DVec3| n.z > 0.99 && (o.z - 8.0).abs() < 1e-6;
        let bottom = |o: DVec3, n: DVec3| n.z < -0.99 && o.z.abs() < 1e-6;
        for c in [ids[1], ids[2]] {
            s.click_empty();
            assert!(s.run("asm_contact"));
            let (f, sub) = face_of(s, c, bottom);
            s.click_sub(f, sub, false);
            let (f, sub) = face_of(s, ids[0], plate_top);
            s.click_sub(f, sub, false);
            s.ok();
            assert!(s.error.is_none(), "{:?}", s.error);
        }
        assert!(s.run("asm_update"));
        assert!(s.error.is_none(), "{:?}", s.error);
        s.sync_products();
        s.click_empty();
        assert!(s.run("asm_offset"));
        // The plate's top first: its normal is the positive side.
        let (f, sub) = face_of(s, ids[0], plate_top);
        s.click_sub(f, sub, false);
        let (f, sub) = face_of(s, ids[1], |o, n| n.z > 0.99 && (o.z - 88.0).abs() < 1e-6);
        s.click_sub(f, sub, false);
        s.set_field("f_asm_offset", FieldValue::Length(100.0));
        s.ok();
        assert!(s.error.is_none(), "{:?}", s.error);
        s.click_empty();
        s.run("view_iso");
        s.run("fit_all");
    }
    snap(&mut h, "product_with_constraints");
}

/// The face of component `c` the view shows that `want` takes (a plane:
/// a point of it and its outward normal).
fn face_of(
    s: &kangal_core::session::Session,
    c: u64,
    want: impl Fn(kangal_core::DVec3, kangal_core::DVec3) -> bool,
) -> (kangal_core::doc::FeatureId, kangal_core::naming::SubRef) {
    use kangal_core::asm_constraint::{element_of_sub, Element};
    use kangal_core::naming::SubRef;
    use kangal_core::product::component_of;
    for shape in &s.cx.build.shapes {
        if component_of(shape.feature) != c {
            continue;
        }
        for i in 0..shape.solid.faces.len() {
            if let Some(Element::Plane { origin, normal }) = element_of_sub(shape, SubRef::Face(i))
            {
                if want(origin, normal) {
                    return (shape.feature, SubRef::Face(i));
                }
            }
        }
    }
    panic!("no such face on component {c}");
}

/// The sheet canvas painting a hand-built A4 sheet (every primitive and
/// line type, a hatched section, turned text), fitted, with the section's view
/// frame selected and the front view's not. Not recorded yet: record it with
/// `UPDATE_SNAPSHOTS=1` and review the image.
#[test]
fn sheet_canvas_with_a_hand_built_sheet() {
    use super::sheet_canvas::SheetCanvas;
    use kangal_core::drawing_display::SheetView;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let sheet = kangal_core::export::sheet2d::sample_sheet();
    let views = vec![
        SheetView {
            name: "Front view".into(),
            min: DVec2::new(30.0, 55.0),
            max: DVec2::new(135.0, 145.0),
            framed: true,
        },
        SheetView {
            name: "Section A-A".into(),
            min: DVec2::new(145.0, 68.0),
            max: DVec2::new(175.0, 135.0),
            framed: true,
        },
    ];
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 720.0))
        .with_theme(egui::Theme::Dark)
        .renderer(super::test_gpu::renderer())
        .build_ui_state(
            move |ui, (canvas, fonts): &mut (SheetCanvas, bool)| {
                if !*fonts {
                    crate::fonts::install(ui.ctx());
                    *fonts = true;
                }
                canvas.show(ui, &sheet, &views, Some(1));
            },
            (SheetCanvas::default(), false),
        );
    h.run_steps(4);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "sheet_canvas_hand_built") {
        panic!("{message}");
    }
}
