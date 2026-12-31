// SPDX-License-Identifier: AGPL-3.0-or-later
//! A vice-like product, an import round trip and Explode, built only by what a person does in the window.
//! Ribbon buttons are pressed, faces clicked at their pixels in the 3D view, tree rows clicked and
//! double-clicked, values typed into dialog fields. The session is only read, for the checks; positions,
//! volumes, depths and distances are checked against hand calculations.
//!
//! The parts the product is assembled from were saved before (the
//! fixtures below play the files on disk); the moving jaw is modelled in
//! the product.

use super::harness_bottle_and_stand_tests::is_there_now;
use super::harness_parts_tests::{
    choose, click3d, double_click, key, key_mod, pause, row, tree_row, type_into, type_point,
};
use super::tests::{click_at, drag, harness_with, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::naming::SubRef;
use kangal_core::product::ComponentId;
use kangal_core::session::Session;
use kangal_core::workbench::WorkbenchId;
use kangal_core::workspace::DocumentId;
use kangal_core::{DVec2, DVec3};
use std::f64::consts::PI;

type H = Harness<'static, App>;

// ---------------------------------------------------------------- fixtures

/// One step of a fixture part: a profile padded from the xy plane, or a
/// profile pocketed from the top face.
pub(super) enum Step {
    /// Rectangle corners, length.
    PadRect(DVec2, DVec2, f64),
    /// Circle centre, radius, length.
    PadCircle(DVec2, f64, f64),
    /// Circles (centre, radius) on the highest face looking up, depth.
    PocketCircles(Vec<(DVec2, f64)>, f64),
}

/// The highest planar face looking up.
fn top_face(s: &Session) -> (kangal_core::doc::FeatureId, usize) {
    let mut best: Option<(kangal_core::doc::FeatureId, usize, f64)> = None;
    for shape in &s.cx.build.shapes {
        for (i, f) in shape.solid.faces.iter().enumerate() {
            if let Some(p) = f.plane() {
                if p.x.cross(p.y).z > 0.99 && best.is_none_or(|b| p.origin.z > b.2 + 1e-9) {
                    best = Some((shape.feature, i, p.origin.z));
                }
            }
        }
    }
    let (f, i, _) = best.expect("a face up");
    (f, i)
}

/// A part saved earlier at `location` with the part number `pn`.
pub(super) fn saved_part(files: &MemoryFiles, location: &str, pn: &str, steps: &[Step]) {
    let mut s = Session::new();
    for step in steps {
        assert!(s.run("sketch"));
        match step {
            Step::PocketCircles(..) => {
                let (f, face) = top_face(&s);
                s.click_sub(f, SubRef::Face(face), false);
            }
            _ => {
                let xy = s.cx.doc.state.features[0].id;
                s.click(xy, false);
            }
        }
        match step {
            Step::PadRect(a, b, _) => {
                assert!(s.run("rectangle"));
                s.point(*a, 0.0);
                s.point(*b, 0.0);
            }
            Step::PadCircle(c, r, _) => {
                assert!(s.run("circle"));
                s.point(*c, 0.0);
                s.point(*c + DVec2::new(*r, 0.0), 0.0);
            }
            Step::PocketCircles(circles, _) => {
                for (c, r) in circles {
                    assert!(s.run("circle"));
                    s.point(*c, 0.0);
                    s.point(*c + DVec2::new(*r, 0.0), 0.0);
                }
            }
        }
        assert!(s.run("exit_sketch"));
        let (tool, length) = match step {
            Step::PadRect(_, _, l) | Step::PadCircle(_, _, l) => ("pad", *l),
            Step::PocketCircles(_, l) => ("pocket", *l),
        };
        assert!(s.run(tool));
        s.set_field("f_length", FieldValue::Length(length));
        s.ok();
        assert!(s.error.is_none(), "{location}: {:?}", s.error);
        assert!(s.cx.build.errors.is_empty(), "{location}");
    }
    assert!(s.run("properties"));
    s.set_field_text("f_prop_part_number", pn);
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
    s.saved(location.to_owned());
    files
        .files
        .borrow_mut()
        .insert(location.to_owned(), s.document_text());
}

const BASE: &str = "/work/vice/Base.kpart";
const FIXED_JAW: &str = "/work/vice/FixedJaw.kpart";
const SCREW: &str = "/work/vice/Screw.kpart";
const PIN: &str = "/work/vice/Pin.kpart";
const LONG_PIN: &str = "/work/vice/LongPin.kpart";
const HANDLE: &str = "/work/vice/Handle.kpart";

/// The vice's saved parts:
/// - Base VB-100: 160 x 60 x 20, two Ø8 pin holes through at x 140,
///   y 15 and 45.
/// - Fixed jaw VB-200: 20 x 60 x 40.
/// - Screw VB-300: Ø12, 100 long (along its z).
/// - Pin VB-400: Ø8, 30 long; Long pin, also numbered VB-400: Ø8, 40.
/// - Handle VB-500: a bar 80 x 10 x 10 along x, centred on y.
fn vice_files(files: &MemoryFiles) {
    let v = DVec2::new;
    saved_part(
        files,
        BASE,
        "VB-100",
        &[
            Step::PadRect(v(0.0, 0.0), v(160.0, 60.0), 20.0),
            Step::PocketCircles(vec![(v(140.0, 15.0), 4.0), (v(140.0, 45.0), 4.0)], 20.0),
        ],
    );
    saved_part(
        files,
        FIXED_JAW,
        "VB-200",
        &[Step::PadRect(v(0.0, 0.0), v(20.0, 60.0), 40.0)],
    );
    saved_part(
        files,
        SCREW,
        "VB-300",
        &[Step::PadCircle(v(0.0, 0.0), 6.0, 100.0)],
    );
    saved_part(
        files,
        PIN,
        "VB-400",
        &[Step::PadCircle(v(0.0, 0.0), 4.0, 30.0)],
    );
    saved_part(
        files,
        LONG_PIN,
        "VB-400",
        &[Step::PadCircle(v(0.0, 0.0), 4.0, 40.0)],
    );
    saved_part(
        files,
        HANDLE,
        "VB-500",
        &[Step::PadRect(v(0.0, -5.0), v(80.0, 5.0), 10.0)],
    );
}

// ---------------------------------------------------------------- helpers

/// The active product document.
pub(super) fn product(h: &H) -> DocumentId {
    let ws = &h.state().session;
    assert!(ws.is_product(), "a product is active");
    ws.active_document().unwrap()
}

/// The component named `instance` of the active product.
pub(super) fn component(h: &H, instance: &str) -> ComponentId {
    let p = product(h);
    h.state()
        .session
        .components(p)
        .iter()
        .find(|c| c.instance == instance)
        .unwrap_or_else(|| panic!("no component {instance}"))
        .id
}

pub(super) fn instances(h: &H) -> Vec<String> {
    let p = product(h);
    h.state()
        .session
        .components(p)
        .iter()
        .map(|c| c.instance.clone())
        .collect()
}

pub(super) fn translation(h: &H, instance: &str) -> DVec3 {
    let p = product(h);
    let c = component(h, instance);
    let t = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|k| k.id == c)
        .unwrap()
        .placement
        .translation;
    DVec3::from_array(t)
}

/// Existing Component with `files` chosen in the file dialog, the product
/// row `into` clicked as its target.
pub(super) fn existing(h: &mut H, files: &MemoryFiles, into: &str, chosen: &[&str]) {
    *files.chosen.borrow_mut() = chosen.iter().map(|c| c.to_string()).collect();
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(h, "Existing Component");
    pause(h);
    let at = scrolled_to_row(h, into);
    click_at(h, at);
    h.run_steps(30);
}

/// The exact volume of the active part's own solid (not the context).
fn own_volume(h: &H) -> f64 {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let own: Vec<_> =
        s.cx.build
            .shapes
            .iter()
            .filter(|k| !kangal_core::product::is_context_item(k.feature))
            .collect();
    assert_eq!(own.len(), 1, "one solid of its own");
    assert_eq!(kangal_core::kernel::check_solid(&own[0].solid), Ok(()));
    kangal_core::measure::solid_properties(&own[0].solid)
        .expect("measurable")
        .volume
}

fn assert_own_volume(h: &H, want: f64, step: &str) {
    let got = own_volume(h);
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{step}: volume {got}, by hand {want}"
    );
}

/// Clicks the expand box left of the tree row `name`.
fn expand(h: &mut H, name: &str) {
    use egui_kittest::kittest::Queryable as _;
    let row = scrolled_to_row(h, name);
    let at = h
        .get_all_by_label("Expand")
        .map(|n| n.rect())
        .filter(|r| (r.center().y - row.y).abs() < r.height().max(6.0) && r.center().x < row.x)
        .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap_or_else(|| panic!("no expand box on {name}"))
        .center();
    pause(h);
    click_at(h, at);
    h.run_steps(3);
}

/// Whether a click at `pos` reaches the view: under neither the open
/// dialog nor the specification tree.
fn in_the_open(h: &H, pos: egui::Pos2) -> bool {
    let app = h.state();
    app.viewport.rect().contains(pos)
        && !app.dialog_rect.contains(pos)
        && !app.bar.tree.is_some_and(|t| t.contains(pos))
}

/// Clicks the world point `p` the way a person reaches it: in the isometric
/// view, or, when a part hides it there, in the first standard view that shows
/// it (back to the isometric view after). A point on a face is clicked where
/// that face is seen, not edge-on (a flange face clicked edge-on in a side view
/// gave its outline, which a Contact refuses); a point on no face seen (an
/// edge's) where it is in sight.
pub(super) fn pick3d(h: &mut H, p: DVec3) {
    let seen = |h: &H, face: bool| {
        let v = &h.state().viewport;
        let pos = v.screen_of(p);
        in_the_open(h, pos)
            && !v.is_hidden(&h.state().session, p)
            && (!face || v.shows_face_at(&h.state().session, p))
    };
    for face in [true, false] {
        if seen(h, face) {
            click3d(h, p);
            return;
        }
        for view in [
            "Back View",
            "Left View",
            "Front View",
            "Right View",
            "Top View",
            "Bottom View",
        ] {
            press(h, view);
            pause(h);
            press(h, "Fit All In");
            pause(h);
            if seen(h, face) {
                click3d(h, p);
                press(h, "Isometric View");
                pause(h);
                press(h, "Fit All In");
                pause(h);
                return;
            }
        }
        press(h, "Isometric View");
        pause(h);
        press(h, "Fit All In");
        pause(h);
    }
    panic!("{p} is hidden in every standard view");
}

/// The first of `points` a person sees in the isometric view, were it not
/// for the windows over it (`pick3d` keeps clear of those).
pub(super) fn first_seen(h: &H, points: impl IntoIterator<Item = DVec3>) -> DVec3 {
    let v = &h.state().viewport;
    points
        .into_iter()
        .find(|p| {
            let pos = v.screen_of(*p);
            v.rect().contains(pos) && !v.is_hidden(&h.state().session, *p)
        })
        .expect("a point in sight")
}

/// Points round the circle of radius `r` about the axis through `c`
/// along `axis`.
pub(super) fn round(c: DVec3, axis: DVec3, r: f64) -> Vec<DVec3> {
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    (0..48)
        .map(|k| {
            let a = k as f64 * PI / 24.0;
            c + (u * a.cos() + w * a.sin()) * r
        })
        .collect()
}

/// A constraint tool pressed, its two elements clicked in the view.
pub(super) fn constrain(h: &mut H, tool: &str, first: DVec3, second: DVec3) {
    constrain_in(h, tool, first, second, false);
}

/// `constrain`, zoomed on the two elements first when `zoom` (small
/// parts).
pub(super) fn constrain_in(h: &mut H, tool: &str, first: DVec3, second: DVec3, zoom: bool) {
    h.state_mut().session.click_empty();
    h.run_steps(3);
    if zoom {
        zoom_on(h, &[first, second]);
    }
    press(h, tool);
    h.run_steps(3);
    pick3d(h, first);
    pick3d(h, second);
    h.run_steps(3);
    press(h, "Fit All In");
    pause(h);
}

/// Small parts are zoomed on first, as a person does (View > Zoom
/// Area round the points), so a click on a face is not taken by its edges.
pub(super) fn zoom_on(h: &mut H, points: &[DVec3]) {
    let v = &h.state().viewport;
    let view = v.rect();
    let on: Vec<egui::Pos2> = points.iter().map(|p| v.screen_of(*p)).collect();
    let mut r = egui::Rect::from_points(&on).expand(30.0);
    // The points in the middle half, clear of the tree on the left.
    r = r.expand2(egui::vec2(0.6 * r.width(), 0.0));
    // The view's shape, so the whole box is kept.
    let k = view.aspect_ratio();
    if r.aspect_ratio() < k {
        r = egui::Rect::from_center_size(r.center(), egui::vec2(r.height() * k, r.height()));
    } else {
        r = egui::Rect::from_center_size(r.center(), egui::vec2(r.width(), r.width() / k));
    }
    menu(h, "View", "Zoom Area");
    drag(h, r.left_top(), r.right_bottom());
    h.run_steps(90);
}

/// The value of the dialog's length or angle row `key`.
pub(super) fn value(h: &H, key: &str) -> f64 {
    match row(h, key) {
        Some(FieldValue::Length(v)) | Some(FieldValue::Angle(v)) => v,
        other => panic!("{key}: {other:?}"),
    }
}

pub(super) fn update_all(h: &mut H) {
    press(h, "Update All");
    h.run_steps(10);
}

/// Scrolls the specification tree with the mouse wheel until the row
/// `name` is in view, and gives where it is.
pub(super) fn scrolled_to_row(h: &mut H, name: &str) -> egui::Pos2 {
    use egui_kittest::kittest::Queryable as _;
    for _ in 0..20 {
        let tree = h.state().bar.tree.expect("the tree");
        let rows: Vec<egui::Rect> = h.get_all_by_label(name).map(|n| n.rect()).collect();
        if rows.iter().any(|r| tree.contains(r.center())) {
            return tree_row(h, name);
        }
        let down = rows.iter().any(|r| r.center().y > tree.bottom());
        h.event(egui::Event::PointerMoved(tree.center()));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, if down { -200.0 } else { 200.0 }),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(5);
    }
    panic!("the tree row {name} never came into view")
}

/// Where the dialog list row (or any label) `text` is drawn.
pub(super) fn tree_or_label(h: &H, text: &str) -> egui::Pos2 {
    use egui_kittest::kittest::Queryable as _;
    h.get_all_by_label(text)
        .next()
        .unwrap_or_else(|| panic!("no row {text}"))
        .rect()
        .center()
}

fn near(a: DVec3, b: DVec3, what: &str) {
    assert!((a - b).length() < 1e-6, "{what}: {a}, by hand {b}");
}

// ------------------------------------------------------------------- The vice

/// A vice-like product, step by step.
#[test]
fn vice_by_mouse_and_keyboard() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());

    // New Product; the base, the fixed jaw, the screw and the pin twice
    // from their files, in one Existing Component.
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Assembly);
    existing(
        &mut h,
        &files,
        "Product1",
        &[BASE, FIXED_JAW, SCREW, PIN, PIN],
    );
    assert_eq!(
        instances(&h),
        ["VB-100.1", "VB-200.1", "VB-300.1", "VB-400.1", "VB-400.2"]
    );
    for label in [
        "VB-100 (VB-100.1)",
        "VB-400 (VB-400.1)",
        "VB-400 (VB-400.2)",
    ] {
        scrolled_to_row(&mut h, label);
    }
    // The long pin has the pin's part number: the Part Number Conflict
    // panel asks; a new number is typed and Rename pressed.
    existing(&mut h, &files, "Product1", &[LONG_PIN]);
    assert_eq!(
        h.state().session.active_id(),
        Some("asm_part_number_conflict")
    );
    assert_eq!(instances(&h).len(), 5, "nothing went in yet");
    type_into(&mut h, "New part number", "VB-401");
    press(&mut h, "Rename");
    h.run_steps(10);
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(instances(&h).last().unwrap(), "VB-401.1");

    // A sub-product: New Product on the top row, the handle into it.
    h.state_mut().session.click_empty();
    press(&mut h, "New Product");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    assert_eq!(instances(&h).last().unwrap(), "Product2.1");
    existing(&mut h, &files, "Product2 (Product2.1)", &[HANDLE]);
    // Instances start collapsed: its box opens it.
    expand(&mut h, "Product2 (Product2.1)");
    scrolled_to_row(&mut h, "VB-500 (VB-500.1)");

    // The moving jaw, a new part modelled in the product: a sketch on the
    // base's top face (copied as a linked plane), a rectangle, Pad 30.
    h.state_mut().session.click_empty();
    press(&mut h, "New Part");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    assert_eq!(instances(&h).last().unwrap(), "Part2.1");
    press(&mut h, "Fit All In");
    let at = scrolled_to_row(&mut h, "Part2 (Part2.1)");
    double_click(&mut h, at);
    h.run_steps(30);
    assert!(
        h.state().session.in_context(),
        "Part2 is edited in the product"
    );
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::PartDesign);
    press(&mut h, "Sketch");
    click3d(&mut h, DVec3::new(110.0, 30.0, 20.0));
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60);
    press(&mut h, "Rectangle");
    type_point(&mut h, 60.0, 5.0);
    type_point(&mut h, 80.0, 55.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    type_into(&mut h, "Length", "30");
    key(&mut h, Key::Enter);
    let jaw = 20.0 * 50.0 * 30.0;
    assert_own_volume(&h, jaw, "moving jaw pad");
    // A groove across its top: Pocket 5 of a rectangle on the top face.
    press(&mut h, "Sketch");
    click3d(&mut h, DVec3::new(70.0, 30.0, 50.0));
    h.run_steps(60);
    press(&mut h, "Rectangle");
    type_point(&mut h, 66.0, 5.0);
    type_point(&mut h, 74.0, 55.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "5");
    key(&mut h, Key::Enter);
    let groove = 8.0 * 50.0 * 5.0;
    assert_own_volume(&h, jaw - groove, "groove");
    // The screw's bore: Hole Ø12 clicked on the jaw's outer side (+x),
    // Up to last.
    press(&mut h, "Hole");
    click3d(&mut h, DVec3::new(80.0, 30.0, 35.0));
    type_into(&mut h, "Diameter", "12");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    let bore = PI * 36.0 * 20.0;
    assert_own_volume(&h, jaw - groove - bore, "bore");
    // Back to the product: a double-click on its row above the part's tree.
    let at = scrolled_to_row(&mut h, "Product1");
    double_click(&mut h, at);
    h.run_steps(30);
    assert!(!h.state().session.in_context());
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Assembly);
    // The jaw's sketch plane is a copy of the base's face, linked to it.
    let jaw_doc = h
        .state()
        .session
        .components(product(&h))
        .into_iter()
        .find(|c| c.instance == "Part2.1")
        .and_then(|c| c.document)
        .unwrap();
    let linked = |h: &H| {
        let s = h.state().session.document(jaw_doc).unwrap();
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| kangal_core::in_context::link_of(&f.kind).is_some())
            .map(|f| f.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(linked(&h).len(), 1, "one linked plane");
    let plane = linked(&h)[0];

    // The base is taken out to be put in again (its file was changed): its row
    // selected, Del. The jaw's plane has lost its source: the jaw's update
    // stops there.
    let at = scrolled_to_row(&mut h, "VB-100 (VB-100.1)");
    pause(&mut h);
    click_at(&mut h, at);
    key(&mut h, Key::Delete);
    h.run_steps(10);
    assert!(
        !instances(&h).iter().any(|i| i == "VB-100.1"),
        "{:?}",
        instances(&h)
    );
    let s = h.state().session.document(jaw_doc).unwrap();
    assert_eq!(s.cx.build.error(plane), Some("err_ref_external_lost"));
    scrolled_to_row(&mut h, "Part2 (Part2.1)");
    // The jaw opened (double-click): Update Diagnosis offers Isolate on
    // the plane; Isolate keeps it where it was, without the link.
    let at = scrolled_to_row(&mut h, "Part2 (Part2.1)");
    double_click(&mut h, at);
    h.run_steps(30);
    if h.state().session.update_diagnosis().is_none() {
        press(&mut h, "Update");
        h.run_steps(10);
    }
    assert!(
        h.state().session.update_diagnosis().is_some(),
        "Update Diagnosis opens on the lost link"
    );
    press(&mut h, "Isolate");
    h.run_steps(10);
    assert!(linked(&h).is_empty(), "the link is isolated");
    assert_own_volume(&h, jaw - groove - bore, "the jaw after Isolate");
    // The jaw's tree is long now: the wheel brings the new set into view.
    scrolled_to_row(&mut h, kangal_core::in_context::ISOLATED_SET_NAME);
    let at = scrolled_to_row(&mut h, "Product1");
    double_click(&mut h, at);
    h.run_steps(30);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Assembly);
    // The base back from its file.
    existing(&mut h, &files, "Product1", &[BASE]);
    assert!(
        instances(&h).iter().any(|i| i.starts_with("VB-100.")),
        "{:?}",
        instances(&h)
    );

    // The base fixed: its row clicked, Fix Component.
    let at = scrolled_to_row(&mut h, "VB-100 (VB-100.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);
    assert!(h
        .state()
        .session
        .product_tree()
        .iter()
        .any(|r| r.text == "VB-100 (VB-100.1)" && r.fixed));
    h.state_mut().session.click_empty();
    h.run_steps(3);

    // Rough places by the compass: Edit Compass on a row, a position
    // typed, Move to position. The long pin stands on the base, the
    // handle's sub-product beyond its end, the screw clear above.
    for (row_label, instance, at) in [
        (
            "VB-401 (VB-401.1)",
            "VB-401.1",
            DVec3::new(150.0, 30.0, 20.0),
        ),
        (
            "Product2 (Product2.1)",
            "Product2.1",
            DVec3::new(170.0, 25.0, 0.0),
        ),
        (
            "VB-300 (VB-300.1)",
            "VB-300.1",
            DVec3::new(40.0, 30.0, 60.0),
        ),
        (
            "VB-400 (VB-400.2)",
            "VB-400.2",
            DVec3::new(120.0, 45.0, 40.0),
        ),
        (
            "VB-400 (VB-400.1)",
            "VB-400.1",
            DVec3::new(120.0, 15.0, 40.0),
        ),
    ] {
        press(&mut h, "Edit Compass");
        h.run_steps(3);
        let r = scrolled_to_row(&mut h, row_label);
        pause(&mut h);
        click_at(&mut h, r);
        h.run_steps(3);
        type_into(&mut h, "Position X", &format!("{}", at.x));
        type_into(&mut h, "Position Y", &format!("{}", at.y));
        type_into(&mut h, "Position Z", &format!("{}", at.z));
        press(&mut h, "Move to position");
        h.run_steps(3);
        press(&mut h, "OK");
        h.run_steps(3);
        near(translation(&h, instance), at, instance);
        h.state_mut().session.click_empty();
    }

    // The compass stays on the last component it moved and takes the
    // clicks where it is drawn: back to the corner (View > Reset Compass).
    menu(&mut h, "View", "Reset Compass");
    h.run_steps(3);
    assert!(h.state().session.compass().is_none());

    // The fixed jaw lifted off the base by a Manipulation drag along Z.
    press(&mut h, "Manipulation");
    h.run_steps(3);
    choose(&mut h, "Move", "Drag along Z axis");
    let grab = DVec3::new(10.0, 45.0, 40.0);
    pause(&mut h);
    // The window stands over the way up: moved aside by its title.
    let window = h.state().dialog_rect;
    let title = window.left_top() + egui::vec2(60.0, 14.0);
    drag(&mut h, title, title + egui::vec2(150.0, 0.0));
    let moved = h.state().dialog_rect.left() - window.left();
    assert!(moved > 100.0, "the window moved by {moved}");
    pause(&mut h);
    let (from, to) = (
        super::harness_parts_tests::screen(&h, grab),
        super::harness_parts_tests::screen(&h, grab + DVec3::Z * 25.0),
    );
    drag(&mut h, from, to);
    let lifted = translation(&h, "VB-200.1");
    assert!(
        lifted.x == 0.0 && lifted.y == 0.0 && (lifted.z - 25.0).abs() < 1.0,
        "{lifted}"
    );
    press(&mut h, "OK");
    h.run_steps(3);

    // ---- Constraints, every element clicked in the view.
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let z = lifted.z;
    // The fixed jaw: its +y side in the base's +y side and its -x end in
    // the base's -x end (Coincidence, Same), its top 40 above the base's
    // top (Offset; the first plane's normal is the positive side).
    constrain(
        &mut h,
        "Coincidence Constraint",
        DVec3::new(10.0, 60.0, z + 20.0),
        DVec3::new(100.0, 60.0, 10.0),
    );
    choose(&mut h, "Orientation", "Same");
    press(&mut h, "OK");
    constrain(
        &mut h,
        "Coincidence Constraint",
        DVec3::new(0.0, 30.0, z + 20.0),
        DVec3::new(0.0, 30.0, 10.0),
    );
    choose(&mut h, "Orientation", "Same");
    press(&mut h, "OK");
    constrain(
        &mut h,
        "Offset Constraint",
        DVec3::new(10.0, 20.0, z + 40.0),
        DVec3::new(110.0, 50.0, 20.0),
    );
    let now = value(&h, "f_asm_offset");
    assert!(
        (now + z + 20.0).abs() < 1e-6,
        "the offset the faces have: {now}"
    );
    type_into(&mut h, "Offset", "-40");
    choose(&mut h, "Orientation", "Same");
    press(&mut h, "OK");
    update_all(&mut h);
    near(
        translation(&h, "VB-200.1"),
        DVec3::new(0.0, 0.0, 20.0),
        "fixed jaw",
    );

    // The screw in the moving jaw's bore (Coincidence of the cylinders).
    let screw_side = first_seen(&h, round(DVec3::new(40.0, 30.0, 110.0), DVec3::Z, 6.0));
    // Deep in the bore, on the wall that faces the eye.
    let bore_wall = DVec3::new(75.0, 30.0 - 6.0 * 0.5f64.sqrt(), 35.0 - 6.0 * 0.5f64.sqrt());
    constrain(&mut h, "Coincidence Constraint", screw_side, bore_wall);
    press(&mut h, "OK");
    update_all(&mut h);
    let s = translation(&h, "VB-300.1");
    let p = product(&h);
    let screw = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|c| c.instance == "VB-300.1")
        .unwrap()
        .placement;
    // Its axis (local z) now along x, through y 30, z 35.
    let axis = DVec3::new(
        screw.rotation[0][2],
        screw.rotation[1][2],
        screw.rotation[2][2],
    );
    assert!(axis.cross(DVec3::X).length() < 1e-6, "axis {axis}");
    // The bore is where its click put it (to the pick's precision).
    assert!(
        (s.y - 30.0).abs() < 1e-4 && (s.z - 35.0).abs() < 1e-4,
        "{s}"
    );
    // Its end that looks +x 20 beyond the jaw's +x face: Offset -20.
    let end = if axis.x > 0.0 { s + axis * 100.0 } else { s };
    // The middle of its end, far from the rim (a click near it takes the edge).
    let end_face = first_seen(&h, [end]);
    constrain_in(
        &mut h,
        "Offset Constraint",
        end_face,
        DVec3::new(80.0, 45.0, 25.0),
        true,
    );
    type_into(&mut h, "Offset", "-20");
    choose(&mut h, "Orientation", "Same");
    press(&mut h, "OK");
    update_all(&mut h);
    let s = translation(&h, "VB-300.1");
    let ends = if axis.x > 0.0 {
        (s.x, s.x + 100.0)
    } else {
        (s.x - 100.0, s.x)
    };
    assert!(
        (ends.0 - 0.0).abs() < 1e-6 && (ends.1 - 100.0).abs() < 1e-6,
        "the screw spans x {ends:?}"
    );

    // The pins in the base's holes: Contact of the cylinders for the
    // first, Coincidence for the second; their tops 10 above the base.
    // The first pin's hole wall is behind the long pin from here: its
    // rim (a circle: its axis) is taken instead.
    for (tool, instance, y, at) in [
        // The rim, at 315 degrees: seen past the other pin.
        ("Coincidence Constraint", "VB-400.1", 15.0, (315.0f64, 20.0)),
        // The wall at 200 degrees, 4 deep, clear of the seam.
        ("Contact Constraint", "VB-400.2", 45.0, (200.0f64, 16.0)),
    ] {
        let side = first_seen(&h, round(DVec3::new(120.0, y, 55.0), DVec3::Z, 4.0));
        // On the hole's wall that faces the eye, deep in (near the rim a
        // click takes the edge), or on the rim.
        let (a, z) = (at.0.to_radians(), at.1);
        let wall = DVec3::new(140.0 + 4.0 * a.cos(), y + 4.0 * a.sin(), z);
        constrain_in(&mut h, tool, side, wall, true);
        press(&mut h, "OK");
        // On its top, away from the seam point of its rim (at +x).
        let top = first_seen(&h, [DVec3::new(118.0, y, 70.0)]);
        constrain_in(
            &mut h,
            "Offset Constraint",
            top,
            DVec3::new(110.0, y + 10.0, 20.0),
            true,
        );
        type_into(&mut h, "Offset", "-10");
        choose(&mut h, "Orientation", "Same");
        press(&mut h, "OK");
        update_all(&mut h);
        near(
            translation(&h, instance),
            DVec3::new(140.0, y, 0.0),
            instance,
        );
    }
    let list = h.state().session.constraints(p);
    assert!(list.iter().all(|k| k.state == "satisfied"), "{list:?}");

    // ---- Check Clash, every scope.
    let report = |h: &mut H| {
        press(h, "Apply");
        h.run_steps(30);
        let rows = h.state().session.list_rows("f_clash_results");
        let s = &h.state().session;
        let texts = rows.iter().map(|r| s.list_row_text(r));
        texts.filter(|t| is_there_now(t)).collect::<Vec<_>>()
    };
    let count = |texts: &[String], what: &str| texts.iter().filter(|t| t.contains(what)).count();
    // Between all components, Contact + Clash: six contacts and the
    // screw through the fixed jaw.
    press(&mut h, "Clash");
    h.run_steps(3);
    let all = report(&mut h);
    assert_eq!(all.len(), 7, "{all:#?}");
    assert_eq!(count(&all, "Clash"), 1, "{all:#?}");
    assert_eq!(count(&all, "Contact"), 6, "{all:#?}");
    // The clash row clicked: its depth (20, the jaw's thickness the screw
    // goes through) and volume (pi 6^2 20).
    let reading = |h: &H, key: &str| match row(h, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    };
    let clash_row = all.iter().find(|t| t.contains("Clash")).unwrap().clone();
    let at = tree_or_label(&h, &clash_row);
    pause(&mut h);
    click_at(&mut h, at);
    h.run_steps(3);
    let depth = reading(&h, "f_clash_depth");
    let volume = reading(&h, "f_clash_volume");
    assert!((depth - 20.0).abs() < 1e-3, "depth {depth}");
    assert!(
        (volume - 720.0 * PI).abs() < 1e-3 * 720.0 * PI,
        "volume {volume}"
    );

    // Clearance 15 adds the four pairs nearer than that: the screw over
    // the base (9), the pins to the long pin (sqrt(325) - 8 each) and the
    // handle beyond the base's end (10).
    choose(&mut h, "Type", "Clearance + Contact + Clash");
    type_into(&mut h, "Clearance", "15");
    let near_all = report(&mut h);
    assert_eq!(near_all.len(), 11, "{near_all:#?}");
    let mut gaps: Vec<f64> = Vec::new();
    for text in near_all.iter().filter(|t| t.contains("Clearance")) {
        let at = tree_or_label(&h, text);
        pause(&mut h);
        click_at(&mut h, at);
        h.run_steps(3);
        gaps.push(reading(&h, "f_clash_distance"));
    }
    gaps.sort_by(f64::total_cmp);
    let pin = 325f64.sqrt() - 8.0;
    for (got, want) in gaps.iter().zip([9.0, 10.0, pin, pin]) {
        assert!((got - want).abs() < 1e-3, "{gaps:?}");
    }
    choose(&mut h, "Type", "Contact + Clash");

    // Inside one selection: the handle's sub-product alone, nothing.
    choose(&mut h, "Between", "Inside one selection");
    let r = scrolled_to_row(&mut h, "Product2 (Product2.1)");
    pause(&mut h);
    click_at(&mut h, r);
    h.run_steps(3);
    let inside = report(&mut h);
    assert!(inside.is_empty(), "{inside:#?}");
    // Selection against all: the screw, its clash and its contact.
    choose(&mut h, "Between", "Selection against all");
    let r = scrolled_to_row(&mut h, "VB-300 (VB-300.1)");
    pause(&mut h);
    click_at(&mut h, r);
    h.run_steps(3);
    let screw = report(&mut h);
    assert_eq!(screw.len(), 2, "{screw:#?}");
    assert!(screw.iter().all(|t| t.contains("VB-300.1")), "{screw:#?}");
    // Between two selections: the base and the first pin, one contact.
    choose(&mut h, "Between", "Between two selections");
    for name in ["VB-100 (VB-100.1)", "VB-400 (VB-400.1)"] {
        let r = scrolled_to_row(&mut h, name);
        pause(&mut h);
        click_at(&mut h, r);
        h.run_steps(3);
    }
    let two = report(&mut h);
    assert_eq!(two.len(), 1, "{two:#?}");
    assert!(two[0].starts_with("Contact"), "{two:#?}");
    press(&mut h, "OK");
    h.run_steps(3);

    // ---- Manipulation with Stop on clash: the handle dragged along -X
    // into the base stops where it touches: its end at x 160, or within
    // the contact band past it (a slab of 0.4 thickness 2V/A is still a
    // contact, about 0.43 deep for the 10 x 10 end).
    let before = translation(&h, "Product2.1");
    press(&mut h, "Manipulation");
    h.run_steps(3);
    choose(&mut h, "Move", "Drag along X axis");
    choose(&mut h, "Clash detection", "Stop on clash");
    let grab = DVec3::new(210.0, 25.0, 10.0);
    pause(&mut h);
    let (from, to) = (
        super::harness_parts_tests::screen(&h, grab),
        super::harness_parts_tests::screen(&h, grab - DVec3::X * 40.0),
    );
    drag(&mut h, from, to);
    let stopped = translation(&h, "Product2.1");
    assert!(
        stopped.x < 160.0 + 1e-6 && stopped.x > 159.5,
        "stopped at {stopped}"
    );
    assert_eq!((stopped.y, stopped.z), (before.y, before.z));
    press(&mut h, "OK");
    h.run_steps(3);

    // ---- Measure Between the fixed jaw's top (z 60, x 0..20) and the
    // groove floor of the moving jaw (z 45, x 66..74).
    h.state_mut().session.click_empty();
    h.run_steps(3);
    // The fixed jaw's top on its -y side, clear of the dialog (upper right).
    let (a, b) = (DVec3::new(15.0, 10.0, 60.0), DVec3::new(70.0, 35.0, 45.0));
    // From the top both faces are seen whole.
    press(&mut h, "Measure Between");
    h.run_steps(3);
    press(&mut h, "Top View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    pick3d(&mut h, a);
    pick3d(&mut h, b);
    h.run_steps(5);
    let reading = |h: &H, key: &str| match row(h, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    };
    let d = reading(&h, "f_m_distance");
    // The least distance between the two bounded faces: their nearest
    // edges are 46 apart in x and 15 in z.
    assert!((d - 2341f64.sqrt()).abs() < 1e-6, "jaw to groove {d}");
    let angle = reading(&h, "f_m_angle");
    assert!(angle.abs() < 1e-9, "the tops are parallel: {angle}");
    press(&mut h, "OK");
    h.run_steps(3);

    // ---- A conflict on purpose: the moving jaw fixed too, and an Offset
    // of 20 between the two faces that are 15 apart. Update All
    // cannot hold both: the two are named; the offset deleted, all hold.
    let at = scrolled_to_row(&mut h, "Part2 (Part2.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);
    // Still from the top, where both faces were picked for the measure.
    // Zoomed on the two, as a person does: the 8 wide groove floor is a
    // few pixels across in the whole view, where its own straight edges
    // take the click.
    constrain_in(&mut h, "Offset Constraint", a, b, true);
    let now = value(&h, "f_asm_offset");
    assert!((now + 15.0).abs() < 1e-6, "the jaws are {now} apart");
    type_into(&mut h, "Offset", "-20");
    press(&mut h, "OK");
    update_all(&mut h);
    // A message says so, and goes by itself.
    let notice = h.state().session.notice_text().unwrap_or_default();
    assert!(notice.contains("cannot all hold"), "{notice}");
    h.run_steps(3);
    // Both jaws are held in z (one by its Offset to the base, the other
    // fixed): the two Offsets are named, the rest hold.
    let states = |h: &H| -> Vec<(String, String)> {
        h.state()
            .session
            .constraints(p)
            .iter()
            .map(|k| (k.name.clone(), k.state.to_string()))
            .collect()
    };
    assert_eq!(states(&h).len(), 12, "every pair clicked was taken");
    for (name, state) in states(&h) {
        let expected = if ["Offset.1", "Offset.5"].contains(&name.as_str()) {
            "conflicting"
        } else {
            "satisfied"
        };
        assert_eq!(state, expected, "{name}: {:?}", states(&h));
    }
    // The offset deleted from the tree, Update All: all hold again.
    // The tree is long now: the wheel over it brings its end into view.
    let tree = h.state().bar.tree.expect("the tree");
    h.event(egui::Event::PointerMoved(tree.center()));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(10);
    let at = scrolled_to_row(&mut h, "Offset.5 (VB-200.1, Part2.1)");
    pause(&mut h);
    click_at(&mut h, at);
    key(&mut h, Key::Delete);
    h.run_steps(5);
    update_all(&mut h);
    let after = states(&h);
    assert_eq!(after.len(), 11, "{after:?}");
    assert!(after.iter().all(|(_, s)| s == "satisfied"), "{after:?}");
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
}

/// A product's components hide what is behind them (the dashed measure lines,
/// the middle-click centre and the tests' visibility all ask what the view
/// draws; a component is not a feature of the product, and was taken as not
/// drawn).
#[test]
fn a_component_hides_what_is_behind_it() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    // The fixed jaw stands on the base's -x end, both at the origin.
    existing(&mut h, &files, "Product1", &[BASE, FIXED_JAW]);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let v = &h.state().viewport;
    let s = &h.state().session;
    // Inside the jaw, on the base's top: hidden by the jaw.
    assert!(v.is_hidden(s, DVec3::new(10.0, 30.0, 20.0)));
    // On the jaw's top and on the base's top beyond it: in sight.
    assert!(!v.is_hidden(s, DVec3::new(10.0, 30.0, 40.0)));
    assert!(!v.is_hidden(s, DVec3::new(100.0, 30.0, 20.0)));
}

/// An Angle constraint between two parts and the angle measured between them.
/// The base is fixed; the jaw's +x face is set at 30 degrees to the base's +x
/// face (Sector 1), Update All turns the jaw, and Measure Between the two faces
/// reads the same angle.
#[test]
fn angle_between_parts_and_its_measure() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE, FIXED_JAW]);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "VB-100 (VB-100.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);

    // The jaw's +x face above the base's top, and the base's +x end.
    let (jaw, end) = (DVec3::new(20.0, 30.0, 32.0), DVec3::new(160.0, 30.0, 10.0));
    constrain(&mut h, "Angle Constraint", jaw, end);
    type_into(&mut h, "Angle", "30");
    press(&mut h, "OK");
    h.run_steps(5);
    update_all(&mut h);
    let p = product(&h);
    let states: Vec<String> = h
        .state()
        .session
        .constraints(p)
        .iter()
        .map(|k| format!("{} {}", k.name, k.state))
        .collect();
    assert!(
        states.iter().all(|s| s.ends_with(" satisfied")),
        "{states:?}"
    );
    // The jaw's +x normal is its placement's first column: its x part is
    // the cosine of the angle to the base's +x normal.
    let c = component(&h, "VB-200.1");
    let placed = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|k| k.id == c)
        .unwrap()
        .placement;
    let cos = placed.rotation[0][0];
    assert!(
        (cos - 30f64.to_radians().cos()).abs() < 1e-6,
        "the jaw is at {} degrees",
        cos.acos().to_degrees()
    );

    // Measure Between the same two faces, where the jaw's face is now.
    let r = placed.rotation;
    let tr = DVec3::from_array(placed.translation);
    let turned = |q: DVec3| {
        DVec3::new(
            r[0][0] * q.x + r[0][1] * q.y + r[0][2] * q.z,
            r[1][0] * q.x + r[1][1] * q.y + r[1][2] * q.z,
            r[2][0] * q.x + r[2][1] * q.y + r[2][2] * q.z,
        ) + tr
    };
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Measure Between");
    h.run_steps(3);
    pick3d(&mut h, turned(jaw));
    pick3d(&mut h, end);
    h.run_steps(5);
    let angle = match row(&h, "f_m_angle") {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("f_m_angle: {other:?}"),
    };
    // Readings of angles are in radians. Between two planes the measure
    // gives the angle or its supplement.
    let degrees = angle.to_degrees();
    assert!(
        (degrees - 30.0).abs() < 1e-6 || (degrees - 150.0).abs() < 1e-6,
        "measured {degrees}"
    );
    press(&mut h, "OK");
    h.run_steps(3);
}

/// The import round trip: a STEP assembly written by another program
/// (crates/kangal-core/tests/step/two_part_product.stp: a plate 80 x 40 x 10 and
/// two pins R5, 30 long, standing on its top at (20, 20) and (60, 20)) opened
/// as a product with File > Open; Check Clash on the imported parts; a Fix and
/// an Offset on them; undo and redo of the Offset. The STL mesh, the Save
/// cascade and a moved part file found by its id are still to come.
#[test]
fn step_assembly_opened_constrained_and_clash_checked() {
    let files = MemoryFiles::default();
    *files.foreign_open.borrow_mut() = Some((
        "two_part_product.stp".into(),
        include_bytes!("../../kangal-core/tests/step/two_part_product.stp").to_vec(),
    ));
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "Open...");
    h.run_steps(30);
    let p = product(&h);
    let mut names = instances(&h);
    names.sort();
    assert_eq!(names, ["Pin.1", "Pin.2", "Plate.1"], "{names:?}");
    near(
        translation(&h, "Pin.1"),
        DVec3::new(20.0, 20.0, 10.0),
        "Pin.1",
    );
    near(
        translation(&h, "Pin.2"),
        DVec3::new(60.0, 20.0, 10.0),
        "Pin.2",
    );
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);

    // Check Clash between all: the two pins stand on the plate, nothing
    // goes into anything.
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Clash");
    h.run_steps(3);
    press(&mut h, "Apply");
    h.run_steps(30);
    let texts: Vec<String> = {
        let s = &h.state().session;
        s.list_rows("f_clash_results")
            .iter()
            .map(|r| s.list_row_text(r))
            .collect()
    };
    assert_eq!(texts.len(), 2, "{texts:#?}");
    assert!(texts.iter().all(|t| t.contains("Contact")), "{texts:#?}");
    press(&mut h, "OK");
    h.run_steps(3);

    // The plate fixed; an Offset of a pin's top to the plate's top: the
    // first plane's normal is +z, the plate's top 30 below it.
    let at = scrolled_to_row(&mut h, "Plate (Plate.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);
    constrain(
        &mut h,
        "Offset Constraint",
        DVec3::new(22.0, 20.0, 40.0),
        DVec3::new(40.0, 5.0, 10.0),
    );
    let now = value(&h, "f_asm_offset");
    assert!((now + 30.0).abs() < 1e-6, "pin top to plate top {now}");
    press(&mut h, "OK");
    h.run_steps(5);
    update_all(&mut h);
    let count = |h: &H| h.state().session.constraints(p).len();
    assert_eq!(count(&h), 2);
    assert!(h
        .state()
        .session
        .constraints(p)
        .iter()
        .all(|k| k.state == "satisfied"));
    near(
        translation(&h, "Pin.1"),
        DVec3::new(20.0, 20.0, 10.0),
        "Pin.1 stays",
    );

    // Undo takes the Offset away (an Update with nothing to move may be a
    // step of its own), redo brings it back.
    let mut undone = 0;
    while count(&h) > 1 && undone < 3 {
        key_mod(&mut h, egui::Modifiers::COMMAND, Key::Z);
        h.run_steps(5);
        undone += 1;
    }
    assert_eq!(count(&h), 1, "undo leaves the Fix");
    for _ in 0..undone {
        key_mod(&mut h, egui::Modifiers::COMMAND, Key::Y);
        h.run_steps(5);
    }
    assert_eq!(count(&h), 2, "redo brings the Offset back");
}

/// A planar angle. The base fixed; the jaw's +x face at 30 degrees to the
/// base's +x face about the jaw's upright edge at x 20, y 0: the jaw turns
/// about z only.
#[test]
fn planar_angle_turns_the_jaw_about_its_edge() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE, FIXED_JAW]);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "VB-100 (VB-100.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);

    let (jaw, end) = (DVec3::new(20.0, 30.0, 32.0), DVec3::new(160.0, 30.0, 10.0));
    constrain(&mut h, "Angle Constraint", jaw, end);
    // Planar angle: the Axis box becomes active; the jaw's upright edge
    // is picked for it.
    choose(&mut h, "Type", "Planar angle");
    h.run_steps(3);
    pick3d(&mut h, DVec3::new(20.0, 0.0, 30.0));
    h.run_steps(3);
    type_into(&mut h, "Angle", "30");
    press(&mut h, "OK");
    h.run_steps(5);
    update_all(&mut h);
    let p = product(&h);
    let list = h.state().session.constraints(p);
    assert_eq!(list.len(), 2, "Fix and the angle");
    assert!(list.iter().all(|k| k.state == "satisfied"));
    let c = component(&h, "VB-200.1");
    let placed = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|k| k.id == c)
        .unwrap()
        .placement;
    let r = placed.rotation;
    assert!((r[2][2] - 1.0).abs() < 1e-6, "turned about z only: {r:?}");
    assert!(
        (r[0][0] - 30f64.to_radians().cos()).abs() < 1e-6,
        "at {} degrees",
        r[0][0].acos().to_degrees()
    );
}

/// An STL mesh in a product. File > Import is not offered on the product itself
/// (a mesh goes into a part); a New Part edited in context takes it through the
/// Import STL dialog. The harness starts with Part1 open, so the New Part is
/// Part2.
#[test]
fn an_stl_mesh_goes_into_a_part_of_the_product() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE]);
    let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 10 0 0\nvertex 0 10 0\nendloop\nendfacet\nendsolid t\n";
    // On the product, Import is not offered (a mesh goes into a part).
    assert!(
        !h.state().session.enabled("import"),
        "no Import on a product"
    );
    // A New Part, double-clicked: edited in context; Import there.
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "New Part");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    let at = scrolled_to_row(&mut h, "Part2 (Part2.1)");
    pause(&mut h);
    double_click(&mut h, at);
    h.run_steps(20);
    *files.foreign.borrow_mut() = Some(("plate.stl".into(), stl.as_bytes().to_vec()));
    menu(&mut h, "File", "Import...");
    h.run_steps(10);
    press(&mut h, "OK");
    h.run_steps(10);
    let s = &h.state().session;
    assert_eq!(s.error, None);
    assert!(s.notice_text().is_none());
    assert!(
        s.cx.doc
            .state
            .features
            .iter()
            .any(|f| matches!(f.kind, kangal_core::doc::FeatureKind::Mesh(_))),
        "the part holds the mesh"
    );
}

/// The Save cascade and a moved part file found by its id. A product of saved
/// parts and a New Part (Part2: the harness starts with Part1 open) is saved
/// with Save As into /work/vice: the new part is saved next to it. Closed; the
/// pin's file and the new part's file are renamed; the product reopened finds
/// both by their ids among the files next to it.
#[test]
fn save_cascade_and_parts_found_by_id_when_renamed() {
    let files = MemoryFiles::default();
    vice_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE, PIN]);
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "New Part");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    assert_eq!(instances(&h).len(), 3, "{:?}", instances(&h));

    // Save: the product goes where Save As says, the new part next to it.
    *files.save_as.borrow_mut() = Some("/work/vice/Vice.kproduct".into());
    key_mod(&mut h, egui::Modifiers::COMMAND, Key::S);
    h.run_steps(30);
    {
        let saved = files.files.borrow();
        assert!(
            saved.contains_key("/work/vice/Vice.kproduct"),
            "{:?}",
            saved.keys()
        );
        assert!(
            saved.contains_key("/work/vice/Part2.kpart"),
            "{:?}",
            saved.keys()
        );
    }
    assert!(h.state().session.documents().iter().all(|d| !d.modified));

    // Closed; two files renamed beside the product.
    key_mod(&mut h, egui::Modifiers::COMMAND, Key::W);
    h.run_steps(10);
    {
        let mut disk = files.files.borrow_mut();
        let part = disk.remove("/work/vice/Part2.kpart").unwrap();
        disk.insert("/work/vice/Jaw.kpart".into(), part);
        let pin = disk.remove(PIN).unwrap();
        disk.insert("/work/vice/Peg.kpart".into(), pin);
    }
    let text = files.files.borrow()["/work/vice/Vice.kproduct"].clone();
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some("/work/vice/Vice.kproduct".into());
    menu(&mut h, "File", "Open...");
    h.run_steps(40);
    let p = product(&h);
    let ws = &h.state().session;
    let infos = ws.components(p);
    assert_eq!(infos.len(), 3);
    for c in &infos {
        assert_eq!(format!("{:?}", c.status), "Loaded", "{}", c.instance);
    }
    let mut locations: Vec<String> = infos
        .iter()
        .filter_map(|c| ws.document(c.document?)?.location.clone())
        .collect();
    locations.sort();
    assert_eq!(
        locations,
        [BASE, "/work/vice/Jaw.kpart", "/work/vice/Peg.kpart"],
        "found by id"
    );
}

/// Explode on the STEP product (an 80 x 40 x 10 plate, two equal pins standing
/// on it at x = 20 and x = 60). Each component moves away from the centre of
/// the three box centres by Spread times its distance from it, so the pins, 40
/// apart, end 40 * (1 + Spread) apart, the offsets add up to nothing, and the
/// plate, below the centre, goes down. Cancel puts everything back; OK is one
/// undo step (Ctrl+Z).
#[test]
fn explode_the_plate_and_pins_and_put_them_back() {
    let files = MemoryFiles::default();
    *files.foreign_open.borrow_mut() = Some((
        "two_part_product.stp".into(),
        include_bytes!("../../kangal-core/tests/step/two_part_product.stp").to_vec(),
    ));
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "Open...");
    h.run_steps(30);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let names = ["Plate.1", "Pin.1", "Pin.2"];
    let start: Vec<DVec3> = names.iter().map(|n| translation(&h, n)).collect();
    let offsets = |h: &H| -> Vec<DVec3> {
        names
            .iter()
            .zip(&start)
            .map(|(n, s)| translation(h, n) - *s)
            .collect()
    };
    let check = |h: &H, spread: f64, what: &str| {
        let d = offsets(h);
        let apart = translation(h, "Pin.2") - translation(h, "Pin.1");
        near(apart, DVec3::new(40.0 * (1.0 + spread), 0.0, 0.0), what);
        near(d[0] + d[1] + d[2], DVec3::ZERO, what);
        assert!(d[0].z < -1.0, "{what}: the plate goes down: {d:?}");
        // The pins go up and sideways alike, apart only along x.
        let across = |v: DVec3| DVec3::new(0.0, v.y, v.z);
        near(across(d[1]), across(d[2]), what);
    };

    // Nothing selected: Explode takes the product itself and spreads it
    // at once, Spread 1.
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Explode");
    h.run_steps(10);
    assert_eq!(h.state().session.active_id(), Some("asm_explode"));
    assert!(h.state().session.error.is_none());
    check(&h, 1.0, "Spread 1");
    // Spread 0.5 typed: the pins come closer again.
    type_into(&mut h, "Spread", "0.5");
    h.run_steps(10);
    check(&h, 0.5, "Spread 0.5");
    // First level: the same here (no sub-product).
    choose(&mut h, "Depth", "First level");
    h.run_steps(10);
    check(&h, 0.5, "First level");
    // Cancel: every component back where it was.
    press(&mut h, "Cancel");
    h.run_steps(10);
    assert!(h.state().session.active_id().is_none());
    for (d, n) in offsets(&h).iter().zip(names) {
        near(*d, DVec3::ZERO, n);
    }

    // Again, OK: kept; Ctrl+Z takes the whole spread back in one step.
    press(&mut h, "Explode");
    h.run_steps(10);
    check(&h, 1.0, "Spread 1 again");
    press(&mut h, "OK");
    h.run_steps(10);
    assert!(h.state().session.active_id().is_none());
    check(&h, 1.0, "after OK");
    key_mod(&mut h, egui::Modifiers::COMMAND, Key::Z);
    h.run_steps(10);
    for (d, n) in offsets(&h).iter().zip(names) {
        near(*d, DVec3::ZERO, n);
    }
}
