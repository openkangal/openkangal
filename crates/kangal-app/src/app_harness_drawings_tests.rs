// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawings of realistic parts and of a product, made only by what a person
//! does in the window. The parts are built like those of
//! `app_harness_parts_tests.rs` (ribbon buttons, clicks in the 3D view, typed
//! values). The drawing is made with File > New Drawing and the DRAFTING
//! ribbon: parent views are clicked on the sheet, a section's cut line and a
//! detail's circle are clicked there too, View Properties is opened by a
//! double-click on the view's tree row, and Update comes from the drawing's row
//! in the tree. Export PDF and Export DXF come from the File menu, and the
//! drawing is saved with Ctrl+S, closed with Ctrl+W and opened again with File
//! > Open. The session is only read, for the checks.
//!
//! - Pillow block (holes, a mirrored hole, R5 fillets): the bore is
//!   changed from Ø20 to Ø24.
//! - Flanged shaft (a Shaft of a half profile, a root fillet, a hole
//!   mirrored in the flange): the flange holes go from Ø8 to Ø10.
//! - U-bracket (a typed U profile, R2 rounds on the upright tops, a
//!   cross hole through both uprights): the pad goes from 30 to 40.
//! - The plate-and-pins STEP product: Front and Isometric views show
//!   every instance.
//!
//! Each part's front view gets a length dimension on its longest line
//! (Dimensions, a click on the line, OK), which stays on its edge through
//! Update. The product's drawing gets its bill of material and Generate
//! Balloons on the isometric view.

use super::harness_parts_tests::{
    assert_near, assert_volume, choose, click3d, dimension, double_click, key, key_mod, pause,
    pick_edges, right_click, sketch_on_tree_plane, tree_row, type_into, type_keys, type_point,
    visible_on_x_circle, H,
};
use super::harness_vice_product_tests::instances;
use super::tests::{click_at, harness_with, menu, press};
use crate::files::MemoryFiles;
use eframe::egui::{Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use kangal_core::command::FieldValue;
use kangal_core::drawing::{CachedKind, CachedPrim, View, ViewCache};
use kangal_core::drawing_annot::{AnnotKind, TableContent, Target};
use kangal_core::kernel::geom::Plane;
use kangal_core::workspace::DocumentId;
use kangal_core::{DVec2, DVec3};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::ops::RangeInclusive;

// ---------------------------------------------------------------- helpers

/// The share of the canvas the paper takes after a fit (sheet_canvas.rs,
/// `FIT_MARGIN`).
const FIT_MARGIN: f64 = 0.92;

/// Where the sheet point `p` (mm) is on screen. The canvas fits a new paper
/// size and is not panned or zoomed in these tests, so its mapping follows from
/// its rectangle and the paper. The point must be on the canvas and not under
/// the dialog or the tree.
pub(super) fn sheet_px(h: &H, p: DVec2) -> Pos2 {
    let size = h
        .state()
        .session
        .drawing_sheet()
        .expect("a drawing is active")
        .size;
    let rect = h.state().sheet_canvas.rect();
    let zoom = (rect.width() as f64 / size.x).min(rect.height() as f64 / size.y) * FIT_MARGIN;
    let c = rect.center();
    let pos = Pos2::new(
        c.x + ((p.x - size.x / 2.0) * zoom) as f32,
        c.y - ((p.y - size.y / 2.0) * zoom) as f32,
    );
    assert!(rect.contains(pos), "{p} is off the sheet canvas");
    assert!(
        !h.state().dialog_rect.contains(pos),
        "{p} is under the dialog: a person cannot click it"
    );
    if let Some(tree) = h.state().bar.tree {
        assert!(!tree.contains(pos), "{p} is under the tree");
    }
    pos
}

/// A click on the sheet at `p` (mm).
pub(super) fn click_sheet(h: &mut H, p: DVec2) {
    pause(h);
    let pos = sheet_px(h, p);
    click_at(h, pos);
}

/// The view named `name` of the active drawing.
pub(super) fn view<'a>(h: &'a H, name: &str) -> &'a View {
    let d = h.state().session.cx.doc.drawing().expect("a drawing");
    d.views().find(|v| v.name == name).unwrap_or_else(|| {
        let names: Vec<&str> = d.views().map(|v| v.name.as_str()).collect();
        panic!("no view {name} in {names:?}")
    })
}

/// The names of the views of the active drawing, in order.
pub(super) fn view_names(h: &H) -> Vec<String> {
    let d = h.state().session.cx.doc.drawing().expect("a drawing");
    d.views().map(|v| v.name.clone()).collect()
}

/// Where the model point `p` lands on the sheet in view `name`.
pub(super) fn on_view(h: &H, name: &str, p: DVec3) -> DVec2 {
    let v = view(h, name);
    v.to_sheet(v.frame.view_frame().to_plane(p))
}

/// A click in the middle of view `name` on the sheet.
pub(super) fn click_view(h: &mut H, name: &str) {
    let rect = h
        .state()
        .session
        .drawing_views()
        .into_iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("view {name} is not on the sheet"));
    click_sheet(h, (rect.min + rect.max) / 2.0);
}

/// The ribbon button `label`: the topmost of the widgets so labelled (the
/// 3D view's Front View and Isometric View in the bottom bar share the
/// DRAFTING ribbon's names).
pub(super) fn ribbon(h: &mut H, label: &str) {
    let pos = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap_or_else(|| panic!("no button {label}"))
        .center();
    pause(h);
    click_at(h, pos);
    // The dialog it opens is laid out once to size it, then placed: a
    // person reads it before clicking in it.
    h.run_steps(5);
}

/// The text `text` in the open dialog (a row of a list), clicked.
pub(super) fn dialog_text(h: &mut H, text: &str) {
    let dialog = h.state().dialog_rect.expand(2.0);
    let pos = h
        .get_all_by_label(text)
        .map(|n| n.rect())
        .find(|r| dialog.contains(r.center()))
        .unwrap_or_else(|| panic!("no {text} in the dialog"))
        .center();
    pause(h);
    click_at(h, pos);
}

/// The entry `label` of the contextual menu opened by a right click at
/// `at`: the entry so labelled nearest to the click (the ribbon's Update
/// All is far from it).
fn context_entry(h: &mut H, at: Pos2, label: &str) {
    right_click(h, at);
    let prefix = format!("{label} ");
    let pos = h
        .get_all_by_role(eframe::egui::accesskit::Role::Button)
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l == label || l.starts_with(&prefix))
        })
        .map(|n| n.rect().center())
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
        .unwrap_or_else(|| panic!("no menu entry {label}"));
    click_at(h, pos);
    h.run_steps(5);
}

/// Window > the document `id`, as the Window menu lists it ("2  Part1*").
fn window_to(h: &mut H, id: DocumentId) {
    let label = {
        let docs = h.state().session.documents();
        let (i, d) = docs
            .iter()
            .enumerate()
            .find(|(_, d)| d.id == id)
            .expect("the document is open");
        let mark = if d.modified { "*" } else { "" };
        format!("{}  {}{mark}", i + 1, d.name)
    };
    press(h, "Window");
    press(h, &label);
    h.run_steps(10);
    assert_eq!(h.state().session.active_document(), Some(id));
}

/// The active command is `id`, with no refusal shown.
pub(super) fn running(h: &H, id: &str) {
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some(id));
    assert!(s.error.is_none(), "{id}: {:?}", s.error);
}

/// No command runs and none was refused: the last OK made what it should.
pub(super) fn done(h: &H, step: &str) {
    let s = &h.state().session;
    assert!(s.error.is_none(), "{step}: {:?}", s.error);
    assert_eq!(
        s.active_id(),
        None,
        "{step}: a dialog is still open: {:?}",
        s.dialog()
    );
}

/// The texts of the drawing's tree rows.
pub(super) fn tree_texts(h: &H) -> Vec<String> {
    h.state()
        .session
        .drawing_tree()
        .into_iter()
        .map(|r| r.text)
        .collect()
}

/// The points that bound a stored edge (its ends, an arc's ends, a
/// circle's box).
fn edge_points(p: &CachedPrim) -> Vec<DVec2> {
    match p {
        CachedPrim::Line { a, b } => vec![DVec2::from_array(*a), DVec2::from_array(*b)],
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let c = DVec2::from_array(*center);
            [*start, *end]
                .iter()
                .map(|t| c + DVec2::new(t.cos(), t.sin()) * *radius)
                .collect()
        }
        CachedPrim::Circle { center, radius } => {
            let c = DVec2::from_array(*center);
            vec![c - DVec2::splat(*radius), c + DVec2::splat(*radius)]
        }
        CachedPrim::Polyline { points, .. } => {
            points.iter().map(|p| DVec2::from_array(*p)).collect()
        }
    }
}

/// The cache view `v` would have if projected now from its open source:
/// what Update must leave.
fn fresh_projection(h: &H, v: &View) -> ViewCache {
    let s = &h.state().session;
    let id = v.source.as_deref().expect("the view shows a document");
    let r = s
        .drawing_sources()
        .get(id)
        .unwrap_or_else(|| panic!("{} : its document is not open", v.name));
    let mut cache = kangal_core::drawing_view::project_source(v, r).expect("the view projects");
    cache.fingerprint = Some(r.fingerprint.clone());
    cache
}

/// The edges of every view, by name.
fn all_edges(h: &H) -> BTreeMap<String, ViewCache> {
    let d = h.state().session.cx.doc.drawing().expect("a drawing");
    d.views()
        .map(|v| (v.name.clone(), v.cache.clone()))
        .collect()
}

// --------------------------------------------- the drawing of a part

/// What a part's drawing needs: where to cut A-A in the front view (two
/// model points, the line between their projections), the view a detail
/// is taken from with the model point at its centre and its radius, the
/// least number of hatched areas the cut makes, and the edge counts each
/// view must fall within.
struct Sheet {
    cut: [DVec3; 2],
    detail_parent: &'static str,
    detail_centre: DVec3,
    detail_radius: f64,
    hatch_min: usize,
    edges: &'static [(&'static str, RangeInclusive<usize>)],
}

/// The six views of every part drawing, in the order they are made.
const VIEWS: [&str; 6] = [
    "Front view",
    "Left view",
    "Top view",
    "Isometric view",
    "Section view A-A",
    "Detail B",
];

/// File > New Drawing on A3 landscape, then the Front view, the Left and
/// Top projections, the Isometric view, Section A-A and Detail B, each
/// checked as it is made; then the whole drawing checked; then Export PDF
/// and Export DXF. Returns the drawing's document.
fn draw_part(h: &mut H, files: &MemoryFiles, sheet: &Sheet) -> DocumentId {
    // File > New Drawing: its setup dialog, A3 landscape.
    menu(h, "File", "New Drawing");
    h.run_steps(5);
    running(h, "drw_new_drawing");
    choose(h, "Format", "A3 ISO");
    choose(h, "Orientation", "Landscape");
    press(h, "OK");
    h.run_steps(10);
    done(h, "New Drawing");
    let dwg = h.state().session.active_document().expect("the drawing");
    assert!(h.state().session.is_drawing());
    assert_eq!(
        h.state().session.drawing_sheet().unwrap().size,
        DVec2::new(420.0, 297.0),
        "A3 landscape"
    );

    // Front View: the part is the only document, ZX (the model's front)
    // the default plane.
    ribbon(h, "Front View");
    running(h, "drw_front_view");
    assert_eq!(h.state().session.list_rows("f_drw_source").len(), 1);
    press(h, "OK");
    h.run_steps(5);
    done(h, "Front View");
    assert!(!view(h, "Front view").cache.edges.is_empty(), "projected");

    // Projection View from the front, clicked on the sheet: Left (the
    // default), then Top.
    ribbon(h, "Projection View");
    running(h, "drw_projection_view");
    click_view(h, "Front view");
    press(h, "OK");
    h.run_steps(5);
    done(h, "Left view");
    let (front, left) = (view(h, "Front view"), view(h, "Left view"));
    assert!(
        left.position().x > front.position().x,
        "first angle: the view from the left goes right of the front"
    );
    assert!((left.position().y - front.position().y).abs() < 1e-6);
    ribbon(h, "Projection View");
    click_view(h, "Front view");
    choose(h, "Seen from", "Top");
    press(h, "OK");
    h.run_steps(5);
    done(h, "Top view");
    let (front, top) = (view(h, "Front view"), view(h, "Top view"));
    assert!(top.position().y < front.position().y, "top view below");
    assert!((top.position().x - front.position().x).abs() < 1e-6);

    // Isometric View of the front.
    ribbon(h, "Isometric View");
    running(h, "drw_isometric_view");
    click_view(h, "Front view");
    press(h, "OK");
    h.run_steps(5);
    done(h, "Isometric view");

    // Section A-A: the front clicked, then the two ends of the cut line.
    ribbon(h, "Section View");
    running(h, "drw_section_view");
    click_view(h, "Front view");
    assert!(
        h.state().session.drawing_wants_point(),
        "the cut line is clicked on the sheet"
    );
    let a = on_view(h, "Front view", sheet.cut[0]);
    let b = on_view(h, "Front view", sheet.cut[1]);
    click_sheet(h, a);
    click_sheet(h, b);
    h.run_steps(5);
    if h.state().session.error == Some("err_drw_no_room") {
        press(h, "Place them all the same");
        h.run_steps(5);
    }
    done(h, "Section view A-A");
    let s = view(h, "Section view A-A");
    assert_eq!(s.ident, "A");
    assert!(
        s.cache.hatch.len() >= sheet.hatch_min,
        "the cut is hatched: {} areas",
        s.cache.hatch.len()
    );

    // Detail B of a fillet: its parent clicked, then the circle's centre
    // and a point of it.
    ribbon(h, "Detail View");
    running(h, "drw_detail_view");
    click_view(h, sheet.detail_parent);
    let parent = view(h, sheet.detail_parent);
    let q = parent.frame.view_frame().to_plane(sheet.detail_centre);
    let (c, edge) = (
        parent.to_sheet(q),
        parent.to_sheet(q + DVec2::new(sheet.detail_radius, 0.0)),
    );
    click_sheet(h, c);
    click_sheet(h, edge);
    h.run_steps(5);
    done(h, "Detail B");
    let d = view(h, "Detail B");
    assert_eq!(d.scale, 2.0, "twice its parent's scale");

    check_drawing(h, sheet);
    export(h, files);
    dwg
}

/// The drawing's views, tree, strokes and the default settings.
fn check_drawing(h: &mut H, sheet: &Sheet) {
    assert_eq!(view_names(h), VIEWS);
    assert_eq!(h.state().session.drawing_views().len(), VIEWS.len());
    // The tree: the drawing, its sheet, the views; each row on screen.
    let texts = tree_texts(h);
    assert_eq!(texts[1], "Sheet.1");
    assert_eq!(&texts[2..], VIEWS);
    for name in VIEWS {
        tree_row(h, name);
    }
    // Every view: hidden lines off (no hidden edge kept), its edge count
    // in range. The defaults on a new view: hidden lines off, fillet
    // boundaries (smooth edges) and silhouettes drawn.
    for (name, range) in sheet.edges {
        let v = view(h, name);
        assert!(!v.hidden_lines, "{name}: hidden lines start off");
        assert!(
            !v.axes && !v.center_marks && !v.threads,
            "{name}: no dress-up"
        );
        assert!(
            v.cache.edges.iter().all(|e| e.visible),
            "{name}: a hidden edge is drawn"
        );
        let n = v.cache.edges.len();
        assert!(range.contains(&n), "{name}: {n} edges, not in {range:?}");
    }
    let iso = view(h, "Isometric view");
    assert!(
        iso.cache.edges.iter().any(|e| e.kind == CachedKind::Smooth),
        "the fillet boundaries are drawn"
    );
    // View Properties from a double-click on the front's row: the same.
    let row = tree_row(h, "Front view");
    double_click(h, row);
    running(h, "drw_view_properties");
    let value = |h: &H, key: &str| super::harness_parts_tests::row(h, key);
    for key in [
        "f_drw_hidden_lines",
        "f_drw_axes",
        "f_drw_center_marks",
        "f_drw_threads",
    ] {
        assert!(
            matches!(value(h, key), Some(FieldValue::Bool(false))),
            "{key}: {:?}",
            value(h, key)
        );
    }
    press(h, "Cancel");
    h.run_steps(3);
    done(h, "View Properties");
    // Dimensions: a click on the longest line of the first view that has
    // one (a shaft seen from the side shows its circles edge-on, not as
    // lines), OK places it off the line. It measures the line.
    let (name, (a, b)) = VIEWS
        .iter()
        .find_map(|name| Some((*name, longest_line(h, name)?)))
        .expect("a view with a line");
    ribbon(h, "Dimensions");
    running(h, "drw_dimension");
    let mid = view(h, name).to_sheet((a + b) / 2.0);
    click_sheet(h, mid);
    running(h, "drw_dimension");
    press(h, "OK");
    h.run_steps(5);
    done(h, "Dimensions");
    let v = view(h, name);
    assert_eq!(v.dimensions.len(), 1, "one dimension");
    let label = v.dimensions[0].label();
    let value: f64 = label.parse().unwrap_or_else(|_| panic!("{label}"));
    assert!(
        (value - a.distance(b)).abs() < 0.01,
        "{label} is the length {}",
        a.distance(b)
    );
}

/// The longest line of view `name` that comes from a model edge, in the
/// view's plane (model mm).
pub(super) fn longest_line(h: &H, name: &str) -> Option<(DVec2, DVec2)> {
    view(h, name)
        .cache
        .edges
        .iter()
        .filter(|e| e.source.is_some())
        .filter_map(|e| match e.prim {
            CachedPrim::Line { a, b } => Some((DVec2::from_array(a), DVec2::from_array(b))),
            _ => None,
        })
        .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
}

/// File > Export PDF... and Export DXF...: a PDF file, and a DXF file
/// with the six layers whose entities sit on the visible, text and hatch
/// layers.
fn export(h: &mut H, files: &MemoryFiles) {
    menu(h, "File", "Export PDF...");
    h.run_steps(5);
    let (name, bytes) = files.exported.borrow().clone().expect("exported");
    assert!(name.ends_with(".pdf"), "{name}");
    assert!(bytes.starts_with(b"%PDF"), "a PDF file");
    menu(h, "File", "Export DXF...");
    h.run_steps(5);
    let (name, bytes) = files.exported.borrow().clone().expect("exported");
    assert!(name.ends_with(".dxf"), "{name}");
    let text = String::from_utf8(bytes).expect("DXF is text");
    let lines: Vec<&str> = text.split("\r\n").collect();
    let pairs: Vec<(i32, &str)> = lines
        .chunks_exact(2)
        .filter_map(|c| Some((c[0].trim().parse().ok()?, c[1])))
        .collect();
    let has = |code: i32, value: &str| pairs.iter().any(|(c, v)| *c == code && *v == value);
    assert_eq!(pairs.last(), Some(&(0, "EOF")));
    for layer in ["VISIBLE", "HIDDEN", "AXIS", "PHANTOM", "HATCH", "TEXT"] {
        assert!(has(2, layer), "the layer {layer}");
    }
    for layer in ["VISIBLE", "TEXT", "HATCH"] {
        assert!(has(8, layer), "an entity on {layer}");
    }
    assert!(has(0, "HATCH"), "the section's hatching");
}

/// After the part changed: the drawing says it is out of date, Update
/// from the drawing's row in the tree projects every view again, the
/// views in `changed` show other strokes, and every view is what a fresh
/// projection gives.
fn update_after_change(
    h: &mut H,
    dwg: DocumentId,
    before: &BTreeMap<String, ViewCache>,
    changed: &[&str],
) {
    window_to(h, dwg);
    let s = &h.state().session;
    assert!(s.drawing_out_of_date(), "the part changed");
    let tree = s.drawing_tree();
    for name in VIEWS {
        let row = tree.iter().find(|r| r.text == name).expect("a view row");
        assert!(row.out_of_date, "{name} is marked to update");
        assert!(row.problem.is_some(), "{name} says why");
    }
    let root = tree[0].text.clone();
    let at = tree_row(h, &root);
    context_entry(h, at, "Update");
    assert!(!h.state().session.drawing_out_of_date(), "updated");
    assert!(h
        .state()
        .session
        .drawing_tree()
        .iter()
        .all(|r| !r.out_of_date));
    let after = all_edges(h);
    for name in changed {
        assert_ne!(
            before[*name].edges, after[*name].edges,
            "{name}: the strokes follow the part"
        );
    }
    for name in VIEWS {
        let v = view(h, name);
        assert_eq!(
            v.cache,
            fresh_projection(h, v),
            "{name}: Update gives a fresh projection"
        );
        assert!(
            v.dimensions.iter().all(|d| !d.lost),
            "{name}: its dimensions found their edges again"
        );
    }
}

/// Ctrl+S saves the drawing at `location`, Ctrl+W closes it, File > Open
/// opens it again: the same views, projected, and not out of date (its
/// part is still open).
fn save_close_reopen(h: &mut H, files: &MemoryFiles, location: &str) {
    let names = view_names(h);
    let edges = all_edges(h);
    *files.save_as.borrow_mut() = Some(location.into());
    key_mod(h, Modifiers::COMMAND, Key::S);
    h.run_steps(10);
    // Saved, the drawing is named after its file (its tree's top row).
    let texts = tree_texts(h);
    let file_name = location.rsplit('/').next().unwrap_or(location);
    let stem = file_name.split('.').next().unwrap_or(file_name);
    assert_eq!(texts[0], stem, "named after its file");
    let text = files
        .files
        .borrow()
        .get(location)
        .cloned()
        .expect("the drawing is saved where Save As says");
    assert!(!h.state().session.cx.doc.is_modified(), "saved");
    let open = h.state().session.documents().len();
    key_mod(h, Modifiers::COMMAND, Key::W);
    h.run_steps(10);
    assert_eq!(h.state().session.documents().len(), open - 1, "closed");
    assert!(!h.state().session.is_drawing(), "the part is active again");
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(location.into());
    menu(h, "File", "Open...");
    h.run_steps(30);
    let s = &h.state().session;
    assert!(s.is_drawing(), "the drawing is open again");
    assert_eq!(view_names(h), names);
    assert_eq!(tree_texts(h), texts);
    assert!(!s.drawing_out_of_date(), "its part is open and unchanged");
    for (name, cache) in &edges {
        assert_eq!(&view(h, name).cache.edges, &cache.edges, "{name}");
    }
}

/// Saves the active part at `location` with File > Save As.
fn save_part(h: &mut H, files: &MemoryFiles, location: &str) {
    *files.save_as.borrow_mut() = Some(location.into());
    menu(h, "File", "Save As...");
    h.run_steps(10);
    assert!(
        files.files.borrow().contains_key(location),
        "the part is saved"
    );
}

// --------------------------------------------------------------- Pillow block

const PILLOW: &str = "/work/f5/PillowBlock.kpart";
const PILLOW_DRAWING: &str = "/work/f5/PillowBlock.kdraw";

/// The pillow block, by mouse and keyboard: a base 120 x 40 x 15 (centred
/// rectangle, both sides dimensioned), a boss Ø40 x 25 on its top, the Ø`bore`
/// bore by Hole, a Ø10 mounting hole mirrored about yz, R5 fillets on the
/// base's four vertical edges. Returns its volume.
fn pillow_block(h: &mut H) -> f64 {
    sketch_on_tree_plane(h, "xy plane");
    press(h, "Centered Rectangle");
    super::harness_parts_tests::click_sketch(h, Plane::XY, 0.0, 0.0);
    super::harness_parts_tests::click_sketch(h, Plane::XY, 55.0, 18.0);
    dimension(h, Plane::XY, (20.0, -18.0), (20.0, -30.0), "120");
    dimension(h, Plane::XY, (60.0, 8.0), (75.0, 8.0), "40");
    press(h, "Finish Sketch");
    pause(h);
    press(h, "Pad");
    type_into(h, "Length", "15");
    key(h, Key::Enter);
    let base = 120.0 * 40.0 * 15.0;
    assert_volume(h, base, "base");

    press(h, "Sketch");
    click3d(h, DVec3::new(40.0, 10.0, 15.0));
    h.run_steps(60);
    let top = Plane {
        origin: DVec3::new(0.0, 0.0, 15.0),
        x: DVec3::X,
        y: DVec3::Y,
    };
    press(h, "Circle");
    super::harness_parts_tests::click_sketch(h, top, 0.0, 0.0);
    super::harness_parts_tests::click_sketch(h, top, 20.0, 0.0);
    dimension(h, top, (0.0, 20.0), (12.0, 30.0), "40");
    press(h, "Finish Sketch");
    pause(h);
    press(h, "Pad");
    type_into(h, "Length", "25");
    key(h, Key::Enter);
    let boss = PI * 20.0 * 20.0 * 25.0;
    assert_volume(h, base + boss, "boss");

    press(h, "Hole");
    click3d(h, DVec3::new(1.0, 0.5, 40.0));
    type_into(h, "Diameter", "20");
    choose(h, "Extension", "Up to last");
    press(h, "OK");
    let bore = PI * 10.0 * 10.0 * 40.0;
    assert_volume(h, base + boss - bore, "bore");

    press(h, "Hole");
    click3d(h, DVec3::new(45.0, 0.0, 15.0));
    type_into(h, "Diameter", "10");
    choose(h, "Extension", "Up to last");
    press(h, "OK");
    let mount = PI * 5.0 * 5.0 * 15.0;
    press(h, "Mirror");
    let yz = tree_row(h, "yz plane");
    pause(h);
    click_at(h, yz);
    press(h, "OK");
    assert_volume(h, base + boss - bore - 2.0 * mount, "mirrored hole");

    press(h, "Edge Fillet");
    type_into(h, "Radius", "5");
    let corners: Vec<DVec3> = [(60.0, 20.0), (-60.0, 20.0), (-60.0, -20.0), (60.0, -20.0)]
        .iter()
        .map(|&(x, y)| DVec3::new(x, y, 7.5))
        .collect();
    pick_edges(h, &corners);
    press(h, "OK");
    let fillets = 4.0 * (1.0 - PI / 4.0) * 25.0 * 15.0;
    let volume = base + boss - bore - 2.0 * mount - fillets;
    assert_volume(h, volume, "fillets");
    volume
}

/// The pillow block's drawing; the bore goes from Ø20 to Ø24.
#[test]
fn pillow_block_drawing_follows_a_bigger_bore() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    let volume = pillow_block(&mut h);
    save_part(&mut h, &files, PILLOW);
    let part = h.state().session.active_document().unwrap();

    let sheet = Sheet {
        // Across the front, down the middle: through the bore.
        cut: [DVec3::new(0.0, 0.0, -15.0), DVec3::new(0.0, 0.0, 55.0)],
        // The R5 round at the (60, 20) corner, seen from the top.
        detail_parent: "Top view",
        detail_centre: DVec3::new(55.0, 15.0, 15.0),
        detail_radius: 9.0,
        // The bore splits the cut in two.
        hatch_min: 2,
        edges: &[
            ("Front view", 4..=300),
            ("Left view", 4..=300),
            ("Top view", 8..=300),
            ("Isometric view", 12..=500),
            ("Section view A-A", 4..=300),
            ("Detail B", 1..=100),
        ],
    };
    let dwg = draw_part(&mut h, &files, &sheet);
    let iso = view(&h, "Isometric view");
    assert!(
        iso.cache
            .edges
            .iter()
            .any(|e| e.kind == CachedKind::Silhouette),
        "the boss's outline is drawn"
    );
    let before = all_edges(&h);

    // The bore Ø24: Hole.1 double-clicked in the part's tree.
    window_to(&mut h, part);
    let row = tree_row(&h, "Hole.1");
    double_click(&mut h, row);
    running(&h, "hole");
    type_into(&mut h, "Diameter", "24");
    press(&mut h, "OK");
    let wider = PI * (12.0 * 12.0 - 10.0 * 10.0) * 40.0;
    assert_volume(&h, volume - wider, "bore Ø24");
    update_after_change(
        &mut h,
        dwg,
        &before,
        &["Top view", "Isometric view", "Section view A-A"],
    );
    save_close_reopen(&mut h, &files, PILLOW_DRAWING);
}

// --------------------------------------------------------------- Flanged shaft

const SHAFT: &str = "/work/f5/FlangedShaft.kpart";
const SHAFT_DRAWING: &str = "/work/f5/FlangedShaft.kdraw";

/// Flanged shaft: a half profile typed into the value bar (flange Ø80 x 10, hub
/// Ø30 x 60) with its axis, Shaft; an R3 fillet in the root between hub and
/// flange; a Ø8 hole through the flange at radius 28, mirrored about zx. The
/// holes then go to Ø10.
#[test]
fn flanged_shaft_drawing_follows_bigger_holes() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Profile");
    for (x, y) in [
        (0.0, 0.0),
        (0.0, 40.0),
        (10.0, 40.0),
        (10.0, 15.0),
        (70.0, 15.0),
        (70.0, 0.0),
        (0.0, 0.0),
    ] {
        type_point(&mut h, x, y);
    }
    key(&mut h, Key::Escape);
    menu(&mut h, "CREATE", "Axis");
    type_point(&mut h, -10.0, 0.0);
    type_point(&mut h, 80.0, 0.0);
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Shaft");
    press(&mut h, "OK");
    let shaft = PI * 40.0 * 40.0 * 10.0 + PI * 15.0 * 15.0 * 60.0;
    assert_volume(&h, shaft, "shaft");

    // R3 in the root: Pappus, the spandrel (1 - pi/4) r^2 about the axis
    // at its centroid, (10 - 3 pi) / (12 - 3 pi) r out from the hub.
    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "3");
    let root = visible_on_x_circle(&h, 10.0, 15.0);
    pick_edges(&mut h, &[root]);
    press(&mut h, "OK");
    let r = 3.0;
    let centroid = 15.0 + r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    let fillet = 2.0 * PI * centroid * (1.0 - PI / 4.0) * r * r;
    assert_near(&h, shaft + fillet, 1e-5, "root fillet");

    // A Ø8 hole through the flange, clicked on its face at radius 28,
    // mirrored about zx.
    press(&mut h, "Hole");
    click3d(&mut h, DVec3::new(10.0, 28.0, 0.0));
    type_into(&mut h, "Diameter", "8");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    press(&mut h, "Mirror");
    let zx = tree_row(&h, "zx plane");
    pause(&mut h);
    click_at(&mut h, zx);
    press(&mut h, "OK");
    let holes = |d: f64| 2.0 * PI * (d / 2.0) * (d / 2.0) * 10.0;
    let volume = shaft + fillet - holes(8.0);
    assert_near(&h, volume, 1e-5, "flange holes");
    save_part(&mut h, &files, SHAFT);
    let part = h.state().session.active_document().unwrap();

    let sheet = Sheet {
        // Along the axis: through the axis and both flange holes.
        cut: [DVec3::new(-10.0, 0.0, 0.0), DVec3::new(80.0, 0.0, 0.0)],
        // The root fillet's outline in the front view.
        detail_parent: "Front view",
        detail_centre: DVec3::new(11.5, 0.0, 16.5),
        detail_radius: 6.0,
        hatch_min: 1,
        edges: &[
            ("Front view", 6..=300),
            ("Left view", 3..=300),
            ("Top view", 6..=300),
            ("Isometric view", 6..=500),
            ("Section view A-A", 4..=300),
            ("Detail B", 1..=100),
        ],
    };
    let dwg = draw_part(&mut h, &files, &sheet);
    let front = view(&h, "Front view");
    assert!(
        front
            .cache
            .edges
            .iter()
            .any(|e| e.kind == CachedKind::Silhouette),
        "the hub's and flange's outlines are drawn"
    );
    assert!(
        front
            .cache
            .edges
            .iter()
            .any(|e| e.kind == CachedKind::Smooth),
        "the root fillet's boundaries are drawn"
    );
    let before = all_edges(&h);

    // The holes Ø10: Hole.1 double-clicked in the part's tree; the mirror
    // follows.
    window_to(&mut h, part);
    let row = tree_row(&h, "Hole.1");
    double_click(&mut h, row);
    running(&h, "hole");
    type_into(&mut h, "Diameter", "10");
    press(&mut h, "OK");
    assert_near(&h, shaft + fillet - holes(10.0), 1e-5, "holes Ø10");
    update_after_change(
        &mut h,
        dwg,
        &before,
        &["Left view", "Isometric view", "Section view A-A"],
    );
    save_close_reopen(&mut h, &files, SHAFT_DRAWING);
}

// --------------------------------------------------------------- U-bracket

const BRACKET: &str = "/work/f5/UBracket.kpart";
const BRACKET_DRAWING: &str = "/work/f5/UBracket.kdraw";

/// The U-bracket's volume: a base 60 x 8 and two uprights 8 x 32 padded
/// `depth`, less four R2 rounds on the upright tops and a Ø10 hole
/// through both uprights.
fn u_bracket(depth: f64) -> f64 {
    let area = 60.0 * 8.0 + 2.0 * 8.0 * 32.0;
    area * depth - 4.0 * (1.0 - PI / 4.0) * 4.0 * depth - 2.0 * PI * 25.0 * 8.0
}

/// U-bracket: a U profile typed into the value bar, Pad 30 typed into the open
/// dialog, R2 rounds on the four vertical edges of the upright tops picked in
/// the view, a Ø10 hole clicked on the outer face of one upright, Up to last
/// through both. The pad then goes to 40.
#[test]
fn u_bracket_drawing_follows_a_longer_pad() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Profile");
    for (x, y) in [
        (0.0, 0.0),
        (60.0, 0.0),
        (60.0, 40.0),
        (52.0, 40.0),
        (52.0, 8.0),
        (8.0, 8.0),
        (8.0, 40.0),
        (0.0, 40.0),
        (0.0, 0.0),
    ] {
        type_point(&mut h, x, y);
    }
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    type_keys(&mut h, "30");
    key(&mut h, Key::Enter);
    assert_volume(&h, (60.0 * 8.0 + 2.0 * 8.0 * 32.0) * 30.0, "pad");

    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "2");
    let tops: Vec<DVec3> = [0.0, 8.0, 52.0, 60.0]
        .iter()
        .map(|&x| DVec3::new(x, 40.0, 15.0))
        .collect();
    pick_edges(&mut h, &tops);
    press(&mut h, "OK");

    press(&mut h, "Hole");
    press(&mut h, "Back View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(0.0, 28.0, 15.0));
    press(&mut h, "Isometric View");
    pause(&mut h);
    type_into(&mut h, "Diameter", "10");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    assert_volume(&h, u_bracket(30.0), "rounds and cross hole");
    save_part(&mut h, &files, BRACKET);
    let part = h.state().session.active_document().unwrap();

    let sheet = Sheet {
        // Level with the cross hole's axis, across the whole bracket.
        cut: [DVec3::new(-10.0, 0.0, 15.0), DVec3::new(70.0, 0.0, 15.0)],
        // The two rounds on the left upright's top, seen from the top.
        detail_parent: "Top view",
        detail_centre: DVec3::new(4.0, 38.0, 30.0),
        detail_radius: 9.0,
        // The hole parts each upright from the base.
        hatch_min: 2,
        edges: &[
            ("Front view", 4..=300),
            ("Left view", 4..=300),
            ("Top view", 8..=300),
            ("Isometric view", 12..=500),
            ("Section view A-A", 6..=300),
            ("Detail B", 1..=100),
        ],
    };
    let dwg = draw_part(&mut h, &files, &sheet);
    let before = all_edges(&h);

    // Pad.1 40: double-clicked in the part's tree, 40 typed.
    window_to(&mut h, part);
    let row = tree_row(&h, "Pad.1");
    double_click(&mut h, row);
    running(&h, "pad");
    type_keys(&mut h, "40");
    key(&mut h, Key::Enter);
    assert_volume(&h, u_bracket(40.0), "pad 40");
    update_after_change(
        &mut h,
        dwg,
        &before,
        &["Front view", "Left view", "Isometric view"],
    );
    save_close_reopen(&mut h, &files, BRACKET_DRAWING);
}

// --------------------------------------------------------------- Product

/// The plate-and-pins product (crates/kangal-core/tests/step/
/// two_part_product.stp: a plate 80 x 40 x 10 and two pins R5 x 30 on its top)
/// opened with File > Open; its drawing's Front and Isometric views show every
/// instance in place: each instance's solid has edges of its own inside its box
/// in the view.
#[test]
fn product_drawing_shows_every_instance() {
    let files = MemoryFiles::default();
    *files.foreign_open.borrow_mut() = Some((
        "two_part_product.stp".into(),
        include_bytes!("../../kangal-core/tests/step/two_part_product.stp").to_vec(),
    ));
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "Open...");
    h.run_steps(30);
    let mut names = instances(&h);
    names.sort();
    assert_eq!(names, ["Pin.1", "Pin.2", "Plate.1"]);
    let product = h.state().session.cx.doc.state.name.clone();

    menu(&mut h, "File", "New Drawing");
    h.run_steps(5);
    running(&h, "drw_new_drawing");
    choose(&mut h, "Format", "A3 ISO");
    choose(&mut h, "Orientation", "Landscape");
    press(&mut h, "OK");
    h.run_steps(10);
    done(&h, "New Drawing");

    // Front View of the product, chosen in the Document list.
    ribbon(&mut h, "Front View");
    running(&h, "drw_front_view");
    let row = {
        let s = &h.state().session;
        let texts: Vec<String> = s
            .list_rows("f_drw_source")
            .iter()
            .map(|r| s.list_row_text(r))
            .collect();
        texts
            .iter()
            .find(|t| t.contains(&product))
            .unwrap_or_else(|| panic!("no {product} in {texts:?}"))
            .clone()
    };
    dialog_text(&mut h, &row);
    press(&mut h, "OK");
    h.run_steps(5);
    done(&h, "Front View");
    ribbon(&mut h, "Isometric View");
    click_view(&mut h, "Front view");
    press(&mut h, "OK");
    h.run_steps(5);
    done(&h, "Isometric view");
    assert_eq!(view_names(&h), ["Front view", "Isometric view"]);

    for name in ["Front view", "Isometric view"] {
        let v = view(&h, name);
        assert!(v.cache.edges.iter().all(|e| e.visible), "{name}");
        let id = v.source.as_deref().expect("a source");
        let r = h
            .state()
            .session
            .drawing_sources()
            .get(id)
            .expect("the product is open");
        assert_eq!(r.link.name, product, "{name} shows the product");
        assert_eq!(r.solids.len(), 3, "{name}: one solid per instance");
        let frame = v.frame.view_frame();
        for (k, solid) in r.solids.iter().enumerate() {
            let b = kangal_core::drawing_source::bounds_of(std::slice::from_ref(solid))
                .expect("a solid has vertices");
            let (lo, hi) = kangal_core::drawing_view::bounds_in(&frame, b);
            let (lo, hi) = (lo - DVec2::splat(0.5), hi + DVec2::splat(0.5));
            let inside = |p: &DVec2| p.cmpge(lo).all() && p.cmple(hi).all();
            let own = v
                .cache
                .edges
                .iter()
                .filter(|e| edge_points(&e.prim).iter().all(inside))
                .count();
            assert!(own > 0, "{name}: instance {k} is not drawn");
        }
    }
    // The bill of material: both views show the product, so the front is
    // clicked (unless the new isometric view, still selected, was taken);
    // OK stands the list on the title block.
    ribbon(&mut h, "Bill of Material");
    running(&h, "drw_bom");
    if !h.state().session.drawing_wants_point() {
        click_view(&mut h, "Front view");
    }
    running(&h, "drw_bom");
    press(&mut h, "OK");
    h.run_steps(5);
    done(&h, "Bill of Material");
    let rows = {
        let d = h.state().session.cx.doc.drawing().expect("a drawing");
        let t = d.active().tables.first().expect("a table on the sheet");
        match &t.content {
            TableContent::Bom { view: v, rows, .. } => {
                assert!(d.view(*v).is_some(), "a view of the product");
                rows.clone()
            }
            other => panic!("{other:?}"),
        }
    };
    let quantity = |name: &str| {
        rows.iter()
            .find(|r| r.part_number.contains(name))
            .unwrap_or_else(|| panic!("no {name} in {rows:?}"))
            .quantity
    };
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(quantity("Plate"), 1);
    assert_eq!(quantity("Pin"), 2);
    // Generate Balloons on the isometric view: one balloon per row, on an
    // edge of an instance of that row, numbered as the row.
    ribbon(&mut h, "Generate Balloons");
    running(&h, "drw_generate_balloons");
    click_view(&mut h, "Isometric view");
    h.run_steps(5);
    done(&h, "Generate Balloons");
    let iso = view(&h, "Isometric view");
    let solid_rows = {
        let id = iso.source.as_deref().expect("a source");
        let s = &h.state().session;
        s.drawing_sources()
            .get(id)
            .expect("open")
            .solid_rows
            .clone()
    };
    let mut numbers: Vec<String> = Vec::new();
    for n in &iso.annotations {
        if let AnnotKind::Balloon {
            text,
            target: Target::Edge { edge, .. },
            ..
        } = &n.kind
        {
            let row = solid_rows[edge.edge[0]].expect("on a component");
            assert_eq!(*text, (row + 1).to_string(), "the balloon of row {row}");
            numbers.push(text.clone());
        }
    }
    numbers.sort();
    assert_eq!(numbers, ["1", "2"]);
    pins_are_forty_apart(&mut h);
}

/// Dimensions from the left end of one pin's top to that of the other, in
/// the front view: 40.
fn pins_are_forty_apart(h: &mut H) {
    let v = view(h, "Front view");
    // The round tops of the pins, seen from the side: lines of 10. The
    // second pin is turned a quarter about its axis, so its rim begins in
    // the middle and shows as two lines of 5.
    let mut lines: Vec<(DVec2, DVec2)> = (v.cache.edges.iter())
        .filter(|e| e.source.is_some())
        .filter_map(|e| match e.prim {
            CachedPrim::Line { a, b } => Some((DVec2::from_array(a), DVec2::from_array(b))),
            _ => None,
        })
        .filter(|(a, b)| (a.y - b.y).abs() < 1e-6)
        .map(|(a, b)| if a.x < b.x { (a, b) } else { (b, a) })
        .collect();
    let high = lines.iter().map(|(a, _)| a.y).fold(f64::MIN, f64::max);
    lines.retain(|(a, _)| (a.y - high).abs() < 1e-6);
    lines.sort_by(|p, q| p.0.x.total_cmp(&q.0.x));
    let mut tops: Vec<(DVec2, DVec2)> = Vec::new();
    for (a, b) in lines {
        match tops.last_mut() {
            Some(last) if last.1.distance(a) < 1e-6 => last.1 = b,
            _ => tops.push((a, b)),
        }
    }
    let widths: Vec<f64> = tops.iter().map(|(a, b)| a.distance(*b)).collect();
    assert!(widths.iter().all(|w| (w - 10.0).abs() < 1e-3), "{tops:?}");
    let [(left, _), (right, _)] = tops[..] else {
        panic!("the tops of two pins, not {tops:?}");
    };
    let on_sheet = [left, right].map(|p| v.to_sheet(p));
    let before = v.dimensions.len();
    ribbon(h, "Dimensions");
    running(h, "drw_dimension");
    for p in on_sheet {
        click_sheet(h, p);
        running(h, "drw_dimension");
    }
    press(h, "OK");
    h.run_steps(5);
    done(h, "Dimensions");
    let v = view(h, "Front view");
    assert_eq!(v.dimensions.len(), before + 1);
    let label = v.dimensions[before].label();
    let value: f64 = label.parse().unwrap_or_else(|_| panic!("{label}"));
    assert!((value - 40.0).abs() < 0.01, "{label}");
}

/// A drafting tool's dialog is titled with the tool's name: Dimensions
/// has no title text of its own.
#[test]
fn a_drafting_dialog_shows_its_tool_name_not_a_key() {
    let mut h = harness_with(MemoryFiles::default());
    menu(&mut h, "File", "New Drawing");
    h.run_steps(5);
    running(&h, "drw_new_drawing");
    press(&mut h, "OK");
    h.run_steps(10);
    ribbon(&mut h, "Dimensions");
    running(&h, "drw_dimension");
    assert!(
        h.query_all_by(|n| n.label().is_some_and(|l| l.ends_with("_title")))
            .next()
            .is_none(),
        "a dialog title shows its key"
    );
    assert!(
        h.query_all_by_label("Dimensions").count() >= 2,
        "ribbon and title"
    );
}
